//! The directory scan of `saves/` and `saves/backups/`: metadata only, no file is opened.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::names::{BackupId, fold, is_reserved_name, plain_save_name};
use super::{CARD_FILE, MAX_SCANNED_ENTRIES};
use crate::error::CoreError;
use crate::scan::is_link;
use crate::time::utc_from_unix;

/// A regular save file found in `saves/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScannedFile {
	pub(crate) name: String,
	pub(crate) size: u64,
	pub(crate) modified_at: Option<String>,
}

impl ScannedFile {
	pub(crate) fn is_card(&self) -> bool {
		self.name == CARD_FILE
	}
}

/// What a scan found.
#[derive(Debug, Default)]
pub(crate) struct SavesScan {
	/// Regular, plainly named save files, in no particular order.
	pub(crate) files: Vec<ScannedFile>,
	/// Backup directories (names that parse as a [`BackupId`], real directories).
	pub(crate) backups: Vec<(BackupId, PathBuf)>,
	/// Entries that were skipped: links, special files, other directories, temporary files,
	/// reserved or unacceptable names.
	pub(crate) skipped: u32,
	/// The entry cap was hit.
	pub(crate) truncated: bool,
	/// `saves/backups` exists and is not a real directory.
	pub(crate) backups_not_a_directory: bool,
}

/// RFC 3339 UTC of a modification time, `None` when the platform gives none.
pub(crate) fn modified_of(meta: &fs::Metadata) -> Option<String> {
	let secs = meta
		.modified()
		.ok()?
		.duration_since(SystemTime::UNIX_EPOCH)
		.ok()?
		.as_secs();
	Some(utc_from_unix(i64::try_from(secs).ok()?))
}

/// True for the temporary files of the atomic writer (`.<name>.tmp-<pid>-<n>`).
pub(crate) fn is_temp_name(name: &str) -> bool {
	name.starts_with('.') && name.contains(".tmp-")
}

fn read_error(err: &io::Error) -> CoreError {
	CoreError::from_io(err, "scan the saves folder")
}

/// Scans `saves` and, when it is a real directory, `saves/backups`. A missing `saves` gives
/// an empty scan.
///
/// # Errors
/// An `RF-IO-*` code when a directory that exists cannot be read.
pub(crate) fn scan_saves(saves: &Path) -> Result<SavesScan, CoreError> {
	let mut scan = SavesScan::default();
	let entries = match fs::read_dir(saves) {
		Ok(e) => e,
		Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(scan),
		Err(e) => return Err(read_error(&e)),
	};
	let mut seen = 0_usize;
	let mut has_backups_dir = false;
	for entry in entries {
		let entry = entry.map_err(|e| read_error(&e))?;
		seen += 1;
		if seen > MAX_SCANNED_ENTRIES {
			scan.truncated = true;
			break;
		}
		let Ok(name) = entry.file_name().into_string() else {
			scan.skipped += 1;
			continue;
		};
		let Ok(meta) = fs::symlink_metadata(entry.path()) else {
			scan.skipped += 1;
			continue;
		};
		if is_link(&meta) {
			scan.skipped += 1;
		} else if meta.is_dir() {
			if fold(&name) == "backups" {
				has_backups_dir = true;
			} else {
				scan.skipped += 1;
			}
		} else if meta.is_file() {
			// A reserved name fails the plain-name rule too; the explicit test says why.
			if is_reserved_name(&name) || is_temp_name(&name) || plain_save_name(&name).is_err() {
				scan.skipped += 1;
			} else {
				scan.files.push(ScannedFile {
					name,
					size: meta.len(),
					modified_at: modified_of(&meta),
				});
			}
		} else {
			scan.skipped += 1;
		}
	}
	if let Ok(meta) = fs::symlink_metadata(saves.join("backups")) {
		scan.backups_not_a_directory = !meta.is_dir() || is_link(&meta);
	}
	if !has_backups_dir {
		return Ok(scan);
	}
	scan_backups(&saves.join("backups"), &mut scan, &mut seen)?;
	Ok(scan)
}

fn scan_backups(dir: &Path, scan: &mut SavesScan, seen: &mut usize) -> Result<(), CoreError> {
	let entries = match fs::read_dir(dir) {
		Ok(e) => e,
		Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
		Err(e) => return Err(read_error(&e)),
	};
	for entry in entries {
		let entry = entry.map_err(|e| read_error(&e))?;
		*seen += 1;
		if *seen > MAX_SCANNED_ENTRIES {
			scan.truncated = true;
			break;
		}
		let id = entry
			.file_name()
			.to_str()
			.and_then(|n| BackupId::parse(n).ok());
		let meta = fs::symlink_metadata(entry.path());
		match (id, meta) {
			(Some(id), Ok(meta)) if meta.is_dir() && !is_link(&meta) => {
				scan.backups.push((id, entry.path()));
			}
			_ => scan.skipped += 1,
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn temp_names_are_recognised() {
		assert!(is_temp_name(".copy.tmp-12-3"));
		assert!(is_temp_name(".card.ps2.tmp-1-1"));
		assert!(!is_temp_name("card.ps2"));
		assert!(!is_temp_name("x.tmp-1"));
	}

	#[test]
	fn a_missing_folder_is_an_empty_scan() {
		let dir = tempfile::tempdir().expect("tempdir");
		let scan = scan_saves(&dir.path().join("none")).expect("scan");
		assert!(scan.files.is_empty() && scan.backups.is_empty());
		assert_eq!(scan.skipped, 0);
		assert!(!scan.truncated);
	}
}
