//! `games/<GameId>/patches/index.json`: the versioned record of a game's patches.
//!
//! The file lives in the user's data directory, so it is untrusted on load: it is size
//! checked before parsing, read through the bounded reader, and every record is revalidated
//! (names with the canonical rule, text fields with the text-field rule, hashes, origin).
//! A record that fails makes the whole index corrupt (`RF-LIB-003`).

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use reforgeon_disc::GameId;
use serde::{Deserialize, Serialize};

use super::limits::{MAX_AUTHOR_CHARS, MAX_DESCRIPTION_CHARS};
use super::name::{collision_key, validate_patch_name};
use super::validate::validate_patch_text;
use super::{MAX_INDEX_BYTES, MAX_PATCH_BYTES, MAX_PATCHES_PER_GAME, MAX_STORED_BYTES};
use crate::atomic::{FileOps, RealFileOps, write_atomic_with};
use crate::error::{CoreError, ErrorCode};
use crate::schema::{Extra, MAX_STORED_READ, SchemaPolicy, read_versioned_readonly};
use crate::time::utc_now;

/// Current `schema_version` of `patches/index.json`.
pub(crate) const INDEX_SCHEMA_VERSION: u32 = 1;
const INDEX_POLICY: SchemaPolicy = SchemaPolicy::new(INDEX_SCHEMA_VERSION);
const MAX_DISC_VERSION_CHARS: usize = 64;
const MAX_TIMESTAMP_BYTES: usize = 40;

/// One stored patch (SDD-000 section 11.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PatchRecord {
	pub name: String,
	pub sha256: String,
	pub size_bytes: u64,
	pub description: String,
	pub author: String,
	pub origin: String,
	pub enabled: bool,
	pub added_at: String,
	pub game_id: String,
	pub disc_version: Option<String>,
	pub declared_crc: Option<String>,
	#[serde(flatten)]
	pub extra: Extra,
}

/// The whole file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PatchIndex {
	pub schema_version: u32,
	pub updated_at: String,
	pub patches: Vec<PatchRecord>,
	#[serde(flatten)]
	pub extra: Extra,
}

fn corrupt(what: &str) -> CoreError {
	CoreError::library(
		ErrorCode::LIB_STORED_FILE,
		format!("stored file is corrupt: {what}"),
	)
}

impl PatchIndex {
	pub(crate) fn empty() -> Self {
		Self {
			schema_version: INDEX_SCHEMA_VERSION,
			updated_at: utc_now(),
			patches: Vec::new(),
			extra: Extra::new(),
		}
	}

	/// Reads and validates the index at `path`; a missing file is an empty index.
	///
	/// # Errors
	/// `RF-LIB-003` for a corrupt, oversize or too new file; an `RF-IO-*` code on read failure.
	pub(crate) fn load(path: &Path) -> Result<Self, CoreError> {
		match fs::symlink_metadata(path) {
			Ok(meta) => {
				if meta.len() > MAX_INDEX_BYTES {
					return Err(corrupt("index is larger than the limit"));
				}
			}
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::empty()),
			Err(e) => return Err(CoreError::from_io(&e, "read patch index")),
		}
		// Read-only: a load never writes, not even a migration backup; only `save` writes,
		// and its callers hold the game lock.
		let index: Self = read_versioned_readonly(path, &INDEX_POLICY, MAX_STORED_READ)?;
		index.validate()?;
		Ok(index)
	}

	/// Validates and writes the index atomically, stamping `updated_at`.
	///
	/// # Errors
	/// `RF-LIB-003` when a record is invalid (nothing is written); `RF-IO-005` on write failure.
	pub(crate) fn save(&mut self, path: &Path) -> Result<(), CoreError> {
		self.save_with(&RealFileOps, path)
	}

	/// [`PatchIndex::save`] over a chosen [`FileOps`], so a test can fail the write.
	pub(crate) fn save_with(&mut self, ops: &dyn FileOps, path: &Path) -> Result<(), CoreError> {
		self.updated_at = utc_now();
		self.validate()?;
		let mut bytes = serde_json::to_vec_pretty(self).map_err(|_| {
			CoreError::storage(ErrorCode::IO_ATOMIC_WRITE, "record could not be serialised")
		})?;
		bytes.push(b'\n');
		write_atomic_with(ops, path, &bytes)
	}

	/// Every rule of an index record, applied on load and before a write.
	pub(crate) fn validate(&self) -> Result<(), CoreError> {
		if self.schema_version != INDEX_SCHEMA_VERSION {
			return Err(corrupt("wrong schema_version"));
		}
		if self.updated_at.len() > MAX_TIMESTAMP_BYTES {
			return Err(corrupt("invalid timestamp"));
		}
		if self.patches.len() > MAX_PATCHES_PER_GAME {
			return Err(corrupt("too many patch records"));
		}
		let mut seen = HashSet::new();
		let mut total: u64 = 0;
		for record in &self.patches {
			record.validate()?;
			if !seen.insert(collision_key(&record.name)) {
				return Err(corrupt("two records share a name"));
			}
			total = total.saturating_add(record.size_bytes);
		}
		if total > MAX_STORED_BYTES {
			return Err(corrupt("records exceed the stored size limit"));
		}
		Ok(())
	}
}

