//! Screening, resolving and naming of the output folder (EPIC-025 `TASK-472`).
//!
//! Every refusal is `RF-OUT-001` with one reason of a fixed list, `RF-OUT-002` for a path that
//! is too long, or `RF-IO-*` when the file system itself answers. No message repeats a path.
//! Nothing is created: the writability of the folder is proven later by the `create_dir` of the
//! staging folder (plan section 6.3, "Folders the user cannot write to").

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use reforgeon_disc::GameId;

use crate::error::{CoreError, ErrorCode};
#[cfg(windows)]
use crate::user_path::is_device_name;
use crate::user_path::{PathUse, screen_user_path};

/// The longest total path, in characters, that the runner is expected to work with on Windows.
pub const WINDOWS_PATH_LIMIT: usize = 240;

/// Highest number of a numbered name: `SERIAL (99)`.
const MAX_NAME_NUMBER: u32 = 99;

/// Environment variables that name a `OneDrive` folder.
const ONEDRIVE_VARIABLES: [&str; 3] = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"];

/// Why `RF-OUT-001` was raised; it is the `detail` of the error (a fixed list, SDD-000 8.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
	/// The folder does not exist.
	Missing,
	/// The path exists and is not a folder.
	NotAFolder,
	/// A network, device or verbatim path, or any other form that is not a plain local folder.
	NotLocal,
	/// A link in the build output (used by the copy, not by the chosen folder, which is resolved).
	Link,
	/// A character the runner cannot start from: `;` in the path.
	UnsupportedCharacter,
	/// Every name from `SERIAL` to `SERIAL (99)` is taken, or a name was taken at the same time.
	NameTaken,
	/// The drive cannot hold a file this large.
	DriveCannotHold,
}

impl Reason {
	/// The fixed text kept in the error detail.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Missing => "missing",
			Self::NotAFolder => "not a folder",
			Self::NotLocal => "not local",
			Self::Link => "link",
			Self::UnsupportedCharacter => "unsupported character",
			Self::NameTaken => "name taken",
			Self::DriveCannotHold => "drive cannot hold the files",
		}
	}

	/// The `RF-OUT-001` error for this reason.
	#[must_use]
	pub fn error(self) -> CoreError {
		CoreError::storage(ErrorCode::OUT_REFUSED, "the output folder is refused")
			.with_detail(self.as_str())
	}
}

/// A folder the user chose, after screening and resolution. Its debug text has no path.
#[derive(Clone, PartialEq, Eq)]
pub struct OutputFolder {
	/// The resolved, absolute folder; the only form to use from now on.
	pub path: PathBuf,
	/// The folder is under a `OneDrive` folder: the saved game would be uploaded.
	pub synced_online: bool,
}

impl fmt::Debug for OutputFolder {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("OutputFolder")
			.field("synced_online", &self.synced_online)
			.finish_non_exhaustive()
	}
}

/// Where the new game folder goes. Its debug text has no path.
#[derive(Clone, PartialEq, Eq)]
pub struct OutputTarget {
	/// The resolved chosen folder.
	pub folder: PathBuf,
	/// The name of the new folder: the serial, then `SERIAL (2)` and so on.
	pub name: String,
	/// `folder` plus `name`.
	pub final_dir: PathBuf,
	/// See [`OutputFolder::synced_online`].
	pub synced_online: bool,
}

impl fmt::Debug for OutputTarget {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("OutputTarget")
			.field("name", &self.name)
			.field("synced_online", &self.synced_online)
			.finish_non_exhaustive()
	}
}

