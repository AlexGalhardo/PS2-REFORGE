//! `list`, `show` and the status of a patch (EPIC-011 sections 6.3 and 6.4).
//!
//! Status order when several apply: `incompatible` (the record belongs to another game or
//! disc version) wins over `missing`, which wins over `changed`; only `ok` is usable.

use std::collections::HashSet;
use std::fs;

use reforgeon_disc::GameId;
use sha2::{Digest, Sha256};

use super::index::{PatchIndex, PatchRecord};
use super::name::{collision_key, normalize_patch_name, validate_patch_name};
use super::store::{not_found, rejected, view_of};
use super::validate::{hex_lower, sha256_hex};
use super::{MAX_PATCH_BYTES, PatchListing, PatchStatus, PatchView, PatchesApi};
use crate::error::CoreError;
use crate::schema::read_regular_capped;

/// SHA-256 of `reforge-patch-set-v1`, a line feed, and for each `(name, sha256)` in order
/// `<name>`, a NUL byte, `<sha256>` and a line feed. An empty set has no hash.
pub(crate) fn patch_set_sha256(items: &[(&str, &str)]) -> Option<String> {
	if items.is_empty() {
		return None;
	}
	let mut hasher = Sha256::new();
	hasher.update(b"reforge-patch-set-v1\n");
	for (name, sha) in items {
		hasher.update(name.as_bytes());
		hasher.update([0u8]);
		hasher.update(sha.as_bytes());
		hasher.update(b"\n");
	}
	Some(hex_lower(&hasher.finalize()))
}

