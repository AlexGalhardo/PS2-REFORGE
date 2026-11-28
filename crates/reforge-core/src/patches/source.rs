//! Reading a user-supplied patch file.
//!
//! Order for a source (EPIC-011 section 6.4 and TASK-173): the shared path screening of `user_path`, then the checks of
//! `read_regular_capped` (`symlink_metadata` refusing links and reparse points before the
//! open, the open, `is_file()` and the size on the handle, and a hard `take(cap + 1)`).
//!
//! On Windows the open uses `FILE_FLAG_OPEN_REPARSE_POINT` and the handle is checked again, so
//! a link or junction swapped in after the pre-check is opened itself and refused. Residual
//! risks (Unix): a link swapped in between the pre-check and the open is followed before the
//! handle check refuses a non-regular target, and a FIFO can block the open before a handle
//! exists; closing either needs no-follow or non-blocking open flags that the no-`unsafe` rule
//! and the dependency list do not allow. A drive letter mapped to a network share and a Unix network
//! mount look like local paths and are not detected.

use std::path::Path;

use super::MAX_PATCH_BYTES;
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::schema::read_regular_capped;
use crate::user_path::{PathUse, screen};

/// Reads a source patch file after screening its path.
///
/// # Errors
/// `RF-PATCH-001` for a refused path, a link, a non-regular file or a file over
/// [`MAX_PATCH_BYTES`]; an `RF-IO-*` code when it cannot be read.
pub(crate) fn read_source(path: &Path) -> Result<Vec<u8>, CoreError> {
	let absolute = screen(path, PathUse::Read, ErrorCode::PATCH_REJECTED)?;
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

	#[cfg(windows)]
	#[test]
	fn a_refused_source_path_gives_rf_patch_001_before_any_open() {
		let bs = |t: &str| std::path::PathBuf::from(t.replace('~', "\u{5c}"));
		for text in [
			"~??~UNC~h~s~x",
			"~~.~pipe~x",
			"C:~dir~existing.txt:s",
			"~~?~C:",
			"C:~dir~CON",
			"C:~di:r~x",
			"//?/UNC/h/s/x",
		] {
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
