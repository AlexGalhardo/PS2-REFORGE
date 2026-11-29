//! Storing a patch: `add` (EPIC-011 sections 6.3 and 10).
//!
//! Residual race: between the collision check and the rename, a process outside the game
//! lock can create a file at the same name; `write_atomic` would replace it and keep a
//! backup. The game lock excludes every writer of this tool, not other processes. There is
//! no "register in place" path: an existing file in the directory is a collision, even the
//! source file itself, so `add` never overwrites or adopts a file it did not write.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use reforgeon_disc::GameId;

use super::index::{PatchIndex, PatchRecord};
use super::limits::{MAX_AUTHOR_CHARS, MAX_DESCRIPTION_CHARS};
use super::name::{collision_key, declared_crc, normalize_patch_name};
use super::validate::{sha256_hex, validate_patch_bytes, validate_patch_text};
use super::{
	MAX_PATCH_BYTES, MAX_PATCHES_PER_GAME, MAX_STORED_BYTES, NewPatch, PatchRejection, PatchStatus,
	PatchView, PatchesApi,
};
use crate::atomic::{FileOps, RealFileOps, write_atomic_with};
use crate::error::{CoreError, ErrorCode};
use crate::layout::create_private_dir;
use crate::locks::{LockGuard, LockManager, LockName};
use crate::records::{IdentityRecord, RECORD_POLICY};
use crate::schema::{MAX_STORED_READ, read_versioned_readonly};
use crate::time::utc_now;

/// An error for a refused patch, naming the validated file name and the rule broken.
pub(crate) fn rejected(name: Option<&str>, why: &PatchRejection) -> CoreError {
	let error = CoreError::library(ErrorCode::PATCH_REJECTED, "the patch was rejected");
	match name {
		Some(name) => error.with_detail(format!("{name}: {why}")),
		None => error.with_detail(why.to_string()),
	}
}

pub(crate) fn conflict(detail: &str) -> CoreError {
	CoreError::library(
		ErrorCode::PATCH_CONFLICT,
		"a patch with that name or a limit blocks this",
	)
	.with_detail(detail)
}

pub(crate) fn not_found() -> CoreError {
	CoreError::library(ErrorCode::PATCH_NOT_FOUND, "no such patch for this game")
}

/// The per-game lock without waiting, with the detail text `library remove` uses.
pub(crate) fn game_lock(locks: &LockManager, id: &GameId) -> Result<LockGuard, CoreError> {
	locks
		.clone()
		.with_timeout(Duration::ZERO)
		.acquire(&LockName::Game(id.clone()))
		.map_err(|_| {
			CoreError::library(ErrorCode::LIB_CONFLICT, "a job is active for this game")
				.with_detail("job active")
		})
}