impl PatchRecord {
	fn validate(&self) -> Result<(), CoreError> {
		validate_patch_name(&self.name).map_err(|_| corrupt("invalid patch name"))?;
		if !is_lower_hex(&self.sha256, 64) {
			return Err(corrupt("invalid patch hash"));
		}
		if self.size_bytes > MAX_PATCH_BYTES {
			return Err(corrupt("invalid patch size"));
		}
		validate_patch_text(&self.description, MAX_DESCRIPTION_CHARS)
			.map_err(|_| corrupt("invalid description"))?;
		validate_patch_text(&self.author, MAX_AUTHOR_CHARS)
			.map_err(|_| corrupt("invalid author"))?;
		if !origin_is_valid(&self.origin) {
			return Err(corrupt("invalid origin"));
		}
		if self.added_at.len() > MAX_TIMESTAMP_BYTES {
			return Err(corrupt("invalid timestamp"));
		}
		if self.game_id.parse::<GameId>().is_err() {
			return Err(corrupt("invalid game id"));
		}
		if let Some(version) = &self.disc_version {
			validate_patch_text(version, MAX_DISC_VERSION_CHARS)
				.map_err(|_| corrupt("invalid disc version"))?;
		}
		if let Some(crc) = &self.declared_crc
			&& !(crc.len() == 8 && crc.bytes().all(|b| b.is_ascii_hexdigit()))
		{
			return Err(corrupt("invalid declared checksum"));
		}
		Ok(())
	}
}

