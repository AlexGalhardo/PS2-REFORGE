//! Opening user and save files: one bounded way (D-24), and the screening of user-typed paths
//! (D-23) through the single [`crate::user_path`] screen.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::names::fold;
use crate::error::{CoreError, ErrorCode};
use crate::scan::is_link;
use crate::user_path::{PathUse, screen};

/// The `FILE_FLAG_OPEN_REPARSE_POINT` of Windows: open a reparse point as itself.
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

const PLACEHOLDER_HINT: &str =
	"a cloud placeholder or a link: copy the file to a local folder first";

/// `RF-IO-007` with a fixed detail; never names the path.
pub(crate) fn invalid_file(detail: &str) -> CoreError {
	CoreError::storage(
		ErrorCode::IO_VALIDATION,
		"a save or memory-card file failed validation",
	)
	.with_detail(detail)
}

fn open_error(err: &io::Error) -> CoreError {
	CoreError::from_io(err, "open the file")
}

/// Screens a path the user typed (D-23): the single screening of [`crate::user_path`], with
/// every refusal reported as `RF-IO-004` and before any file-system call. Only the returned
/// absolute path may be used afterwards.
///
/// # Errors
/// `RF-IO-004` with the fixed sentence of the refusal.
pub(crate) fn user_path(raw: &Path, usage: PathUse) -> Result<PathBuf, CoreError> {
	screen(raw, usage, ErrorCode::IO_ESCAPE)
}

/// The components of a canonicalised path as comparable text: the drive or share, then each
/// name. A verbatim drive prefix and the plain drive prefix compare equal; on Windows the
/// names are case-folded (D-22).
fn comparable(path: &Path) -> Vec<String> {
	use std::path::{Component, Prefix};

	let fold_names = cfg!(windows);
	path.components()
		.filter_map(|c| {
			let text = match c {
				Component::Prefix(p) => match p.kind() {
					Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", char::from(d)),
					_ => p.as_os_str().to_string_lossy().into_owned(),
				},
				Component::Normal(n) => n.to_string_lossy().into_owned(),
				Component::RootDir | Component::CurDir | Component::ParentDir => return None,
			};
			Some(if fold_names { fold(&text) } else { text })
		})
		.collect()
}

/// True when `inner` is `outer` or lies under it, by components (D-22).
pub(crate) fn is_inside(inner: &Path, outer: &Path) -> bool {
	let (inner, outer) = (comparable(inner), comparable(outer));
	inner.len() >= outer.len() && inner[..outer.len()] == outer[..]
}

/// On Windows the canonicalised parent of an export destination must be on a local drive
/// (`VerbatimDisk`), never a share or a device path (D-23 step 7).
///
/// # Errors
/// `RF-IO-004` when the prefix is anything else.
#[cfg_attr(
	not(windows),
	allow(clippy::unnecessary_wraps, reason = "the check exists on Windows only")
)]
pub(crate) fn require_local_disk(canonical: &Path) -> Result<(), CoreError> {
	#[cfg(windows)]
	{
		use std::path::{Component, Prefix};
		let local = matches!(
			canonical.components().next(),
			Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::VerbatimDisk(_) | Prefix::Disk(_))
		);
		if !local {
			return Err(CoreError::storage(
				ErrorCode::IO_ESCAPE,
				"the destination is not on a local drive",
			));
		}
	}
	#[cfg(not(windows))]
	let _ = canonical;
	Ok(())
}

/// Opens the regular file at `path` for reading and returns the handle and its length (D-24).
///
/// The path is pre-checked with `symlink_metadata` (a regular file, not a link, on Windows no
/// reparse attribute), opened (on Windows with `FILE_FLAG_OPEN_REPARSE_POINT`, so a reparse
/// point is opened as itself and never followed), and the handle is checked again (regular
/// file, no reparse attribute, length within `cap`). Every later read shall go through
/// [`bounded`], so a file that grows is cut off.
///
/// On Unix the open follows links (std offers no portable `O_NOFOLLOW`) and `fstat` never
/// reports one, so the handle must also be the very file the pre-check saw (same device and
/// inode): a path swapped for a link between the two is refused.
///
/// Residual (Unix): between the pre-check and the open a regular file can be swapped for a
/// FIFO, and opening it blocks until a writer appears; std offers no portable `O_NONBLOCK`.
/// The effect is a hang the user interrupts, never data loss.
///
/// # Errors
/// `RF-IO-007` for a file that is not acceptable (a link or placeholder, a directory, a special
/// file, over `cap`, swapped after the pre-check); the `RF-IO-001` family when it is missing or
/// cannot be opened.
pub(crate) fn open_regular(path: &Path, cap: u64) -> Result<(File, u64), CoreError> {
	open_regular_with(path, cap, &|| {})
}