impl PatchesApi<'_> {
	pub(crate) fn locks(&self) -> LockManager {
		LockManager::new(&self.services.layout)
	}

	pub(crate) fn index_path(&self, id: &GameId) -> PathBuf {
		self.services.layout.patches_dir(id).join("index.json")
	}

	/// The path of a stored patch inside the game's patch directory, confined to the tree.
	pub(crate) fn patch_path(&self, id: &GameId, name: &str) -> Result<PathBuf, CoreError> {
		self.services
			.layout
			.confine(&self.services.layout.patches_dir(id).join(name))
	}

	/// The `disc_version` of the game's `identity.json`; none when it has no identity yet.
	pub(crate) fn current_disc_version(&self, id: &GameId) -> Result<Option<String>, CoreError> {
		let path = self.services.layout.identity_path(id);
		if fs::symlink_metadata(&path).is_err() {
			return Ok(None);
		}
		let record: IdentityRecord =
			read_versioned_readonly(&path, &RECORD_POLICY, MAX_STORED_READ)?;
		Ok(record.disc_version)
	}

	/// Stores a copy of the user's file, disabled, with origin `user`.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-PATCH-001` for a refused name, path, file or text;
	/// `RF-PATCH-003` for a name collision or a reached limit; `RF-LIB-006` while the game is
	/// busy; `RF-LIB-003` for a corrupt index; `RF-IO-*` or `RF-IO-005` for storage failures.
	pub fn add(&self, id: &GameId, source: &Path, meta: NewPatch) -> Result<PatchView, CoreError> {
		self.add_with(&RealFileOps, id, source, meta, &|| {})
	}

	/// [`PatchesApi::add`] with the file operations and a hook that runs between the first
	/// existence check and the lock, for tests.
	pub(crate) fn add_with(
		&self,
		ops: &dyn FileOps,
		id: &GameId,
		source: &Path,
		meta: NewPatch,
		between_checks: &dyn Fn(),
	) -> Result<PatchView, CoreError> {
		self.services.library.get(id)?;

		let raw_name = source.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
			rejected(
				None,
				&PatchRejection::new(super::RejectReason::NameCharacter),
			)
		})?;
		let name = normalize_patch_name(raw_name).map_err(|why| rejected(None, &why))?;
		validate_patch_text(&meta.description, MAX_DESCRIPTION_CHARS)
			.map_err(|why| rejected(Some(&name), &why))?;
		validate_patch_text(&meta.author, MAX_AUTHOR_CHARS)
			.map_err(|why| rejected(Some(&name), &why))?;
		let bytes = super::source::read_source(source)?;
		validate_patch_bytes(&bytes).map_err(|why| rejected(Some(&name), &why))?;
		between_checks();

		let _guard = game_lock(&self.locks(), id)?;
		self.services.library.get(id)?;
		let mut index = PatchIndex::load(&self.index_path(id))?;
		self.check_room(id, &index, &name, bytes.len() as u64)?;

		let dir = self.services.layout.patches_dir(id);
		create_private_dir(&dir).map_err(|e| CoreError::from_io(&e, "create patch directory"))?;
		let target = self.patch_path(id, &name)?;
		write_atomic_with(ops, &target, &bytes)?;

		let record = PatchRecord {
			name: name.clone(),
			sha256: sha256_hex(&bytes),
			size_bytes: bytes.len() as u64,
			description: meta.description,
			author: meta.author,
			origin: "user".to_owned(),
			enabled: false,
			added_at: utc_now(),
			game_id: id.as_str().to_owned(),
			disc_version: self.current_disc_version(id)?,
			declared_crc: declared_crc(&name),
			extra: crate::schema::Extra::new(),
		};
		index.patches.push(record.clone());
		index.save_with(ops, &self.index_path(id))?;
		Ok(view_of(&record, PatchStatus::Ok))
	}

	/// The checks of `add` against the index and the directory, under the lock.
	pub(crate) fn check_room(
		&self,
		id: &GameId,
		index: &PatchIndex,
		name: &str,
		new_bytes: u64,
	) -> Result<(), CoreError> {
		if index.patches.len() >= MAX_PATCHES_PER_GAME {
			return Err(conflict("the per-game patch limit is reached"));
		}
		let stored: u64 = index.patches.iter().map(|r| r.size_bytes).sum();
		if stored.saturating_add(new_bytes) > MAX_STORED_BYTES || new_bytes > MAX_PATCH_BYTES {
			return Err(conflict("the per-game stored size limit is reached"));
		}
		let key = collision_key(name);
		if index.patches.iter().any(|r| collision_key(&r.name) == key) {
			return Err(conflict("a patch with that name exists"));
		}
		if directory_has_name(&self.services.layout.patches_dir(id), &key)? {
			return Err(conflict(
				"a file with that name exists in the patch directory",
			));
		}
		Ok(())
	}
}

/// True when an entry of `dir` is `key` in any case, or a leftover of it such as `key.bak`.
pub(crate) fn directory_has_name(dir: &Path, key: &str) -> Result<bool, CoreError> {
	let entries = match fs::read_dir(dir) {
		Ok(entries) => entries,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
		Err(e) => return Err(CoreError::from_io(&e, "read patch directory")),
	};
	let dotted = format!("{key}.");
	for entry in entries {
		let entry = entry.map_err(|e| CoreError::from_io(&e, "read patch directory"))?;
		let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
		if lower == key || lower.starts_with(&dotted) {
			return Ok(true);
		}
	}
	Ok(false)
}

