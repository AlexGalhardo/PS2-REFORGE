//! Reading a user-supplied patch file, and the path screening shared with `export`.
//!
//! Order for a source (EPIC-011 section 6.4 and TASK-173): `screen_path`, then the checks of
//! `read_regular_capped` (`symlink_metadata` refusing links and reparse points before the
//! open, the open, `is_file()` and the size on the handle, and a hard `take(cap + 1)`).
//!
//! Residual risks: the race between the pre-check and the open (the entry can be swapped for
//! a link in between), and on Unix a FIFO can block the open before a handle exists. Closing
//! either needs no-follow or non-blocking open flags that the no-`unsafe` rule and the
//! dependency list do not allow. A drive letter mapped to a network share and a Unix network
//! mount look like local paths and are not detected.

use std::path::{Path, PathBuf};

use super::MAX_PATCH_BYTES;
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::schema::read_regular_capped;

/// What the screened path is for; export destinations get one extra rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathUse {
	Source,
	Export,
}

/// Why a path was refused. Fixed sentences: they never repeat the path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathRefusal {
	/// An NT namespace form (`\??\...`) that std does not parse as a prefix.
	NtNamespace,
	/// The path could not be made absolute.
	Unresolvable,
	/// A network, device or verbatim non-disk prefix, or no drive at all.
	NotLocalDisk,
	/// `?` or `*` in a component.
	Wildcard,
	/// `:` in the last component: an NTFS alternate data stream.
	StreamName,
	/// A trailing dot or space in the name of a verbatim export destination.
	TrailingDotOrSpace,
}

impl PathRefusal {
	pub(crate) fn as_str(self) -> &'static str {
		match self {
			Self::NtNamespace => "an NT namespace path is not accepted",
			Self::Unresolvable => "the path cannot be made absolute",
			Self::NotLocalDisk => {
				"only a path on a local drive letter is accepted, not a network or device path"
			}
			Self::Wildcard => "a path must not contain ? or *",
			Self::StreamName => "a file name must not contain a colon",
			Self::TrailingDotOrSpace => "a file name must not end in a dot or a space",
		}
	}
}

/// Screens a user-supplied path before any access to it, and returns the absolute path that
/// every later call shall use.
///
/// On Windows the steps run in this order: (1) on the raw path, refuse `RootDir` followed by
/// `??` or `?` (the NT forms, which std does not parse as a prefix; after `absolute` they
/// would hide as `C:\??\...`); (2) `std::path::absolute`; (3) the prefix must be `Disk` or
/// `VerbatimDisk`; (4) no `?` or `*` in a component and no `:` in the last one; (5) the
/// caller uses the returned absolute path only. An export destination on a verbatim path also
/// refuses a trailing dot or space. On other systems the path is only made absolute: a name
/// with backslashes is an ordinary file name there.
///
/// # Errors
/// The [`PathRefusal`] that applies.
pub(crate) fn screen_path(path: &Path, usage: PathUse) -> Result<PathBuf, PathRefusal> {
	#[cfg(windows)]
	{
		screen_windows(path, usage)
	}
	#[cfg(not(windows))]
	{
		let _ = usage;
		std::path::absolute(path).map_err(|_| PathRefusal::Unresolvable)
	}
}

#[cfg(windows)]
fn screen_windows(path: &Path, usage: PathUse) -> Result<PathBuf, PathRefusal> {
	use std::path::{Component, Prefix};

	if is_nt_namespace(path) {
		return Err(PathRefusal::NtNamespace);
	}
	let absolute = std::path::absolute(path).map_err(|_| PathRefusal::Unresolvable)?;
	let mut components = absolute.components().peekable();
	let verbatim = match components.next() {
		Some(Component::Prefix(p)) => match p.kind() {
			Prefix::Disk(_) => false,
			Prefix::VerbatimDisk(_) => true,
			_ => return Err(PathRefusal::NotLocalDisk),
		},
		_ => return Err(PathRefusal::NotLocalDisk),
	};
	let mut last = None;
	for component in components {
		if let Component::Normal(part) = component {
			let text = part.to_string_lossy();
			if text.contains(['?', '*']) {
				return Err(PathRefusal::Wildcard);
			}
			last = Some(text.into_owned());
		}
	}
	if let Some(name) = last {
		if name.contains(':') {
			return Err(PathRefusal::StreamName);
		}
		if usage == PathUse::Export && verbatim && name.ends_with(['.', ' ']) {
			return Err(PathRefusal::TrailingDotOrSpace);
		}
	}
	Ok(absolute)
}