/// [`open_regular`] with a hook between the pre-check and the open, for the swap tests.
fn open_regular_with(
	path: &Path,
	cap: u64,
	after_precheck: &dyn Fn(),
) -> Result<(File, u64), CoreError> {
	let meta = fs::symlink_metadata(path).map_err(|e| open_error(&e))?;
	if is_link(&meta) {
		return Err(invalid_file(PLACEHOLDER_HINT));
	}
	if !meta.is_file() {
		return Err(invalid_file("not a regular file"));
	}
	if meta.len() > cap {
		return Err(invalid_file("the file is over the size cap"));
	}
	let mut options = OpenOptions::new();
	options.read(true);
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
	}
	after_precheck();
	let file = options.open(path).map_err(|e| open_error(&e))?;
	let opened = file.metadata().map_err(|e| open_error(&e))?;
	if is_link(&opened) {
		return Err(invalid_file(PLACEHOLDER_HINT));
	}
	#[cfg(unix)]
	{
		use std::os::unix::fs::MetadataExt;
		if (meta.dev(), meta.ino()) != (opened.dev(), opened.ino()) {
			return Err(invalid_file(PLACEHOLDER_HINT));
		}
	}
	if !opened.is_file() {
		return Err(invalid_file("not a regular file"));
	}
	if opened.len() > cap {
		return Err(invalid_file("the file is over the size cap"));
	}
	Ok((file, opened.len()))
}

/// The reader every read of an opened file goes through: at most `cap + 1` bytes, so a file
/// that grew is seen as over the cap and refused.
pub(crate) fn bounded(file: File, cap: u64) -> impl Read {
	file.take(cap.saturating_add(1))
}

#[cfg(test)]
mod tests {
	use std::io::Write;

	use super::*;
	use crate::HasErrorCode;

	fn code<T>(r: Result<T, CoreError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	#[test]
	fn a_regular_file_opens_with_its_length() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("card.ps2");
		fs::write(&path, b"12345678").expect("file");
		let (mut file, len) = open_regular(&path, 8).expect("open");
		assert_eq!(len, 8);
		let mut text = String::new();
		file.read_to_string(&mut text).expect("read");
		assert_eq!(text, "12345678");
	}

	#[test]
	fn refusals_have_the_right_codes() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("card.ps2");
		fs::write(&path, b"123456789").expect("file");
		assert_eq!(code(open_regular(&path, 8)), Some("RF-IO-007"));
		assert_eq!(code(open_regular(dir.path(), 8)), Some("RF-IO-007"));
		assert_eq!(
			code(open_regular(&dir.path().join("none"), 8)),
			Some("RF-IO-001")
		);
	}

	#[test]
	fn a_file_that_grows_is_cut_off_one_byte_past_the_cap() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("card.ps2");
		fs::write(&path, b"1234").expect("file");
		let (file, _) = open_regular(&path, 4).expect("open");
		fs::OpenOptions::new()
			.append(true)
			.open(&path)
			.expect("append")
			.write_all(&[7_u8; 4096])
			.expect("grow");
		let mut bytes = Vec::new();
		bounded(file, 4).read_to_end(&mut bytes).expect("read");
		assert_eq!(bytes.len(), 5, "cap plus one byte, then the caller refuses");
	}

	#[test]
	fn a_link_is_refused_with_the_placeholder_hint() {
		let dir = tempfile::tempdir().expect("tempdir");
		let real = dir.path().join("real.bin");
		fs::write(&real, b"x").expect("file");
		let link = dir.path().join("link.bin");
		#[cfg(windows)]
		let made = std::os::windows::fs::symlink_file(&real, &link);
		#[cfg(unix)]
		let made = std::os::unix::fs::symlink(&real, &link);
		if made.is_err() {
			eprintln!("skipped: cannot create a symlink here");
			assert!(
				std::env::var_os("CI").is_none(),
				"the link test cannot run under CI"
			);
			return;
		}
		let err = open_regular(&link, 8).expect_err("link");
		assert_eq!(err.code(), Some("RF-IO-007"));
		assert!(
			err.detail()
				.is_some_and(|d| d.contains("cloud placeholder"))
		);
	}

	#[test]
	fn a_file_swapped_for_a_link_after_the_precheck_is_refused() {
		let dir = tempfile::tempdir().expect("tempdir");
		let other = dir.path().join("other.bin");
		fs::write(&other, b"not the card").expect("other");
		let path = dir.path().join("card.ps2");
		fs::write(&path, b"card").expect("card");
		let made = std::cell::Cell::new(None);
		let swap = || {
			fs::remove_file(&path).expect("remove");
			#[cfg(windows)]
			let link = std::os::windows::fs::symlink_file(&other, &path);
			#[cfg(unix)]
			let link = std::os::unix::fs::symlink(&other, &path);
			made.set(Some(link.is_ok()));
		};
		let result = open_regular_with(&path, 64, &swap);
		if made.get() != Some(true) {
			eprintln!("skipped: cannot create a symlink here");
			assert!(
				std::env::var_os("CI").is_none(),
				"the swap test cannot run under CI"
			);
			return;
		}
		let err = result.expect_err("the swapped path is refused");
		assert_eq!(err.code(), Some("RF-IO-007"));
	}

	#[test]
	fn user_paths_go_through_the_single_screen_with_rf_io_004() {
		assert!(user_path(Path::new("relative.ps2"), PathUse::Read).is_ok());
		#[cfg(windows)]
		for bad in ["NUL", "C:\u{5c}dir\u{5c}CON", "\u{5c}\u{5c}h\u{5c}s\u{5c}x"] {
			assert_eq!(
				code(user_path(Path::new(bad), PathUse::Read)),
				Some("RF-IO-004"),
				"{bad}"
			);
		}
	}
}
