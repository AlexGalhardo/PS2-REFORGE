//! Enabling, disabling and removing patches, and the enabled set (EPIC-011 section 6.3).

use reforgeon_disc::GameId;

use super::index::{PatchIndex, PatchRecord};
use super::name::{collision_key, normalize_patch_name};
use super::status::patch_set_sha256;
use super::store::{game_lock, not_found, rejected, view_of};
use super::{EnabledFile, EnabledSet, PatchStatus, PatchView, PatchesApi};
use crate::atomic::{FileOps, RealFileOps};
use crate::error::{CoreError, ErrorCode};

impl PatchesApi<'_> {
	/// Enables or disables a patch. Enabling needs status `ok`.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-PATCH-001` for a name that breaks the name rule;
	/// `RF-PATCH-002` when the patch is not stored; `RF-PATCH-006` when enabling a patch that
	/// is incompatible, changed or missing; `RF-LIB-006` while the game is busy.
	pub fn set_enabled(
		&self,
		id: &GameId,
		name: &str,
		enabled: bool,
	) -> Result<PatchView, CoreError> {
		let name = normalize_patch_name(name).map_err(|why| rejected(None, &why))?;
		self.services.library.get(id)?;
		let _guard = game_lock(&self.locks(), id)?;
		self.services.library.get(id)?;
		let mut index = PatchIndex::load(&self.index_path(id))?;
		let at = position(&index, &name)?;
		let disc_version = self.current_disc_version(id)?;
		let status = self.status_of(id, &index.patches[at], disc_version.as_deref())?;
		if enabled && status != PatchStatus::Ok {
			return Err(CoreError::library(
				ErrorCode::PATCH_NOT_ENABLEABLE,
				"the patch cannot be enabled",
			)
			.with_detail(format!("status {}", status.as_str())));
		}
		if index.patches[at].enabled != enabled {
			index.patches[at].enabled = enabled;
			index.save(&self.index_path(id))?;
		}
		Ok(view_of(&index.patches[at], status))
	}

	/// Deletes a stored patch and its record. The caller confirms; the index is written first
	/// and the file deleted second.
	///
	/// # Errors
	/// As [`PatchesApi::set_enabled`] without `RF-PATCH-006`; `RF-IO-*` when the file cannot
	/// be deleted after the index was written (the file is then listed as unregistered).
	pub fn remove(&self, id: &GameId, name: &str) -> Result<(), CoreError> {
		self.remove_with(&RealFileOps, id, name)
	}

	pub(crate) fn remove_with(
		&self,
		ops: &dyn FileOps,
		id: &GameId,
		name: &str,
	) -> Result<(), CoreError> {
		let name = normalize_patch_name(name).map_err(|why| rejected(None, &why))?;
		self.services.library.get(id)?;
		let _guard = game_lock(&self.locks(), id)?;
		self.services.library.get(id)?;
		let mut index = PatchIndex::load(&self.index_path(id))?;
		let at = position(&index, &name)?;
		let record = index.patches.remove(at);
		let path = self.patch_path(id, &record.name)?;
		index.save_with(ops, &self.index_path(id))?;
		match ops.remove_file(&path) {
			Ok(()) => Ok(()),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
			Err(e) => Err(CoreError::from_io(&e, "delete patch file")),
		}
	}

	/// The ordered enabled `ok` patches as absolute paths with their verified hashes, and the
	/// hash of the set. A snapshot: a file can change after it is returned, so the consumer
	/// shall revalidate each hash or stage a copy before use.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-LIB-003` for a corrupt index; `RF-IO-*`.
	pub fn enabled_set(&self, id: &GameId) -> Result<EnabledSet, CoreError> {
		let (index, statuses) = self.statuses(id)?;
		let mut files = Vec::new();
		let mut items = Vec::new();
		for (record, status) in index.patches.iter().zip(statuses) {
			if record.enabled && status == PatchStatus::Ok {
				let path = self.patch_path(id, &record.name)?;
				files.push(EnabledFile {
					path: std::path::absolute(&path).unwrap_or(path),
					sha256: record.sha256.clone(),
				});
				items.push((record.name.as_str(), record.sha256.as_str()));
			}
		}
		let sha256 = patch_set_sha256(&items);
		Ok(EnabledSet { files, sha256 })
	}
}

fn position(index: &PatchIndex, name: &str) -> Result<usize, CoreError> {
	let key = collision_key(name);
	index
		.patches
		.iter()
		.position(|r: &PatchRecord| collision_key(&r.name) == key)
		.ok_or_else(not_found)
}