/// True when the raw path starts with `RootDir` and then `??` or `?`. A textual pass over the
/// text with `/` read as `\` backs the component check, so the answer does not depend on how
/// std splits a mixed-separator path.
#[cfg(windows)]
fn is_nt_namespace(path: &Path) -> bool {
	use std::path::Component;

	let mut components = path.components();
	if matches!(components.next(), Some(Component::RootDir))
		&& matches!(
			components.next(),
			Some(Component::Normal(n)) if n == "??" || n == "?"
		) {
		return true;
	}
	let text = path.to_string_lossy().replace('/', "\u{5c}");
	let mut chars = text.chars();
	if chars.next() != Some('\u{5c}') {
		return false;
	}
	let rest = chars.as_str();
	if rest.starts_with('\u{5c}') {
		return false;
	}
	let first = rest.split('\u{5c}').next().unwrap_or_default();
	first == "??" || first == "?"
}

/// Reads a source patch file after screening its path.
///
/// # Errors
/// `RF-PATCH-001` for a refused path, a link, a non-regular file or a file over
/// [`MAX_PATCH_BYTES`]; an `RF-IO-*` code when it cannot be read.
pub(crate) fn read_source(path: &Path) -> Result<Vec<u8>, CoreError> {
	let absolute = screen_path(path, PathUse::Source).map_err(|why| {
		CoreError::library(
			ErrorCode::PATCH_REJECTED,
			"the patch source path is refused",
		)
		.with_detail(why.as_str())
	})?;
	read_regular_capped(&absolute, MAX_PATCH_BYTES).map_err(|e| {
		if e.code() == Some(ErrorCode::LIB_STORED_FILE.as_str()) {
			CoreError::library(
				ErrorCode::PATCH_REJECTED,
				"the patch source is not a regular file or is larger than 1048576 bytes",
			)
		} else {
			e
		}
	})
}

#[cfg(test)]
mod tests {
	use std::fs;

	use super::*;
	use crate::HasErrorCode;

	/// Test paths write a backslash as `~` so no escape sequence has to survive an editor.
	#[cfg(windows)]
	fn bs(text: &str) -> PathBuf {
		PathBuf::from(text.replace('~', "\u{5c}"))
	}

	#[cfg(windows)]
	fn refused(text: &str, usage: PathUse) -> Option<PathRefusal> {
		screen_path(&bs(text), usage).err()
	}

	#[cfg(windows)]
	#[test]
	fn the_windows_screening_corpus_is_refused_for_source_and_export() {
		let corpus = [
			"~??~C:~x",
			"~~??~C:~x",
			"~??~UNC~h~s~x",
			"~~?~UNC~h~s~x",
			"//?/UNC/h/s/x",
			"~/?~UNC~h~s",
			"~~?~GLOBALROOT~Device~Mup~h~s~x",
			"~~.~C:~x",
			"~~.~pipe~x",
			"~~h~s~x",
			"NUL",
			"C:~dir~a?b.pnach",
			"C:~di*r~a.pnach",
			"C:~dir~existing.txt:s",
			"~??",
			"~?",
		];
		for text in corpus {
			for usage in [PathUse::Source, PathUse::Export] {
				assert!(refused(text, usage).is_some(), "{text} must be refused");
			}
		}
	}

	#[cfg(windows)]
	#[test]
	fn the_raw_nt_check_runs_before_resolution() {
		assert_eq!(
			refused("~??~C:~x", PathUse::Source),
			Some(PathRefusal::NtNamespace)
		);
		assert_eq!(
			refused("~??~UNC~h~s~x", PathUse::Source),
			Some(PathRefusal::NtNamespace)
		);
		// After `absolute` the NT form hides as an ordinary path: the proof that the raw
		// check cannot be moved after the resolution.
		let hidden = std::path::absolute(bs("~??~C:~a")).expect("absolute");
		assert!(
			hidden.to_string_lossy().contains("??"),
			"absolute keeps the NT form as ordinary components"
		);
	}

