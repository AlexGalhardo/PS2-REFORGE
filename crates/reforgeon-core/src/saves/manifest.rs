//! `backup-manifest.json`: the commit marker and the description of one backup (stored
//! schema, version 1).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::names::{BackupId, fold, plain_save_name};
use super::{
	BackupReason, MAX_BACKUP_BYTES, MAX_BACKUP_FILES, MAX_MANIFEST_BYTES, MAX_SAVE_FILE_BYTES,
};
use crate::error::{CoreError, ErrorCode};
use crate::scan::is_link;
use crate::schema::{Extra, SchemaPolicy, read_versioned_readonly};

/// Name of the manifest inside a backup directory; a reserved name at the `saves/` level.
pub(crate) const MANIFEST_FILE: &str = "backup-manifest.json";

/// The current version of the manifest.
pub(crate) const MANIFEST_VERSION: u32 = 1;

/// The manifest has no migrations: version 1 is the first.
pub(crate) const MANIFEST_POLICY: SchemaPolicy = SchemaPolicy::new(MANIFEST_VERSION);

/// One file of a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupFile {
	/// The file name inside `saves/` and inside the backup.
	pub name: String,
	/// Size in bytes.
	pub size: u64,
	/// Lower-case hexadecimal SHA-256.
	pub sha256: String,
}

/// The stored manifest. It holds no path and no content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BackupManifest {
	pub(crate) schema_version: u32,
	pub(crate) backup_id: BackupId,
	pub(crate) created_at: String,
	pub(crate) reason: BackupReason,
	pub(crate) game_id: String,
	pub(crate) build_id: Option<String>,
	pub(crate) files: Vec<BackupFile>,
	#[serde(flatten)]
	pub(crate) extra: Extra,
}

fn corrupt(why: &str) -> CoreError {
	CoreError::library(
		ErrorCode::LIB_STORED_FILE,
		"a backup manifest is not acceptable",
	)
	.with_detail(why)
}

fn is_lower_hex_sha256(text: &str) -> bool {
	text.len() == 64
		&& text
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl BackupManifest {
	/// Reads and checks the manifest of the backup `id` of `game` in `dir`, without writing
	/// anything and without opening any other file (D-16).
	///
	/// # Errors
	/// `RF-LIB-003` for a link, a special file, a file over the cap, bad JSON, a newer
	/// version, a wrong shape, an id or game that does not match, too many files or bytes,
	/// duplicate names or names equal after the case-fold; `RF-IO-004` for a name that fails
	/// the plain-name rule or is reserved.
	pub(crate) fn read(dir: &Path, id: &BackupId, game: &str) -> Result<Self, CoreError> {
		let manifest: Self = read_versioned_readonly(
			&dir.join(MANIFEST_FILE),
			&MANIFEST_POLICY,
			MAX_MANIFEST_BYTES,
		)?;
		manifest.check(id, game)?;
		Ok(manifest)
	}

	/// The checks that need no file access.
	pub(crate) fn check(&self, id: &BackupId, game: &str) -> Result<(), CoreError> {
		if self.backup_id != *id {
			return Err(corrupt("the manifest names another backup"));
		}
		if self.game_id != game {
			return Err(corrupt("the manifest names another game"));
		}
		if self.files.len() > MAX_BACKUP_FILES {
			return Err(corrupt("too many files"));
		}
		let mut total: u64 = 0;
		let mut seen = HashSet::new();
		for file in &self.files {
			plain_save_name(&file.name)?;
			if file.size > MAX_SAVE_FILE_BYTES {
				return Err(corrupt("a file is over the size cap"));
			}
			total = total.saturating_add(file.size);
			if !is_lower_hex_sha256(&file.sha256) {
				return Err(corrupt("a hash is not 64 lower-case hexadecimal digits"));
			}
			if !seen.insert(fold(&file.name)) {
				return Err(corrupt("duplicate names or names equal after case-folding"));
			}
		}
		if total > MAX_BACKUP_BYTES {
			return Err(corrupt("the backup is over the total size cap"));
		}
		Ok(())
	}
}

/// How the files of a backup directory differ from its manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DirMismatch {
	/// A listed file is missing, is not a regular file, or has another size.
	Altered,
	/// The directory holds something the manifest does not list.
	Extra,
}