/// Screens and resolves `parent`, the folder the user chose. `env` reads an environment
/// variable (the `OneDrive` notice); tests pass a map, the application passes `std::env::var_os`.
///
/// The order is: path screening, one `canonicalize`, the plain form of the result, the same
/// screening again, the `;` rule, then the folder check. Nothing is created.
///
/// # Errors
/// `RF-OUT-001` with a [`Reason`]; `RF-IO-002` or `RF-IO-001` when the file system refuses the
/// lookup for another reason.
pub fn resolve_output_folder(
	parent: &Path,
	env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<OutputFolder, CoreError> {
	let screened = screen_folder(parent).map_err(|()| Reason::NotLocal.error())?;
	let resolved = fs::canonicalize(&screened).map_err(|e| lookup_error(&e))?;
	let plain = accept_resolved(&resolved)?;
	let meta = fs::metadata(&plain).map_err(|e| lookup_error(&e))?;
	if !meta.is_dir() {
		return Err(Reason::NotAFolder.error());
	}
	let synced_online = is_synced_online(&plain, env);
	Ok(OutputFolder {
		path: plain,
		synced_online,
	})
}

/// The chosen folder, looked at again just before the rename of an export: still a plain
/// folder (not a link) that resolves to the same plain path as before, and still accepted.
///
/// # Errors
/// `RF-OUT-001`: "link" when the folder is or resolves through a link now; the reasons of
/// [`resolve_output_folder`] otherwise.
pub(crate) fn recheck_folder(folder: &Path) -> Result<(), CoreError> {
	let meta = fs::symlink_metadata(folder).map_err(|e| lookup_error(&e))?;
	if crate::output::select::is_link_like(&meta) {
		return Err(Reason::Link.error());
	}
	if !meta.is_dir() {
		return Err(Reason::NotAFolder.error());
	}
	let resolved = fs::canonicalize(folder).map_err(|e| lookup_error(&e))?;
	let plain = accept_resolved(&resolved)?;
	if plain != folder {
		return Err(Reason::Link.error());
	}
	Ok(())
}

/// Only a path that cannot name anything is missing: any other failure says nothing about it.
fn lookup_error(err: &std::io::Error) -> CoreError {
	use std::io::ErrorKind;
	match err.kind() {
		ErrorKind::NotFound
		| ErrorKind::NotADirectory
		| ErrorKind::InvalidFilename
		| ErrorKind::InvalidInput => Reason::Missing.error(),
		_ => CoreError::from_io(err, "look up the output folder"),
	}
}

/// The checks of a path that `canonicalize` returned; gives its plain form. No file access.
fn accept_resolved(resolved: &Path) -> Result<PathBuf, CoreError> {
	let plain = plain_form(resolved).ok_or_else(|| Reason::NotLocal.error())?;
	screen_folder(&plain).map_err(|()| Reason::NotLocal.error())?;
	if plain.to_string_lossy().contains(';') {
		return Err(Reason::UnsupportedCharacter.error());
	}
	Ok(plain)
}

/// The path screening for a folder the user names. What must pass it is the new folder inside
/// (plan section 6.3), so the root of a drive, which names no file, is accepted. Two rules are
/// added on Windows: a verbatim drive path (`\\?\C:\x`) is refused even though it names a local
/// drive, because only a plain drive path is taken as typed (the resolved form is made plain
/// too), and no folder of the path may have a device name. The result is the absolute path.
pub(crate) fn screen_folder(raw: &Path) -> Result<PathBuf, ()> {
	if raw.as_os_str().is_empty() {
		return Err(());
	}
	let screened = screen_user_path(raw, PathUse::Create).or_else(|_| {
		let inside = screen_user_path(&raw.join("x"), PathUse::Create).map_err(|_| ())?;
		match inside.parent() {
			Some(root) if root.parent().is_none() => Ok(root.to_path_buf()),
			_ => Err(()),
		}
	})?;
	#[cfg(windows)]
	{
		use std::path::{Component, Prefix};
		for component in screened.components() {
			let refused = match component {
				Component::Prefix(prefix) => matches!(prefix.kind(), Prefix::VerbatimDisk(_)),
				Component::Normal(name) => is_device_name(&name.to_string_lossy()),
				_ => false,
			};
			if refused {
				return Err(());
			}
		}
	}
	Ok(screened)
}

/// Whether anything is at `path`, a broken link included. Only "not found" means that nothing is.
pub(crate) fn entry_exists(path: &Path) -> Result<bool, CoreError> {
	match fs::symlink_metadata(path) {
		Ok(_) => Ok(true),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
		Err(e) => Err(CoreError::from_io(&e, "look at the output name")),
	}
}

/// The first free name for the serial in `folder`: `SERIAL`, `SERIAL (2)` up to `SERIAL (99)`.
/// A name that exists as a file, a folder or a link is skipped, and names are compared without
/// case.
///
/// # Errors
/// `RF-OUT-001` ("name taken") when all 99 names exist; `RF-IO-*` when the folder cannot be
/// listed.
pub fn choose_name(folder: &Path, id: &GameId) -> Result<String, CoreError> {
	let entries =
		fs::read_dir(folder).map_err(|e| CoreError::from_io(&e, "list the output folder"))?;
	let mut taken = std::collections::HashSet::new();
	for entry in entries {
		let entry = entry.map_err(|e| CoreError::from_io(&e, "list the output folder"))?;
		taken.insert(entry.file_name().to_string_lossy().to_lowercase());
	}
	let serial = id.as_str();
	for number in 1..=MAX_NAME_NUMBER {
		let name = if number == 1 {
			serial.to_owned()
		} else {
			format!("{serial} ({number})")
		};
		// The exact path too: a file system may treat two different spellings as one name
		// (two Unicode forms on macOS), which a comparison of the listed names cannot see.
		let exists = taken.contains(&name.to_lowercase()) || entry_exists(&folder.join(&name))?;
		if !exists {
			return Ok(name);
		}
	}
	Err(Reason::NameTaken.error())
}

/// Refuses a final path that is too long for the runner: the folder, a separator and the longest
/// relative path of what will be copied, above [`WINDOWS_PATH_LIMIT`] on Windows. Both are
/// counted in UTF-16 units, as Windows counts characters.
///
/// # Errors
/// `RF-OUT-002`.
pub fn check_path_length(final_dir: &Path, longest_relative: usize) -> Result<(), CoreError> {
	if !cfg!(windows) {
		return Ok(());
	}
	let total = final_dir
		.to_string_lossy()
		.encode_utf16()
		.count()
		.saturating_add(1)
		.saturating_add(longest_relative);
	if total > WINDOWS_PATH_LIMIT {
		return Err(CoreError::storage(
			ErrorCode::OUT_PATH_TOO_LONG,
			"the output path would be too long",
		));
	}
	Ok(())
}

/// [`resolve_output_folder`], [`choose_name`] and [`check_path_length`] in that order.
///
/// # Errors
/// As those three functions.
pub fn plan_output(
	parent: &Path,
	id: &GameId,
	longest_relative: usize,
	env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<OutputTarget, CoreError> {
	let folder = resolve_output_folder(parent, env)?;
	let name = choose_name(&folder.path, id)?;
	let final_dir = screen_user_path(&folder.path.join(&name), PathUse::Create)
		.map_err(|_| Reason::NotLocal.error())?;
	check_path_length(&final_dir, longest_relative)?;
	Ok(OutputTarget {
		folder: folder.path,
		name,
		final_dir,
		synced_online: folder.synced_online,
	})
}

/// The path `canonicalize` returned in the form a person and the runner see. On Windows that
/// strips `\\?\` from a verbatim drive path; a network path, another prefix or a name that Win32
/// would read differently (a trailing dot or space) gives `None`.
#[cfg(windows)]
fn plain_form(resolved: &Path) -> Option<PathBuf> {
	use std::path::{Component, Prefix};

	let mut components = resolved.components();
	let mut plain = match components.next()? {
		Component::Prefix(prefix) => match prefix.kind() {
			Prefix::VerbatimDisk(letter) | Prefix::Disk(letter) => {
				PathBuf::from(format!("{}:", char::from(letter)))
			}
			_ => return None,
		},
		_ => return None,
	};
	for component in components {
		match component {
			Component::RootDir => plain.push("\u{5c}"),
			Component::Normal(name) => {
				if name.to_string_lossy().ends_with(['.', ' ']) {
					return None;
				}
				plain.push(name);
			}
			_ => return None,
		}
	}
	Some(plain)
}

#[cfg(not(windows))]
fn plain_form(resolved: &Path) -> Option<PathBuf> {
	resolved.is_absolute().then(|| resolved.to_path_buf())
}

fn is_synced_online(folder: &Path, env: &dyn Fn(&str) -> Option<OsString>) -> bool {
	ONEDRIVE_VARIABLES.iter().any(|name| {
		let Some(value) = env(name).filter(|v| !v.is_empty()) else {
			return false;
		};
		let root = PathBuf::from(value);
		let root = fs::canonicalize(&root)
			.ok()
			.and_then(|p| plain_form(&p))
			.unwrap_or(root);
		starts_with(folder, &root)
	})
}

/// `path` is `root` or below it. The comparison ignores case on Windows and is exact elsewhere.
fn starts_with(path: &Path, root: &Path) -> bool {
	let mut inner = path.components();
	for expected in root.components() {
		let Some(actual) = inner.next() else {
			return false;
		};
		let same = if cfg!(windows) {
			actual.as_os_str().to_string_lossy().to_lowercase()
				== expected.as_os_str().to_string_lossy().to_lowercase()
		} else {
			actual == expected
		};
		if !same {
			return false;
		}
	}
	true
}

#[cfg(all(test, windows))]
mod tests {
	use super::*;

	/// What a junction or a mapped drive resolves to. Real shares are not used in tests.
	#[test]
	fn a_resolved_path_is_screened_again() {
		for (resolved, reason) in [
			("\\\\?\\UNC\\server\\share\\x", "not local"),
			("\\\\server\\share\\x", "not local"),
			(
				"\\\\?\\Volume{00000000-0000-0000-0000-000000000000}\\x",
				"not local",
			),
			("\\\\.\\C:\\x", "not local"),
			("\\\\?\\C:\\x\\NUL", "not local"),
			("\\\\?\\C:\\x\\NUL\\y", "not local"),
			("\\\\?\\C:\\x.\\y", "not local"),
			("\\\\?\\C:\\x\\y ", "not local"),
			("\\\\?\\C:\\x;\\y", "unsupported character"),
			("\\\\?\\C:\\x\\y;", "unsupported character"),
		] {
			let err = accept_resolved(Path::new(resolved)).expect_err(resolved);
			assert_eq!(err.detail(), Some(reason), "{resolved}");
		}
		for (resolved, plain) in [("\\\\?\\C:\\x y\\z", "C:\\x y\\z"), ("\\\\?\\D:\\", "D:\\")] {
			let found = accept_resolved(Path::new(resolved)).expect(resolved);
			assert_eq!(found.as_os_str(), plain);
		}
	}
}