	#[cfg(windows)]
	#[test]
	fn local_drive_paths_pass_the_screen() {
		for text in [
			"C:~games~x.iso",
			"~~?~C:~games~x.iso",
			"//?/C:/x",
			"Z:~a~b.pnach",
		] {
			let ok = screen_path(&bs(text), PathUse::Source);
			assert!(ok.is_ok(), "{text} must pass: {ok:?}");
			assert!(ok.expect("ok").is_absolute());
		}
		assert!(screen_path(&PathBuf::from("relative.pnach"), PathUse::Source).is_ok());
	}

	#[cfg(windows)]
	#[test]
	fn a_verbatim_export_destination_refuses_a_trailing_dot_or_space() {
		for text in ["~~?~C:~x~name.pnach.", "~~?~C:~x~name.pnach "] {
			assert_eq!(
				refused(text, PathUse::Export),
				Some(PathRefusal::TrailingDotOrSpace),
				"{text}"
			);
		}
		assert!(screen_path(&bs("~~?~C:~x~name.pnach"), PathUse::Export).is_ok());
		assert!(screen_path(&bs("~~?~C:~x~name.pnach."), PathUse::Source).is_ok());
	}

	#[cfg(windows)]
	#[test]
	fn a_refused_source_path_gives_rf_patch_001_before_any_open() {
		for text in ["~??~UNC~h~s~x", "~~.~pipe~x", "C:~dir~existing.txt:s"] {
			let e = read_source(&bs(text)).expect_err("refused");
			assert_eq!(e.code(), Some("RF-PATCH-001"), "{text}");
			assert!(
				!e.to_string().contains("UNC"),
				"the message repeats no path"
			);
		}
	}

	#[cfg(not(windows))]
	#[test]
	fn a_backslash_name_is_an_ordinary_file_name_on_unix() {
		let dir = tempfile::tempdir().expect("tempdir");
		let name = dir.path().join("server\u{5c}share.pnach");
		fs::write(&name, b"synthetic\n").expect("write");
		assert_eq!(read_source(&name).expect("read"), b"synthetic\n");
	}

	#[test]
	fn a_missing_file_a_directory_and_an_oversize_file_are_refused() {
		let dir = tempfile::tempdir().expect("tempdir");
		let missing = read_source(&dir.path().join("missing.pnach")).expect_err("missing");
		assert!(
			missing.code().is_some_and(|c| c.starts_with("RF-IO-")),
			"{missing}"
		);
		let as_dir = read_source(dir.path()).expect_err("directory");
		assert_eq!(as_dir.code(), Some("RF-PATCH-001"));
		let big = dir.path().join("big.pnach");
		let size = usize::try_from(MAX_PATCH_BYTES).expect("fits") + 1;
		fs::write(&big, vec![b'a'; size]).expect("write");
		let over = read_source(&big).expect_err("oversize");
		assert_eq!(over.code(), Some("RF-PATCH-001"));
		let exact = dir.path().join("exact.pnach");
		fs::write(&exact, vec![b'a'; size - 1]).expect("write");
		assert_eq!(read_source(&exact).expect("exact").len(), size - 1);
	}

	#[test]
	fn a_file_is_read_whole_and_unchanged() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("synthetic-a.pnach");
		fs::write(&path, b"synthetic-line-1\r\n").expect("write");
		assert_eq!(read_source(&path).expect("read"), b"synthetic-line-1\r\n");
	}

	#[cfg(unix)]
	#[test]
	fn a_symbolic_link_source_is_refused() {
		let dir = tempfile::tempdir().expect("tempdir");
		let target = dir.path().join("t.pnach");
		fs::write(&target, b"synthetic\n").expect("write");
		let link = dir.path().join("l.pnach");
		std::os::unix::fs::symlink(&target, &link).expect("symlink");
		let e = read_source(&link).expect_err("link");
		assert_eq!(e.code(), Some("RF-PATCH-001"));
	}

	#[cfg(windows)]
	#[test]
	fn a_junction_directory_source_is_refused_when_one_can_be_made() {
		let dir = tempfile::tempdir().expect("tempdir");
		let target = dir.path().join("target");
		fs::create_dir(&target).expect("dir");
		let junction = dir.path().join("junction");
		let made = crate::test_links::try_dir_link(&target, &junction);
		if crate::test_links::link_made_or_skip(made) {
			let e = read_source(&junction).expect_err("junction");
			assert_eq!(e.code(), Some("RF-PATCH-001"));
		}
	}
}