/// Compares the direct entries of `dir` (read with `symlink_metadata`, never opened) with the
/// manifest: the regular files other than the manifest must be exactly the listed ones, with
/// the listed sizes. Returns the sum of the sizes found.
pub(crate) fn compare_dir(dir: &Path, manifest: &BackupManifest) -> Result<u64, DirMismatch> {
	let listed: BTreeMap<&str, u64> = manifest
		.files
		.iter()
		.map(|f| (f.name.as_str(), f.size))
		.collect();
	let entries = fs::read_dir(dir).map_err(|_| DirMismatch::Altered)?;
	let mut found = BTreeMap::new();
	for (count, entry) in entries.enumerate() {
		// The manifest and at most MAX_BACKUP_FILES files: a longer directory has extras.
		if count > MAX_BACKUP_FILES + 1 {
			return Err(DirMismatch::Extra);
		}
		let entry = entry.map_err(|_| DirMismatch::Altered)?;
		let name = entry.file_name().to_string_lossy().into_owned();
		if name == MANIFEST_FILE {
			continue;
		}
		let meta = fs::symlink_metadata(entry.path()).map_err(|_| DirMismatch::Altered)?;
		if is_link(&meta) || !meta.is_file() || !listed.contains_key(name.as_str()) {
			return Err(DirMismatch::Extra);
		}
		found.insert(name, meta.len());
	}
	let mut sum: u64 = 0;
	for (name, size) in &listed {
		match found.get(*name) {
			Some(actual) if actual == size => sum = sum.saturating_add(*size),
			_ => return Err(DirMismatch::Altered),
		}
	}
	Ok(sum)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::HasErrorCode;

	fn sample() -> BackupManifest {
		BackupManifest {
			schema_version: MANIFEST_VERSION,
			backup_id: BackupId::parse("20261128T120000Z").expect("id"),
			created_at: "2026-11-28T12:00:00Z".to_owned(),
			reason: BackupReason::Manual,
			game_id: "SLUS-21672".to_owned(),
			build_id: None,
			files: vec![BackupFile {
				name: "card.ps2".to_owned(),
				size: 8,
				sha256: "0".repeat(64),
			}],
			extra: Extra::new(),
		}
	}

	fn code(m: &BackupManifest) -> Option<&'static str> {
		let id = BackupId::parse("20261128T120000Z").expect("id");
		m.check(&id, "SLUS-21672").err().and_then(|e| e.code())
	}

	#[test]
	fn a_wellformed_manifest_passes_the_checks() {
		assert_eq!(code(&sample()), None);
	}

	#[test]
	fn the_shape_checks_refuse_each_defect_with_its_code() {
		let mut m = sample();
		m.backup_id = BackupId::parse("20261128T120001Z").expect("id");
		assert_eq!(code(&m), Some("RF-LIB-003"));
		let mut m = sample();
		m.game_id = "SLUS-00000".to_owned();
		assert_eq!(code(&m), Some("RF-LIB-003"));
		let mut m = sample();
		m.files[0].sha256 = "A".repeat(64);
		assert_eq!(code(&m), Some("RF-LIB-003"));
		let mut m = sample();
		m.files[0].size = MAX_SAVE_FILE_BYTES + 1;
		assert_eq!(code(&m), Some("RF-LIB-003"));
		let mut m = sample();
		m.files = (0..=MAX_BACKUP_FILES)
			.map(|i| BackupFile {
				name: format!("f{i}"),
				size: 1,
				sha256: "0".repeat(64),
			})
			.collect();
		assert_eq!(code(&m), Some("RF-LIB-003"));
		let mut m = sample();
		let again = m.files[0].clone();
		m.files.push(BackupFile {
			name: "CARD.ps2".to_owned(),
			..again
		});
		assert_eq!(code(&m), Some("RF-LIB-003"), "case-colliding names");
		let mut m = sample();
		m.files = (0..5)
			.map(|i| BackupFile {
				name: format!("f{i}"),
				size: MAX_SAVE_FILE_BYTES,
				sha256: "0".repeat(64),
			})
			.collect();
		assert_eq!(code(&m), Some("RF-LIB-003"), "over the total");
		for bad in [
			"../card.ps2",
			"backup-manifest.json",
			"backups",
			"a/b",
			"CON",
		] {
			let mut m = sample();
			m.files[0].name = bad.to_owned();
			assert_eq!(code(&m), Some("RF-IO-004"), "{bad}");
		}
	}

	#[test]
	fn unknown_fields_are_kept() {
		let mut text = serde_json::to_value(sample()).expect("value");
		text["future"] = serde_json::json!(true);
		let back: BackupManifest = serde_json::from_value(text).expect("back");
		assert_eq!(back.extra.get("future"), Some(&serde_json::json!(true)));
	}
}