impl PatchesApi<'_> {
	/// The status of one record against its file and the game.
	pub(crate) fn status_of(
		&self,
		id: &GameId,
		record: &PatchRecord,
		disc_version: Option<&str>,
	) -> Result<PatchStatus, CoreError> {
		if record.game_id != id.as_str() || record.disc_version.as_deref() != disc_version {
			return Ok(PatchStatus::Incompatible);
		}
		let path = self.patch_path(id, &record.name)?;
		match fs::symlink_metadata(&path) {
			Ok(_) => {}
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(PatchStatus::Missing),
			Err(e) => return Err(CoreError::from_io(&e, "read patch file")),
		}
		// A link, a directory or an oversize file is no longer the file that was stored.
		let Ok(bytes) = read_regular_capped(&path, MAX_PATCH_BYTES) else {
			return Ok(PatchStatus::Changed);
		};
		if bytes.len() as u64 == record.size_bytes && sha256_hex(&bytes) == record.sha256 {
			Ok(PatchStatus::Ok)
		} else {
			Ok(PatchStatus::Changed)
		}
	}

	/// The index with the status of every record, for a game that exists.
	pub(crate) fn statuses(
		&self,
		id: &GameId,
	) -> Result<(PatchIndex, Vec<PatchStatus>), CoreError> {
		self.services.library.get(id)?;
		let index = PatchIndex::load(&self.index_path(id))?;
		let disc_version = self.current_disc_version(id)?;
		let statuses = index
			.patches
			.iter()
			.map(|r| self.status_of(id, r, disc_version.as_deref()))
			.collect::<Result<Vec<_>, _>>()?;
		Ok((index, statuses))
	}

	/// Lists the game's patches with their status, the valid-named files of the patch
	/// directory that are not registered, and how many other entries were ignored.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-LIB-003` for a corrupt index; `RF-IO-*`.
	pub fn list(&self, id: &GameId) -> Result<PatchListing, CoreError> {
		let (index, statuses) = self.statuses(id)?;
		let enabled_ok: Vec<(&str, &str)> = index
			.patches
			.iter()
			.zip(&statuses)
			.filter(|(r, s)| r.enabled && **s == PatchStatus::Ok)
			.map(|(r, _)| (r.name.as_str(), r.sha256.as_str()))
			.collect();
		let registered: HashSet<String> = index
			.patches
			.iter()
			.map(|r| collision_key(&r.name))
			.collect();
		let (unregistered, ignored) = self.scan_directory(id, &registered)?;
		Ok(PatchListing {
			game_id: id.as_str().to_owned(),
			patches: index
				.patches
				.iter()
				.zip(statuses)
				.map(|(r, s)| view_of(r, s))
				.collect(),
			unregistered,
			ignored,
			patch_set_sha256: patch_set_sha256(&enabled_ok),
		})
	}

	/// One patch by name (a `.PNACH` extension in any case is accepted, and the name is
	/// matched ignoring case).
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-PATCH-001` for a name that breaks the name rule;
	/// `RF-PATCH-002` when the game has no such patch.
	pub fn show(&self, id: &GameId, name: &str) -> Result<PatchView, CoreError> {
		let name = normalize_patch_name(name).map_err(|why| rejected(None, &why))?;
		let (index, statuses) = self.statuses(id)?;
		let key = collision_key(&name);
		index
			.patches
			.iter()
			.zip(statuses)
			.find(|(r, _)| collision_key(&r.name) == key)
			.map(|(r, s)| view_of(r, s))
			.ok_or_else(not_found)
	}

	fn scan_directory(
		&self,
		id: &GameId,
		registered: &HashSet<String>,
	) -> Result<(Vec<String>, u32), CoreError> {
		let dir = self.services.layout.patches_dir(id);
		let entries = match fs::read_dir(&dir) {
			Ok(entries) => entries,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Vec::new(), 0)),
			Err(e) => return Err(CoreError::from_io(&e, "read patch directory")),
		};
		let mut unregistered = Vec::new();
		let mut ignored: u32 = 0;
		for entry in entries {
			let entry = entry.map_err(|e| CoreError::from_io(&e, "read patch directory"))?;
			let is_file = entry.file_type().is_ok_and(|t| t.is_file());
			let name = entry.file_name().to_str().map(str::to_owned);
			match name {
				Some(name) if is_file && validate_patch_name(&name).is_ok() => {
					if !registered.contains(&collision_key(&name)) {
						unregistered.push(name);
					}
				}
				_ => ignored = ignored.saturating_add(1),
			}
		}
		unregistered.sort();
		Ok((unregistered, ignored))
	}
}

#[cfg(test)]
mod tests {
	use std::fs;

	use super::*;
	use crate::HasErrorCode;
	use crate::patches::NewPatch;
	use crate::patches::testkit::{Env, env, source};

	fn add(env: &Env, name: &str, bytes: &[u8]) -> PatchView {
		let path = source(env, name, bytes);
		env.core
			.patches()
			.add(&env.id, &path, NewPatch::default())
			.expect("add")
	}

	fn status(env: &Env, name: &str) -> PatchStatus {
		env.core.patches().show(&env.id, name).expect("show").status
	}

	#[test]
	fn a_fresh_patch_is_ok_and_listed() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let listing = env.core.patches().list(&env.id).expect("list");
		assert_eq!(listing.game_id, "SLUS-21672");
		assert_eq!(listing.patches.len(), 1);
		assert_eq!(listing.patches[0].status, PatchStatus::Ok);
		assert_eq!(listing.unregistered.len(), 0);
		assert_eq!(listing.ignored, 1, "only index.json and its siblings");
		assert_eq!(listing.patch_set_sha256, None, "nothing is enabled");
	}

	#[test]
	fn a_tampered_file_is_changed_and_a_deleted_one_is_missing() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		add(&env, "synthetic-b.pnach", b"two\n");
		let dir = env.core.layout().patches_dir(&env.id);
		fs::write(dir.join("synthetic-a.pnach"), b"ONE\n").expect("tamper");
		fs::remove_file(dir.join("synthetic-b.pnach")).expect("delete");
		assert_eq!(status(&env, "synthetic-a.pnach"), PatchStatus::Changed);
		assert_eq!(status(&env, "synthetic-b.pnach"), PatchStatus::Missing);
		fs::write(dir.join("synthetic-a.pnach"), b"on3\n").expect("same size, other bytes");
		assert_eq!(status(&env, "synthetic-a.pnach"), PatchStatus::Changed);
	}

	#[test]
	fn a_directory_in_place_of_the_file_is_changed() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let dir = env.core.layout().patches_dir(&env.id);
		fs::remove_file(dir.join("synthetic-a.pnach")).expect("delete");
		fs::create_dir(dir.join("synthetic-a.pnach")).expect("dir");
		assert_eq!(status(&env, "synthetic-a.pnach"), PatchStatus::Changed);
	}

	#[test]
	fn a_record_for_another_disc_version_or_game_is_incompatible() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		add(&env, "synthetic-b.pnach", b"two\n");
		let patches = env.core.patches();
		let path = patches.index_path(&env.id);
		let mut index = PatchIndex::load(&path).expect("index");
		index.patches[0].disc_version = Some("2.00".to_owned());
		index.patches[1].game_id = "SLES-00001".to_owned();
		index.save(&path).expect("save");
		assert_eq!(status(&env, "synthetic-a.pnach"), PatchStatus::Incompatible);
		assert_eq!(status(&env, "synthetic-b.pnach"), PatchStatus::Incompatible);
	}

	#[test]
	fn an_absent_disc_version_on_both_sides_counts_as_equal() {
		let env = env();
		let path = env.core.layout().identity_path(&env.id);
		fs::remove_file(path).expect("no identity");
		add(&env, "synthetic-a.pnach", b"one\n");
		assert_eq!(status(&env, "synthetic-a.pnach"), PatchStatus::Ok);
		let idx = env.core.patches().index_path(&env.id);
		let index = PatchIndex::load(&idx).expect("index");
		assert_eq!(index.patches[0].disc_version, None);
	}

	#[test]
	fn unregistered_files_are_named_and_the_rest_is_only_counted() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let dir = env.core.layout().patches_dir(&env.id);
		fs::write(dir.join("synthetic-u.pnach"), b"x\n").expect("unregistered");
		fs::write(dir.join("not valid.pnach"), b"x\n").expect("bad name");
		fs::write(dir.join("notes.txt"), b"x\n").expect("other");
		fs::create_dir(dir.join("synthetic-d.pnach")).expect("dir");
		let listing = env.core.patches().list(&env.id).expect("list");
		assert_eq!(listing.unregistered, vec!["synthetic-u.pnach".to_owned()]);
		// index.json, not valid.pnach, notes.txt and the directory.
		assert_eq!(listing.ignored, 4);
		assert!(
			!serde_json::to_string(&listing)
				.expect("json")
				.contains("notes.txt"),
			"an ignored name is never returned"
		);
	}

	#[test]
	fn show_matches_ignoring_case_and_refuses_bad_names() {
		let env = env();
		add(&env, "Synthetic-A.pnach", b"one\n");
		let patches = env.core.patches();
		assert_eq!(
			patches
				.show(&env.id, "synthetic-a.PNACH")
				.expect("show")
				.name,
			"Synthetic-A.pnach"
		);
		assert_eq!(
			patches
				.show(&env.id, "synthetic-zzz.pnach")
				.err()
				.and_then(|e| e.code()),
			Some("RF-PATCH-002")
		);
		assert_eq!(
			patches
				.show(&env.id, "../x.pnach")
				.err()
				.and_then(|e| e.code()),
			Some("RF-PATCH-001")
		);
		let other = GameId::new("SLES-00001").expect("id");
		assert_eq!(
			patches.list(&other).err().and_then(|e| e.code()),
			Some("RF-LIB-001")
		);
	}

	#[test]
	fn the_set_hash_follows_the_documented_text() {
		assert_eq!(patch_set_sha256(&[]), None);
		let one = patch_set_sha256(&[("a.pnach", "ab")]).expect("hash");
		let expected = sha256_hex(b"reforge-patch-set-v1\na.pnach\0ab\n");
		assert_eq!(one, expected);
		let swapped = patch_set_sha256(&[("b.pnach", "x"), ("a.pnach", "y")]);
		let plain = patch_set_sha256(&[("a.pnach", "y"), ("b.pnach", "x")]);
		assert_ne!(swapped, plain, "order matters");
	}
}