pub(crate) fn view_of(record: &PatchRecord, status: PatchStatus) -> PatchView {
	PatchView {
		name: record.name.clone(),
		status,
		enabled: record.enabled,
		size_bytes: record.size_bytes,
		sha256: record.sha256.clone(),
		description: record.description.clone(),
		author: record.author.clone(),
		origin: record.origin.clone(),
		declared_crc: record.declared_crc.clone(),
		disc_version: record.disc_version.clone(),
		added_at: record.added_at.clone(),
	}
}

#[cfg(test)]
mod tests {
	use std::cell::Cell;
	use std::io;

	use super::*;
	use crate::{HasErrorCode, RemoveScope};

	use crate::patches::testkit::{Env, env, source};

	fn add(env: &Env, name: &str, bytes: &[u8]) -> Result<PatchView, CoreError> {
		let path = source(env, name, bytes);
		env.core.patches().add(&env.id, &path, NewPatch::default())
	}

	fn code<T>(r: Result<T, CoreError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	#[test]
	fn an_added_patch_is_stored_disabled_with_its_hash_and_origin() {
		let env = env();
		let bytes = b"synthetic-line-1\nsynthetic-line-2\n";
		let path = source(&env, "synthetic-a_ABCDEF12.PNACH", bytes);
		let view = env
			.core
			.patches()
			.add(
				&env.id,
				&path,
				NewPatch {
					description: "synthetic description".to_owned(),
					author: "someone".to_owned(),
				},
			)
			.expect("add");
		assert_eq!(view.name, "synthetic-a_ABCDEF12.pnach");
		assert!(!view.enabled);
		assert_eq!(view.origin, "user");
		assert_eq!(view.sha256, sha256_hex(bytes));
		assert_eq!(view.size_bytes, bytes.len() as u64);
		assert_eq!(view.declared_crc.as_deref(), Some("abcdef12"));
		let stored = env.core.layout().patches_dir(&env.id).join(&view.name);
		assert_eq!(fs::read(stored).expect("stored"), bytes);
		let index = PatchIndex::load(&env.core.patches().index_path(&env.id)).expect("index");
		assert_eq!(index.patches.len(), 1);
		assert!(!index.patches[0].enabled);
		let dir = env.core.layout().patches_dir(&env.id);
		let leftovers: Vec<String> = fs::read_dir(dir)
			.expect("dir")
			.map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
			.filter(|n| n.contains(".bak"))
			.collect();
		assert!(leftovers.is_empty(), "no backup on add: {leftovers:?}");
	}

	#[test]
	fn a_bad_line_rejects_the_whole_file_with_its_name_and_line() {
		let env = env();
		let mut bytes = Vec::new();
		for n in 1..=6 {
			bytes.extend_from_slice(format!("synthetic-line-{n}\n").as_bytes());
		}
		bytes.extend_from_slice(b"bad\0line\n");
		let e = add(&env, "synthetic-bad.pnach", &bytes).expect_err("rejected");
		assert_eq!(e.code(), Some("RF-PATCH-001"));
		let detail = e.detail().expect("detail");
		assert!(detail.contains("synthetic-bad.pnach"), "{detail}");
		assert!(detail.contains("line 7"), "{detail}");
		assert!(
			!env.core
				.layout()
				.patches_dir(&env.id)
				.join("synthetic-bad.pnach")
				.exists()
		);
	}

	#[test]
	fn names_text_fields_and_limits_are_checked_before_anything_is_written() {
		let env = env();
		assert_eq!(code(add(&env, "a.txt", b"x\n")), Some("RF-PATCH-001"));
		assert_eq!(code(add(&env, "CON.pnach", b"x\n")), Some("RF-PATCH-001"));
		let path = source(&env, "synthetic-t.pnach", b"x\n");
		let bidi = NewPatch {
			description: "a\u{202e}b".to_owned(),
			author: String::new(),
		};
		assert_eq!(
			code(env.core.patches().add(&env.id, &path, bidi)),
			Some("RF-PATCH-001")
		);
		let long = NewPatch {
			description: String::new(),
			author: "x".repeat(101),
		};
		assert_eq!(
			code(env.core.patches().add(&env.id, &path, long)),
			Some("RF-PATCH-001")
		);
		assert!(
			!env.core
				.layout()
				.patches_dir(&env.id)
				.join("index.json")
				.exists()
		);
	}

	#[test]
	fn a_duplicate_a_case_collision_and_an_unregistered_file_are_refused_untouched() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n").expect("first");
		assert_eq!(
			code(add(&env, "synthetic-a.pnach", b"two\n")),
			Some("RF-PATCH-003")
		);
		assert_eq!(
			code(add(&env, "Synthetic-A.pnach", b"two\n")),
			Some("RF-PATCH-003")
		);

		let dir = env.core.layout().patches_dir(&env.id);
		fs::write(dir.join("Synthetic-U.PNACH"), b"mine\n").expect("unregistered");
		assert_eq!(
			code(add(&env, "synthetic-u.pnach", b"two\n")),
			Some("RF-PATCH-003")
		);
		assert_eq!(
			fs::read(dir.join("Synthetic-U.PNACH")).expect("read"),
			b"mine\n"
		);
		fs::write(dir.join("synthetic-v.pnach.bak"), b"old\n").expect("bak");
		assert_eq!(
			code(add(&env, "synthetic-v.pnach", b"two\n")),
			Some("RF-PATCH-003")
		);
		assert_eq!(
			fs::read(dir.join("synthetic-a.pnach")).expect("read"),
			b"one\n",
			"the registered file is unchanged"
		);
	}