fn is_lower_hex(text: &str, len: usize) -> bool {
	text.len() == len && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// True for `^[a-z0-9][a-z0-9-]{0,31}$`.
pub(crate) fn provider_id_is_valid(id: &str) -> bool {
	let mut bytes = id.bytes();
	let first_ok = bytes
		.next()
		.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
	first_ok
		&& id.len() <= 32
		&& id
			.bytes()
			.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// True for `user` and for `lookup:<provider-id>`.
pub(crate) fn origin_is_valid(origin: &str) -> bool {
	origin == "user"
		|| origin
			.strip_prefix("lookup:")
			.is_some_and(provider_id_is_valid)
}

#[cfg(test)]
mod tests {
	use std::fs;

	use super::*;
	use crate::HasErrorCode;

	fn record(name: &str) -> PatchRecord {
		PatchRecord {
			name: name.to_owned(),
			sha256: "a".repeat(64),
			size_bytes: 10,
			description: "synthetic description".to_owned(),
			author: "someone".to_owned(),
			origin: "user".to_owned(),
			enabled: false,
			added_at: "2026-01-01T00:00:00Z".to_owned(),
			game_id: "SLUS-21672".to_owned(),
			disc_version: Some("1.00".to_owned()),
			declared_crc: None,
			extra: Extra::new(),
		}
	}

	fn index(records: Vec<PatchRecord>) -> PatchIndex {
		PatchIndex {
			schema_version: 1,
			updated_at: "2026-01-01T00:00:00Z".to_owned(),
			patches: records,
			extra: Extra::new(),
		}
	}

	fn write(dir: &Path, index: &PatchIndex) -> std::path::PathBuf {
		let path = dir.join("index.json");
		let mut bytes = serde_json::to_vec_pretty(index).expect("json");
		bytes.push(b'\n');
		fs::write(&path, bytes).expect("write");
		path
	}

	fn load_code(index: &PatchIndex) -> Option<&'static str> {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = write(dir.path(), index);
		PatchIndex::load(&path).err().and_then(|e| e.code())
	}

	#[test]
	fn a_missing_index_is_empty_and_a_round_trip_is_byte_stable() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("index.json");
		let loaded = PatchIndex::load(&path).expect("missing is empty");
		assert_eq!(loaded.patches.len(), 0);

		let mut original = index(vec![
			record("synthetic-a.pnach"),
			record("synthetic-b.pnach"),
		]);
		original.patches[1].enabled = true;
		original.patches[1].origin = "lookup:some-provider".to_owned();
		original.patches[1].declared_crc = Some("abcdef12".to_owned());
		original.save(&path).expect("save");
		let first = fs::read(&path).expect("read");
		let mut again = PatchIndex::load(&path).expect("load");
		assert_eq!(again.patches, original.patches);
		again.save(&path).expect("save again");
		let second: serde_json::Value =
			serde_json::from_slice(&fs::read(&path).expect("read")).expect("json");
		let mut first_value: serde_json::Value = serde_json::from_slice(&first).expect("json");
		first_value["updated_at"] = second["updated_at"].clone();
		assert_eq!(first_value, second, "only updated_at may change");
	}

	#[test]
	fn unknown_fields_survive_a_rewrite() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("index.json");
		let text = r#"{"schema_version":1,"updated_at":"t","patches":[],"future":{"k":1}}"#;
		fs::write(&path, text).expect("write");
		let mut loaded = PatchIndex::load(&path).expect("load");
		loaded.save(&path).expect("save");
		let value: serde_json::Value =
			serde_json::from_slice(&fs::read(&path).expect("read")).expect("json");
		assert_eq!(value["future"]["k"], 1);
	}

	#[test]
	fn a_newer_version_is_refused_and_the_file_is_untouched() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("index.json");
		let text = r#"{"schema_version":2,"updated_at":"t","patches":[]}"#;
		fs::write(&path, text).expect("write");
		let e = PatchIndex::load(&path).expect_err("newer");
		assert_eq!(e.code(), Some("RF-LIB-003"));
		assert_eq!(fs::read_to_string(&path).expect("read"), text);
	}

	#[test]
	fn an_oversize_index_is_refused_before_parsing() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("index.json");
		let size = usize::try_from(MAX_INDEX_BYTES).expect("fits") + 1;
		fs::write(&path, vec![b' '; size]).expect("write");
		assert_eq!(
			PatchIndex::load(&path).err().and_then(|e| e.code()),
			Some("RF-LIB-003")
		);
	}

	#[test]
	fn more_than_256_records_are_refused() {
		let many: Vec<PatchRecord> = (0..257)
			.map(|n| record(&format!("synthetic-{n:04}.pnach")))
			.collect();
		assert_eq!(load_code(&index(many)), Some("RF-LIB-003"));
		let at_cap: Vec<PatchRecord> = (0..256)
			.map(|n| record(&format!("synthetic-{n:04}.pnach")))
			.collect();
		assert_eq!(load_code(&index(at_cap)), None);
	}

	#[test]
	fn duplicate_and_case_colliding_names_are_refused() {
		let dup = index(vec![
			record("synthetic-a.pnach"),
			record("synthetic-a.pnach"),
		]);
		assert_eq!(load_code(&dup), Some("RF-LIB-003"));
		let case = index(vec![
			record("Synthetic-a.pnach"),
			record("synthetic-A.pnach"),
		]);
		assert_eq!(load_code(&case), Some("RF-LIB-003"));
	}

	#[test]
	fn a_hostile_record_makes_the_index_corrupt() {
		let cases: Vec<(&str, PatchRecord)> = {
			let mut v = Vec::new();
			let mut r = record("synthetic-a.pnach");
			r.name = "../x.pnach".to_owned();
			v.push(("traversal name", r));
			let mut r = record("synthetic-a.pnach");
			r.name = "synthetic-a.PNACH".to_owned();
			v.push(("upper-case extension", r));
			let mut r = record("synthetic-a.pnach");
			r.name = "a..b.pnach".to_owned();
			v.push(("dot dot", r));
			let mut r = record("synthetic-a.pnach");
			r.name = "CON.pnach".to_owned();
			v.push(("device name", r));
			let mut r = record("synthetic-a.pnach");
			r.description = "bad\u{202e}text".to_owned();
			v.push(("bidi description", r));
			let mut r = record("synthetic-a.pnach");
			r.description = "line\nbreak".to_owned();
			v.push(("line break", r));
			let mut r = record("synthetic-a.pnach");
			r.author = "x".repeat(101);
			v.push(("long author", r));
			let mut r = record("synthetic-a.pnach");
			r.description = "x".repeat(201);
			v.push(("long description", r));
			let mut r = record("synthetic-a.pnach");
			r.origin = "lookup:Bad Id".to_owned();
			v.push(("bad origin", r));
			let mut r = record("synthetic-a.pnach");
			r.origin = "lookup:".to_owned();
			v.push(("empty provider", r));
			let mut r = record("synthetic-a.pnach");
			r.origin = format!("lookup:{}", "a".repeat(33));
			v.push(("long provider", r));
			let mut r = record("synthetic-a.pnach");
			r.sha256 = "A".repeat(64);
			v.push(("upper-case hash", r));
			let mut r = record("synthetic-a.pnach");
			r.sha256 = "a".repeat(63);
			v.push(("short hash", r));
			let mut r = record("synthetic-a.pnach");
			r.declared_crc = Some("abc".to_owned());
			v.push(("short crc", r));
			let mut r = record("synthetic-a.pnach");
			r.declared_crc = Some("abcdefgh".to_owned());
			v.push(("non-hex crc", r));
			let mut r = record("synthetic-a.pnach");
			r.size_bytes = MAX_PATCH_BYTES + 1;
			v.push(("oversize record", r));
			let mut r = record("synthetic-a.pnach");
			r.game_id = "../x".to_owned();
			v.push(("bad game id", r));
			v
		};
		for (what, bad) in cases {
			assert_eq!(load_code(&index(vec![bad])), Some("RF-LIB-003"), "{what}");
		}
	}

	#[test]
	fn the_stored_total_is_capped() {
		let mut records = Vec::new();
		for n in 0..17 {
			let mut r = record(&format!("synthetic-{n:02}.pnach"));
			r.size_bytes = MAX_PATCH_BYTES;
			records.push(r);
		}
		assert_eq!(load_code(&index(records)), Some("RF-LIB-003"));
	}

	#[test]
	fn a_corrupt_index_is_never_written() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("index.json");
		let mut bad = index(vec![record("../x.pnach")]);
		assert!(bad.save(&path).is_err());
		assert!(!path.exists());
	}

	#[test]
	fn origins_and_provider_ids_follow_their_patterns() {
		assert!(origin_is_valid("user"));
		assert!(origin_is_valid("lookup:a"));
		assert!(origin_is_valid("lookup:0-9-a"));
		assert!(!origin_is_valid("User"));
		assert!(!origin_is_valid("lookup:-a"));
		assert!(!origin_is_valid("lookup:A"));
		assert!(provider_id_is_valid(&"a".repeat(32)));
		assert!(!provider_id_is_valid(&"a".repeat(33)));
		assert!(!provider_id_is_valid(""));
	}
}