#[cfg(test)]
mod tests {
	use std::fs;
	use std::io;
	use std::path::Path;

	use super::*;
	use crate::patches::NewPatch;
	use crate::patches::testkit::{Env, env, source};
	use crate::{Core, CoreOptions, HasErrorCode};

	fn add(env: &Env, name: &str, bytes: &[u8]) {
		let path = source(env, name, bytes);
		env.core
			.patches()
			.add(&env.id, &path, NewPatch::default())
			.expect("add");
	}

	fn enable(env: &Env, name: &str, on: bool) -> Result<PatchView, CoreError> {
		env.core.patches().set_enabled(&env.id, name, on)
	}

	fn code<T>(r: Result<T, CoreError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	#[test]
	fn enabling_survives_a_reopen_of_the_core() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let view = enable(&env, "synthetic-a.pnach", true).expect("enable");
		assert!(view.enabled);
		let data = env.core.data_dir().to_path_buf();
		let reopened = Core::open(CoreOptions {
			data_dir: data,
			offline: false,
		})
		.expect("reopen");
		let set = reopened.patches().enabled_set(&env.id).expect("set");
		assert_eq!(set.files.len(), 1);
		assert!(set.sha256.is_some());
	}

	#[test]
	fn enabling_a_patch_that_is_not_ok_is_refused() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		add(&env, "synthetic-b.pnach", b"two\n");
		add(&env, "synthetic-c.pnach", b"three\n");
		let dir = env.core.layout().patches_dir(&env.id);
		fs::write(dir.join("synthetic-a.pnach"), b"ONE\n").expect("tamper");
		fs::remove_file(dir.join("synthetic-b.pnach")).expect("delete");
		let patches = env.core.patches();
		let path = patches.index_path(&env.id);
		let mut index = PatchIndex::load(&path).expect("index");
		index.patches[2].disc_version = Some("9.99".to_owned());
		index.save(&path).expect("save");
		for name in [
			"synthetic-a.pnach",
			"synthetic-b.pnach",
			"synthetic-c.pnach",
		] {
			assert_eq!(
				code(enable(&env, name, true)),
				Some("RF-PATCH-006"),
				"{name}"
			);
		}
		assert_eq!(
			code(enable(&env, "synthetic-zzz.pnach", true)),
			Some("RF-PATCH-002")
		);
		assert_eq!(code(enable(&env, "bad name", true)), Some("RF-PATCH-001"));
	}

	#[test]
	fn an_incompatible_enabled_patch_is_absent_from_the_files() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		add(&env, "synthetic-b.pnach", b"two\n");
		enable(&env, "synthetic-a.pnach", true).expect("enable a");
		enable(&env, "synthetic-b.pnach", true).expect("enable b");
		let patches = env.core.patches();
		let path = patches.index_path(&env.id);
		let mut index = PatchIndex::load(&path).expect("index");
		index.patches[0].disc_version = Some("9.99".to_owned());
		index.save(&path).expect("save");
		let set = patches.enabled_set(&env.id).expect("set");
		assert_eq!(set.files.len(), 1);
		assert!(set.files[0].path.ends_with("synthetic-b.pnach"));
		let listing = patches.list(&env.id).expect("list");
		assert_eq!(listing.patches[0].status, PatchStatus::Incompatible);
		assert!(
			listing.patches[0].enabled,
			"the flag stays, the set skips it"
		);
	}

	#[test]
	fn files_carry_the_verified_hash_in_insertion_order_and_a_disabled_one_is_absent() {
		let env = env();
		add(&env, "synthetic-b.pnach", b"two\n");
		add(&env, "synthetic-a.pnach", b"one\n");
		add(&env, "synthetic-c.pnach", b"three\n");
		enable(&env, "synthetic-b.pnach", true).expect("b");
		enable(&env, "synthetic-a.pnach", true).expect("a");
		let set = env.core.patches().enabled_set(&env.id).expect("set");
		let names: Vec<_> = set
			.files
			.iter()
			.map(|f| {
				f.path
					.file_name()
					.expect("name")
					.to_string_lossy()
					.into_owned()
			})
			.collect();
		assert_eq!(names, ["synthetic-b.pnach", "synthetic-a.pnach"]);
		for f in &set.files {
			assert!(f.path.is_absolute());
			let bytes = fs::read(&f.path).expect("read");
			assert_eq!(super::super::validate::sha256_hex(&bytes), f.sha256);
		}
	}

	#[test]
	fn the_set_hash_is_none_when_empty_stable_and_changes_with_any_change() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		add(&env, "synthetic-b.pnach", b"two\n");
		let patches = env.core.patches();
		assert_eq!(patches.enabled_set(&env.id).expect("set").sha256, None);
		enable(&env, "synthetic-a.pnach", true).expect("a");
		let only_a = patches.enabled_set(&env.id).expect("set").sha256;
		assert!(only_a.is_some());
		assert_eq!(patches.enabled_set(&env.id).expect("set").sha256, only_a);
		enable(&env, "synthetic-b.pnach", true).expect("b");
		let both = patches.enabled_set(&env.id).expect("set").sha256;
		assert_ne!(both, only_a);
		enable(&env, "synthetic-b.pnach", false).expect("off");
		assert_eq!(patches.enabled_set(&env.id).expect("set").sha256, only_a);
		let listing = patches.list(&env.id).expect("list");
		assert_eq!(listing.patch_set_sha256, only_a);
		// Content change: the file no longer matches, so it leaves the set.
		let dir = env.core.layout().patches_dir(&env.id);
		fs::write(dir.join("synthetic-a.pnach"), b"ONE\n").expect("tamper");
		assert_eq!(patches.enabled_set(&env.id).expect("set").sha256, None);
	}

	#[test]
	fn disabling_a_changed_patch_is_allowed() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		enable(&env, "synthetic-a.pnach", true).expect("enable");
		let dir = env.core.layout().patches_dir(&env.id);
		fs::write(dir.join("synthetic-a.pnach"), b"ONE\n").expect("tamper");
		let view = enable(&env, "synthetic-a.pnach", false).expect("disable");
		assert!(!view.enabled);
		assert_eq!(view.status, PatchStatus::Changed);
	}

	#[test]
	fn remove_deletes_the_record_and_the_file() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		add(&env, "synthetic-b.pnach", b"two\n");
		env.core
			.patches()
			.remove(&env.id, "Synthetic-A.PNACH")
			.expect("remove");
		let listing = env.core.patches().list(&env.id).expect("list");
		assert_eq!(listing.patches.len(), 1);
		let dir = env.core.layout().patches_dir(&env.id);
		assert!(!dir.join("synthetic-a.pnach").exists());
		assert_eq!(
			code(env.core.patches().remove(&env.id, "synthetic-a.pnach")),
			Some("RF-PATCH-002")
		);
	}

	struct FailFileDelete;

	impl FileOps for FailFileDelete {
		fn create_and_write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
			RealFileOps.create_and_write(path, bytes)
		}
		fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
			RealFileOps.rename(from, to)
		}
		fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
			RealFileOps.read(path)
		}
		fn remove_file(&self, path: &Path) -> io::Result<()> {
			if path.extension().is_some_and(|e| e == "pnach") {
				return Err(io::Error::other("injected fault"));
			}
			RealFileOps.remove_file(path)
		}
		fn sync_dir(&self, dir: &Path) -> io::Result<()> {
			RealFileOps.sync_dir(dir)
		}
	}

	#[test]
	fn remove_writes_the_index_first_so_a_failed_delete_leaves_an_unregistered_file() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let e = env
			.core
			.patches()
			.remove_with(&FailFileDelete, &env.id, "synthetic-a.pnach")
			.expect_err("injected");
		assert_eq!(e.code(), Some("RF-IO-001"));
		let listing = env.core.patches().list(&env.id).expect("list");
		assert_eq!(listing.patches.len(), 0);
		assert_eq!(listing.unregistered, vec!["synthetic-a.pnach".to_owned()]);
	}

	#[test]
	fn a_busy_game_refuses_mutations() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let _held = env
			.core
			.patches()
			.locks()
			.acquire(&crate::LockName::Game(env.id.clone()))
			.expect("lock");
		std::thread::scope(|scope| {
			let worker = scope.spawn(|| {
				(
					code(
						env.core
							.patches()
							.set_enabled(&env.id, "synthetic-a.pnach", true),
					),
					code(env.core.patches().remove(&env.id, "synthetic-a.pnach")),
				)
			});
			let (set, remove) = worker.join().expect("thread");
			assert_eq!(set, Some("RF-LIB-006"));
			assert_eq!(remove, Some("RF-LIB-006"));
		});
	}
}