	#[test]
	fn the_source_file_placed_in_the_directory_is_a_collision_not_an_adoption() {
		let env = env();
		let dir = env.core.layout().patches_dir(&env.id);
		fs::create_dir_all(&dir).expect("dir");
		let inside = dir.join("synthetic-s.pnach");
		fs::write(&inside, b"mine\n").expect("write");
		let e = env
			.core
			.patches()
			.add(&env.id, &inside, NewPatch::default())
			.expect_err("collision");
		assert_eq!(e.code(), Some("RF-PATCH-003"));
		assert_eq!(fs::read(&inside).expect("read"), b"mine\n");
		assert!(!dir.join("index.json").exists());
	}

	#[test]
	fn per_game_limits_refuse_the_next_patch() {
		let env = env();
		let patches = env.core.patches();
		let index_path = patches.index_path(&env.id);
		let mut index = PatchIndex::load(&index_path).expect("empty");
		let size = MAX_PATCH_BYTES;
		for n in 0..16 {
			index.patches.push(PatchRecord {
				name: format!("synthetic-big-{n:02}.pnach"),
				sha256: "a".repeat(64),
				size_bytes: size,
				description: String::new(),
				author: String::new(),
				origin: "user".to_owned(),
				enabled: false,
				added_at: "t".to_owned(),
				game_id: env.id.as_str().to_owned(),
				disc_version: None,
				declared_crc: None,
				extra: crate::schema::Extra::new(),
			});
		}
		fs::create_dir_all(index_path.parent().expect("parent")).expect("dir");
		index.save(&index_path).expect("save");
		assert_eq!(
			code(add(&env, "synthetic-over.pnach", b"x\n")),
			Some("RF-PATCH-003"),
			"16 MiB stored"
		);
		let mut count = PatchIndex::empty();
		for n in 0..256 {
			let mut r = index.patches[0].clone();
			r.name = format!("synthetic-n-{n:03}.pnach");
			r.size_bytes = 1;
			count.patches.push(r);
		}
		count.save(&index_path).expect("save");
		assert_eq!(
			code(add(&env, "synthetic-over.pnach", b"x\n")),
			Some("RF-PATCH-003"),
			"256 records"
		);
	}

	/// Fails the rename of the index file, as a crash between the two writes would.
	struct FailIndexRename {
		tripped: Cell<bool>,
	}

	impl FileOps for FailIndexRename {
		fn create_and_write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
			RealFileOps.create_and_write(path, bytes)
		}
		fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
			if to.file_name().is_some_and(|n| n == "index.json") && !self.tripped.get() {
				self.tripped.set(true);
				return Err(io::Error::other("injected fault"));
			}
			RealFileOps.rename(from, to)
		}
		fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
			RealFileOps.read(path)
		}
		fn remove_file(&self, path: &Path) -> io::Result<()> {
			RealFileOps.remove_file(path)
		}
		fn sync_dir(&self, dir: &Path) -> io::Result<()> {
			RealFileOps.sync_dir(dir)
		}
	}

	#[test]
	fn a_failure_after_the_file_write_leaves_an_unregistered_file_and_an_unchanged_index() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n").expect("first");
		let index_path = env.core.patches().index_path(&env.id);
		let before = fs::read(&index_path).expect("index");
		let path = source(&env, "synthetic-b.pnach", b"two\n");
		let ops = FailIndexRename {
			tripped: Cell::new(false),
		};
		let e = env
			.core
			.patches()
			.add_with(&ops, &env.id, &path, NewPatch::default(), &|| {})
			.expect_err("injected");
		assert_eq!(e.code(), Some("RF-IO-005"));
		assert_eq!(fs::read(&index_path).expect("index"), before);
		let dir = env.core.layout().patches_dir(&env.id);
		assert_eq!(
			fs::read(dir.join("synthetic-b.pnach")).expect("file"),
			b"two\n"
		);
		// The name stays blocked until the stray file is deleted by hand.
		assert_eq!(
			code(add(&env, "synthetic-b.pnach", b"two\n")),
			Some("RF-PATCH-003")
		);
	}

	#[test]
	fn a_held_game_lock_gives_rf_lib_006_and_stores_nothing() {
		let env = env();
		let _held = env
			.core
			.patches()
			.locks()
			.acquire(&LockName::Game(env.id.clone()))
			.expect("lock");
		// A second handle in another thread, since the order check is per thread.
		let patches_dir = env.core.layout().patches_dir(&env.id);
		let path = source(&env, "synthetic-l.pnach", b"x\n");
		std::thread::scope(|scope| {
			let result = scope
				.spawn(|| env.core.patches().add(&env.id, &path, NewPatch::default()))
				.join()
				.expect("thread");
			assert_eq!(code(result), Some("RF-LIB-006"));
		});
		assert!(!patches_dir.join("synthetic-l.pnach").exists());
	}

	#[test]
	fn a_game_removed_after_the_first_check_is_refused_after_the_lock() {
		let env = env();
		let path = source(&env, "synthetic-r.pnach", b"x\n");
		let removed = Cell::new(false);
		let e = env
			.core
			.patches()
			.add_with(&RealFileOps, &env.id, &path, NewPatch::default(), &|| {
				env.core
					.library()
					.remove(&env.id, RemoveScope::Everything)
					.expect("remove");
				removed.set(true);
			})
			.expect_err("game gone");
		assert!(removed.get());
		assert_eq!(e.code(), Some("RF-LIB-001"));
		assert!(
			!env.core
				.layout()
				.patches_dir(&env.id)
				.join("synthetic-r.pnach")
				.exists()
		);
	}

	#[test]
	fn an_unknown_game_is_refused() {
		let env = env();
		let other = GameId::new("SLES-00001").expect("id");
		let path = source(&env, "synthetic-o.pnach", b"x\n");
		assert_eq!(
			code(env.core.patches().add(&other, &path, NewPatch::default())),
			Some("RF-LIB-001")
		);
	}
}
