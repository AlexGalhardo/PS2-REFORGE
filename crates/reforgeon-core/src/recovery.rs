//! Recovery of `library.json` (SDD-040 section 5.1).
//!
//! The per-game `identity.json` files are authoritative. A corrupt index is replaced, in
//! this order, by its `.bak` previous generation or by an index rebuilt from the identity
//! files. The bad file is always moved aside, never deleted, and nothing under a game folder
//! is touched. An index written by a newer version is refused, not rebuilt.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use reforgeon_disc::GameId;
use serde_json::{Value, json};

use crate::atomic::write_atomic;
use crate::compat::CompatLevel;
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::events::{Event, EventBody};
use crate::ids::JobId;
use crate::layout::DataDirLayout;
use crate::library::{LibraryStore, parse_index};
use crate::locks::LockName;
use crate::process::{
	PID_POLICY, PidRecord, ProcessOps, REGISTRY_WAIT, alive_path, lock_registry, pid_path,
};
use crate::records::{
	IdentityRecord, LibraryEntry, LibraryFile, RECORD_POLICY, RECORD_SCHEMA_VERSION,
};
use crate::report::read_word_count;
use crate::scheduler::log_is_unfinished;
use crate::schema::{
	Extra, MAX_STORED_READ, presence, read_regular_capped, read_version, read_versioned,
	read_versioned_readonly, write_versioned,
};
use crate::state::{GameEvent, GameState, JobKind};
use crate::time::utc_now;

/// What [`LibraryStore::recover_index`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryOutcome {
	/// The index was readable, or absent with nothing to rebuild from.
	NotNeeded,
	/// The previous generation replaced the corrupt index.
	RestoredFromBackup,
	/// The index was rebuilt from identity files. Entries get an empty `image_path`
	/// (the path is not part of `identity.json`) until the user adds the image again;
	/// `skipped` counts game folders whose identity file could not be used.
	Rebuilt { entries: usize, skipped: usize },
}

impl LibraryStore {
	/// Repairs a corrupt index and reports what it did.
	///
	/// # Errors
	/// `RF-LIB-003` when the index is newer than supported (left untouched); `RF-IO-*` when
	/// the repair cannot be written.
	pub fn recover_index(&self) -> Result<RecoveryOutcome, CoreError> {
		self.recover_index_with(&|| {})
	}

	/// [`LibraryStore::recover_index`] with a hook that runs once the library lock is held, as if
	/// another process had used the lock first, for tests.
	fn recover_index_with(&self, locked: &dyn Fn()) -> Result<RecoveryOutcome, CoreError> {
		if !self.index_is_corrupt()? {
			return Ok(RecoveryOutcome::NotNeeded);
		}

		let _library = self.locks.acquire(&LockName::Library)?;
		locked();
		// Another process may have repaired the index, or a newer version may have written it,
		// while this one waited for the lock: the same rules decide again (BUG-016).
		if !self.index_is_corrupt()? {
			return Ok(RecoveryOutcome::NotNeeded);
		}

		// What replaces the index is complete before the index is moved. A start that found no
		// index would begin an empty library, so a failure up to there changes nothing.
		let path = self.layout.library_path();
		let backup = path.with_file_name("library.json.bak");
		if let Some(bytes) = usable_backup(&backup)? {
			replace_corrupt(&path, || write_atomic(&path, &bytes))?;
			return Ok(RecoveryOutcome::RestoredFromBackup);
		}
		let (index, skipped) = self.rebuild_from_identities()?;
		let entries = index.games.len();
		// The next saves would overwrite a backup that this version cannot use.
		move_aside(&backup)?;
		replace_corrupt(&path, || write_versioned(&path, &index, &RECORD_POLICY))?;
		Ok(RecoveryOutcome::Rebuilt { entries, skipped })
	}

	/// Whether the index has to be repaired.
	///
	/// # Errors
	/// `RF-LIB-003` when the index is newer than supported, and an `RF-IO-*` code when it cannot
	/// be read: neither shows that it is corrupt.
	fn index_is_corrupt(&self) -> Result<bool, CoreError> {
		let err = match self.load_index() {
			Ok(_) => return Ok(false),
			Err(e) if !is_corruption(&e) => return Err(e),
			Err(e) => e,
		};
		match read_version(&self.layout.library_path()) {
			Ok(found) if found > RECORD_SCHEMA_VERSION => Err(err),
			Err(e) if !is_corruption(&e) => Err(e),
			_ => Ok(true),
		}
	}

	fn rebuild_from_identities(&self) -> Result<(LibraryFile, usize), CoreError> {
		let mut index = LibraryFile::empty(utc_now());
		let mut skipped = 0;
		let dirs = match fs::read_dir(self.layout.games_dir()) {
			Ok(d) => d,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((index, 0)),
			Err(e) => return Err(CoreError::from_io(&e, "scan games directory")),
		};
		let failed = |e: std::io::Error| CoreError::from_io(&e, "scan games directory");
		for dir in dirs {
			let dir = dir.map_err(failed)?;
			if !dir.file_type().map_err(failed)?.is_dir() {
				continue;
			}
			let name = dir.file_name().to_string_lossy().into_owned();
			let Ok(id) = name.parse::<GameId>() else {
				skipped += 1;
				continue;
			};
			let identity_path = self.layout.identity_path(&id);
			// A folder without identity.json is user data of a removed game, not a game.
			// A link, even a broken one, is an identity file in the way, not an absent one.
			if !presence(fs::symlink_metadata(&identity_path).map(|_| ()))? {
				continue;
			}
			let identity: Result<IdentityRecord, CoreError> =
				read_versioned_readonly(&identity_path, &RECORD_POLICY, MAX_STORED_READ);
			match identity {
				Ok(record) if record.game_id == id.as_str() => {
					let mut entry = entry_from(&record)?;
					if analysis_proves_c2(&self.layout, &id, &record) {
						entry.compat_level = CompatLevel::new(2).map_err(|_| {
							CoreError::library(
								ErrorCode::LIB_STORED_FILE,
								"internal compatibility level",
							)
						})?;
					}
					index.games.push(entry);
				}
				// Not shown to be unusable: an index without this game would hide it for good.
				Err(e) if !is_corruption(&e) => return Err(e),
				_ => skipped += 1,
			}
		}
		index.games.sort_by(|a, b| a.game_id.cmp(&b.game_id));
		Ok((index, skipped))
	}
}

/// C2 evidence (SDD-000 section 6): an `analysis.json` for the same image hash whose
/// `evidence.satisfied` is true and whose word count is usable. An unreadable, newer or mismatching file proves nothing and
/// leaves the entry at C1. Higher levels need build and run records with an engine
/// reference and are not derived here.
fn analysis_proves_c2(layout: &DataDirLayout, id: &GameId, identity: &IdentityRecord) -> bool {
	let Ok(doc) = read_versioned_readonly::<Value>(
		&layout.analysis_path(id),
		&RECORD_POLICY,
		MAX_STORED_READ,
	) else {
		return false;
	};
	doc.get("game_id").and_then(Value::as_str) == Some(id.as_str())
		&& doc.get("image_sha256").and_then(Value::as_str) == Some(identity.image.sha256.as_str())
		&& doc.pointer("/evidence/satisfied").and_then(Value::as_bool) == Some(true)
		// The same rule as the report (BUG-021): a count that is missing, invalid or zero
		// next to a satisfied verdict is not evidence.
		&& read_word_count(&doc, true).is_ok()
}

fn entry_from(record: &IdentityRecord) -> Result<LibraryEntry, CoreError> {
	Ok(LibraryEntry {
		game_id: record.game_id.clone(),
		title: None,
		image_path: String::new(),
		image_sha256: record.image.sha256.clone(),
		image_format: record.image.format.clone(),
		added_at: record.identified_at.clone(),
		state: GameState::Imported,
		base_state: None,
		last_error: None,
		latest_build_id: None,
		compat_level: CompatLevel::new(1).map_err(|_| {
			CoreError::library(ErrorCode::LIB_STORED_FILE, "internal compatibility level")
		})?,
		last_played_at: None,
		extra: Extra::new(),
	})
}

/// The corrupt-file case of `RF-LIB-003`, as opposed to I/O errors.
fn is_corruption(err: &CoreError) -> bool {
	err.body()
		.is_some_and(|b| b.code == ErrorCode::LIB_STORED_FILE)
}

/// The previous generation of the index; `None` when there is none or it cannot be used.
///
/// # Errors
/// An `RF-IO-*` code when it is there and cannot be read now.
fn usable_backup(backup: &Path) -> Result<Option<Vec<u8>>, CoreError> {
	if !presence(fs::symlink_metadata(backup).map(|_| ()))? {
		return Ok(None);
	}
	match read_regular_capped(backup, MAX_STORED_READ) {
		Ok(bytes) => Ok(parse_index(&bytes).is_ok().then_some(bytes)),
		Err(e) if is_corruption(&e) => Ok(None),
		Err(e) => Err(e),
	}
}

/// Moves the corrupt file at `path` aside and calls `write` to put the new one there. When that
/// fails the old one goes back, so that the next start finds something to repair.
fn replace_corrupt(
	path: &Path,
	write: impl FnOnce() -> Result<(), CoreError>,
) -> Result<(), CoreError> {
	let aside = move_aside(path)?;
	write().inspect_err(|_| {
		if let Some(aside) = &aside
			&& presence(fs::symlink_metadata(path).map(|_| ())).is_ok_and(|there| !there)
		{
			// Best effort: the failure of the write is what the caller reports.
			let _ = fs::rename(aside, path);
		}
	})
}

/// Renames `path` to `<name>.corrupt-<UTC>`, adding a counter when that name is taken, and
/// returns the new name; `None` when there is nothing. A link is moved itself.
fn move_aside(path: &Path) -> Result<Option<PathBuf>, CoreError> {
	let there = |path: &Path| presence(fs::symlink_metadata(path).map(|_| ()));
	if !there(path)? {
		return Ok(None);
	}
	let stamp: String = utc_now()
		.chars()
		.filter(|c| !matches!(c, '-' | ':'))
		.collect();
	let name = path
		.file_name()
		.map_or_default(|n| n.to_string_lossy().into_owned());
	let mut target = path.with_file_name(format!("{name}.corrupt-{stamp}"));
	let mut n = 1;
	while there(&target)? {
		target = path.with_file_name(format!("{name}.corrupt-{stamp}-{n}"));
		n += 1;
	}
	fs::rename(path, &target).map_err(|e| CoreError::from_io(&e, "move aside corrupt file"))?;
	Ok(Some(target))
}

/// Most bytes read for the first line of a job log.
const FIRST_LINE_LIMIT: u64 = 64 * 1024;

/// What start-up did about one job whose process is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterruptedJob {
	pub job_id: JobId,
	/// True when a surviving child process was asked to end.
	pub child_terminated: bool,
}

fn job_ids_in_locks(layout: &DataDirLayout) -> Vec<JobId> {
	let Ok(dir) = fs::read_dir(layout.locks_dir()) else {
		return Vec::new();
	};
	let mut ids: Vec<JobId> = dir
		.flatten()
		.filter_map(|entry| {
			let name = entry.file_name().to_string_lossy().into_owned();
			let stem = [".pid.json", ".alive", ".cancel"]
				.iter()
				.find_map(|suffix| name.strip_suffix(suffix))?;
			JobId::parse(stem).ok()
		})
		.collect();
	ids.sort();
	ids.dedup();
	ids
}

/// Whether the process that owned a job is still running.
enum Owner {
	Running,
	/// Gone; holds the job's `alive` file, locked by this process, when it exists.
	Gone(Option<File>),
	/// A pid record without its `alive` file: an announcement is never left like that, so
	/// nothing is known about the owner and nothing is done to the job.
	Unknown,
}

/// A held `alive` lock means the owner runs; a free lock means it is gone. A missing file
/// means the same only when no pid record remains. Called with the presence lock held,
/// which is what makes "free" and "missing" proof: announcing takes both under that lock.
fn find_owner(layout: &DataDirLayout, id: &JobId) -> Owner {
	match OpenOptions::new().read(true).open(alive_path(layout, id)) {
		Ok(file) => match file.try_lock() {
			Ok(()) => Owner::Gone(Some(file)),
			Err(_) => Owner::Running,
		},
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
			let record_remains = fs::symlink_metadata(pid_path(layout, id))
				.map_or_else(|e| e.kind() != std::io::ErrorKind::NotFound, |_| true);
			if record_remains {
				Owner::Unknown
			} else {
				Owner::Gone(None)
			}
		}
		Err(_) => Owner::Running,
	}
}

/// The first line of a job's log (`job.started`), read with a bound.
fn first_log_line(layout: &DataDirLayout, id: &JobId) -> Option<Value> {
	let file = File::open(layout.logs_dir().join(format!("{}.jsonl", id.as_str()))).ok()?;
	let mut line = String::new();
	BufReader::new(file.take(FIRST_LINE_LIMIT))
		.read_line(&mut line)
		.ok()?;
	serde_json::from_str(&line).ok()
}

/// A game left in `analysis-pending` by an analysis that died returns to `imported`, with
/// `RF-LIB-006` (detail `interrupted`) kept as its last error (SDD-000 section 3.2).
/// `building` and `running` are derived, never stored, so only an analysis can be stuck.
/// False when the game could not be repaired now and the job should be tried again.
fn reset_interrupted_analysis(library: &LibraryStore, game: &str) -> bool {
	let Ok(id) = GameId::new(game) else {
		return true;
	};
	let stored = match library.get(&id) {
		Ok(entry) => entry.state,
		Err(e) => {
			// A game that is gone, or an index that cannot be read at all, cannot be repaired
			// and must not keep the job's files for ever.
			return matches!(
				e.code(),
				Some(c) if c == ErrorCode::LIB_NOT_FOUND.as_str()
					|| c == ErrorCode::LIB_STORED_FILE.as_str()
			);
		}
	};
	if stored != GameState::AnalysisPending {
		return true;
	}
	if library.set_state(&id, GameEvent::AnalyzeFailed).is_err() {
		return false;
	}
	let code = ErrorCode::LIB_CONFLICT.as_str().to_owned();
	library
		.update_entry(&id, |e| e.last_error = Some(code))
		.is_ok()
}

fn append_interrupted(layout: &DataDirLayout, id: &JobId, game: Option<String>) -> bool {
	let err =
		CoreError::library(ErrorCode::LIB_CONFLICT, "job interrupted").with_detail("interrupted");
	let body = EventBody::JobFailed {
		code: ErrorCode::LIB_CONFLICT.as_str().to_owned(),
		message: "job interrupted".to_owned(),
		exit_code: err.exit_code(),
		duration_ms: 0,
		detail: Some(json!({ "detail": "interrupted" })),
	};
	let mut line = Event::new(Some(id.as_str().to_owned()), game, body).to_json_line();
	line.push('\n');
	OpenOptions::new()
		.append(true)
		.open(layout.logs_dir().join(format!("{}.jsonl", id.as_str())))
		.and_then(|mut file| file.write_all(line.as_bytes()))
		.is_ok()
}

/// Repairs what jobs of dead processes left in `cache/locks/`: ends a surviving child whose
/// start token still matches the record, marks an unfinished job failed with `RF-LIB-006`
/// (detail `interrupted`), and removes its pid record, lock file and cancel marker.
///
/// A job whose `alive` lock is still held belongs to a running process and is not touched.
/// Idempotent: a second call finds nothing. Problems with one job never stop the others.
pub(crate) fn recover_jobs(
	layout: &DataDirLayout,
	processes: &dyn ProcessOps,
	library: &LibraryStore,
) -> Vec<InterruptedJob> {
	let mut recovered = Vec::new();
	for id in job_ids_in_locks(layout) {
		// Held while this job is judged and repaired, so that a job being announced by
		// another process is either complete or not yet there. When it cannot be taken
		// nothing can be proved, and the rest is left for the next start.
		let Ok(_registry) = lock_registry(layout, REGISTRY_WAIT) else {
			break;
		};
		let Owner::Gone(owner_lock) = find_owner(layout, &id) else {
			continue;
		};
		let record: Option<PidRecord> =
			match presence(fs::symlink_metadata(pid_path(layout, &id)).map(|_| ())) {
				Ok(false) => None,
				Ok(true) => match read_versioned(&pid_path(layout, &id), &PID_POLICY) {
					Ok(record) => Some(record),
					Err(e) if is_corruption(&e) => None,
					// It may name a child that still runs: the next start looks again.
					Err(_) => continue,
				},
				Err(_) => continue,
			};

		let mut child_terminated = false;
		if let Some(child) = record.as_ref().and_then(|r| r.child.as_ref())
			&& processes.start_token(child.pid).as_deref() == Some(child.start_token.as_str())
		{
			child_terminated = processes.terminate(child.pid);
		}

		let unfinished = log_is_unfinished(layout, &id);
		if unfinished {
			let first = first_log_line(layout, &id);
			let field = |name: &str| {
				first
					.as_ref()
					.and_then(|l| l.get(name))
					.and_then(Value::as_str)
					.map(str::to_owned)
			};
			let game = record
				.as_ref()
				.and_then(|r| r.game_id.clone())
				.or_else(|| field("game_id"));
			let kind = record
				.as_ref()
				.map(|r| r.kind.clone())
				.or_else(|| field("kind"));
			// The game goes back first: if that fails, the files stay and the next start
			// repairs both.
			if kind.as_deref() == Some(JobKind::Analyze.as_str())
				&& let Some(game) = &game
				&& !reset_interrupted_analysis(library, game)
			{
				continue;
			}
			if !append_interrupted(layout, &id, game) {
				// Keep the files so that the next start tries again.
				continue;
			}
			recovered.push(InterruptedJob {
				job_id: id.clone(),
				child_terminated,
			});
		}

		let _ = fs::remove_file(pid_path(layout, &id));
		let _ = fs::remove_file(layout.locks_dir().join(format!("{}.cancel", id.as_str())));
		if let Some(file) = owner_lock {
			let _ = file.unlock();
			drop(file);
		}
		let _ = fs::remove_file(alive_path(layout, &id));
	}
	recovered
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::HasErrorCode;
	use crate::layout::DataDirLayout;
	use crate::process::lock_registry;
	use crate::records::{BootExecutable, ImageInfo};
	use crate::schema::unreadable::Unreadable;
	use std::time::Duration;

	const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
	const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

	fn identity(game: &str, sha: &str) -> IdentityRecord {
		IdentityRecord {
			schema_version: 1,
			game_id: game.to_owned(),
			region: "PAL".to_owned(),
			disc_version: None,
			media: "dvd".to_owned(),
			boot_executable: BootExecutable {
				name: "X".to_owned(),
				size_bytes: 1,
			},
			video_mode: None,
			image: ImageInfo {
				format: "iso".to_owned(),
				size_bytes: 1,
				sha256: sha.to_owned(),
			},
			identified_at: "2026-11-28T12:00:00Z".to_owned(),
			tool_version: "0.1.0".to_owned(),
			serial_raw: None,
			volume_id: None,
			extra: Extra::new(),
		}
	}

	fn setup() -> (tempfile::TempDir, DataDirLayout, LibraryStore) {
		let dir = tempfile::tempdir().expect("tempdir");
		let layout = DataDirLayout::new(dir.path());
		layout.ensure_dirs().expect("layout");
		let store = LibraryStore::open(&layout)
			.expect("open")
			.with_lock_timeout(Duration::from_millis(200));
		(dir, layout, store)
	}

	fn names(dir: &Path) -> Vec<String> {
		let mut v: Vec<String> = fs::read_dir(dir)
			.expect("dir")
			.map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
			.collect();
		v.sort();
		v
	}

	fn two_games(store: &LibraryStore) {
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		store
			.add(&identity("SCUS-97481", SHA_B), "/x/b.iso")
			.expect("add");
	}

	#[test]
	fn a_healthy_or_missing_index_needs_no_recovery() {
		let (_dir, _layout, store) = setup();
		assert_eq!(
			store.recover_index().expect("missing"),
			RecoveryOutcome::NotNeeded
		);
		two_games(&store);
		assert_eq!(
			store.recover_index().expect("healthy"),
			RecoveryOutcome::NotNeeded
		);
	}

	#[test]
	fn a_corrupt_index_is_restored_from_the_backup() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		fs::write(layout.library_path(), b"{ not json").expect("corrupt");
		assert_eq!(
			store.recover_index().expect("recover"),
			RecoveryOutcome::RestoredFromBackup
		);
		assert_eq!(store.list().expect("list").len(), 1);
		assert_eq!(store.list().expect("list")[0].game_id, "SLUS-21672");
		let aside: Vec<String> = names(layout.root())
			.into_iter()
			.filter(|n| n.starts_with("library.json.corrupt-"))
			.collect();
		assert_eq!(aside.len(), 1);
		assert_eq!(
			fs::read(layout.root().join(&aside[0])).expect("read"),
			b"{ not json"
		);
	}

	#[test]
	fn corrupt_index_and_backup_rebuild_from_identities() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let before = store.list().expect("list");
		fs::write(layout.library_path(), b"garbage").expect("corrupt");
		fs::write(layout.root().join("library.json.bak"), b"also garbage").expect("corrupt bak");
		let saves = layout
			.saves_dir(&GameId::new("SLUS-21672").expect("id"))
			.join("mc0.ps2");
		fs::write(&saves, b"save").expect("save");

		assert_eq!(
			store.recover_index().expect("recover"),
			RecoveryOutcome::Rebuilt {
				entries: 2,
				skipped: 0
			}
		);
		let after = store.list().expect("list");
		assert_eq!(after.len(), 2);
		for (a, b) in after.iter().zip(&before) {
			assert_eq!(a.game_id, b.game_id);
			assert_eq!(a.image_sha256, b.image_sha256);
			assert_eq!(a.image_format, b.image_format);
			assert_eq!(a.state, GameState::Imported);
			assert_eq!(
				a.image_path, "",
				"the path cannot be recovered and is marked missing"
			);
		}
		assert_eq!(fs::read(&saves).expect("save"), b"save");
		assert!(
			names(layout.root())
				.iter()
				.any(|n| n.starts_with("library.json.corrupt-"))
		);
	}

	fn plant_analysis(layout: &DataDirLayout, game: &str, sha: &str, satisfied: bool) {
		plant_analysis_doc(
			layout,
			game,
			&json!({
				"schema_version": RECORD_POLICY.current,
				"game_id": game,
				"image_sha256": sha,
				"instruction_stats": { "words_swept": 8 },
				"evidence": { "satisfied": satisfied },
			}),
		);
	}

	fn plant_analysis_doc(layout: &DataDirLayout, game: &str, doc: &Value) {
		let id = GameId::new(game).expect("id");
		fs::write(
			layout.analysis_path(&id),
			serde_json::to_vec(doc).expect("json"),
		)
		.expect("analysis");
	}

	/// What `analysis.json` of SLUS-21672 must be to prove C2.
	fn good_doc() -> Value {
		json!({
			"schema_version": RECORD_POLICY.current,
			"game_id": "SLUS-21672",
			"image_sha256": SHA_A,
			"instruction_stats": { "words_swept": 8 },
			"evidence": { "satisfied": true },
		})
	}

	fn assert_c1_for_both(store: &LibraryStore, layout: &DataDirLayout) {
		assert_eq!(
			rebuilt_levels(store, layout),
			[("SCUS-97481".to_owned(), 1), ("SLUS-21672".to_owned(), 1)]
		);
	}

	fn rebuilt_levels(store: &LibraryStore, layout: &DataDirLayout) -> Vec<(String, u8)> {
		fs::write(layout.library_path(), b"x").expect("corrupt");
		let _ = fs::remove_file(layout.root().join("library.json.bak"));
		store.recover_index().expect("recover");
		store
			.list()
			.expect("list")
			.into_iter()
			.map(|e| (e.game_id, e.compat_level.number()))
			.collect()
	}

	#[test]
	fn a_rebuild_keeps_c2_when_a_matching_satisfied_analysis_exists() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		plant_analysis(&layout, "SLUS-21672", SHA_A, true);
		assert_eq!(
			rebuilt_levels(&store, &layout),
			[("SCUS-97481".to_owned(), 1), ("SLUS-21672".to_owned(), 2)]
		);
	}

	#[test]
	fn a_rebuild_ignores_an_analysis_that_proves_nothing_for_the_recorded_image() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		// Other image, evidence not satisfied, and an unreadable file: none is C2 evidence.
		plant_analysis(&layout, "SLUS-21672", SHA_B, true);
		plant_analysis(&layout, "SCUS-97481", SHA_B, false);
		assert_eq!(
			rebuilt_levels(&store, &layout),
			[("SCUS-97481".to_owned(), 1), ("SLUS-21672".to_owned(), 1)]
		);
		let id = GameId::new("SCUS-97481").expect("id");
		fs::write(layout.analysis_path(&id), b"not json").expect("garbage");
		assert_eq!(
			rebuilt_levels(&store, &layout),
			[("SCUS-97481".to_owned(), 1), ("SLUS-21672".to_owned(), 1)]
		);
	}

	#[test]
	fn a_rebuild_does_not_trust_an_analysis_with_a_wrong_game_or_without_evidence() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let mut other_game = good_doc();
		other_game["game_id"] = json!("SCUS-97481");
		plant_analysis_doc(&layout, "SLUS-21672", &other_game);
		assert_c1_for_both(&store, &layout);

		let mut no_evidence = good_doc();
		no_evidence
			.as_object_mut()
			.expect("object")
			.remove("evidence");
		plant_analysis_doc(&layout, "SLUS-21672", &no_evidence);
		assert_c1_for_both(&store, &layout);
	}

	#[test]
	fn a_rebuild_does_not_trust_an_analysis_without_a_usable_word_count() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let bad_counts = [
			None,
			Some(json!(null)),
			Some(json!(-8)),
			Some(json!("8")),
			Some(json!(8.5)),
			Some(json!(1e30)),
			// Zero words with a satisfied verdict contradicts itself.
			Some(json!(0)),
		];
		for count in bad_counts {
			let mut doc = good_doc();
			match &count {
				Some(value) => doc["instruction_stats"]["words_swept"] = value.clone(),
				None => {
					doc["instruction_stats"]
						.as_object_mut()
						.expect("object")
						.remove("words_swept");
				}
			}
			plant_analysis_doc(&layout, "SLUS-21672", &doc);
			assert_c1_for_both(&store, &layout);
		}
		// The name of the old input does not count either.
		let mut old_name = good_doc();
		old_name["instruction_stats"] = json!({ "total_words": 8 });
		plant_analysis_doc(&layout, "SLUS-21672", &old_name);
		assert_c1_for_both(&store, &layout);
		let mut no_block = good_doc();
		no_block
			.as_object_mut()
			.expect("object")
			.remove("instruction_stats");
		plant_analysis_doc(&layout, "SLUS-21672", &no_block);
		assert_c1_for_both(&store, &layout);
	}

	#[test]
	fn a_rebuild_gives_no_c2_for_hostile_text_in_the_stored_analysis() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let id = GameId::new("SLUS-21672").expect("id");
		let good = good_doc().to_string();
		let open = good.strip_suffix('}').expect("object");
		let count = |n: &str| good.replace(r#""words_swept":8"#, &format!(r#""words_swept":{n}"#));
		let cap = usize::try_from(MAX_STORED_READ).expect("fits");
		let bad = [
			// A key given twice: the last one counts.
			format!(r#"{open},"instruction_stats":{{}}}}"#),
			format!(r#"{open},"instruction_stats":{{"words_swept":0}}}}"#),
			format!(r#"{open},"evidence":{{"satisfied":false}}}}"#),
			format!(r#"{open},"evidence":{{}}}}"#),
			count("8,\"words_swept\":0"),
			count("8.0"),
			count("8e0"),
			count("-0"),
			count("18446744073709551616"),
			count("1e999"),
			format!("{open},\"x\":{}{}}}", "[".repeat(5000), "]".repeat(5000)),
			format!("{good}{}", " ".repeat(cap)),
			format!("{good}{good}"),
		];
		for text in bad {
			fs::write(layout.analysis_path(&id), &text).expect("analysis");
			let shown: String = text.chars().take(200).collect();
			assert_eq!(rebuilt_levels(&store, &layout)[1].1, 1, "{shown}");
		}
		// The same text with nothing wrong gives C2, up to the exact read limit.
		let full = format!("{good}{}", " ".repeat(cap - good.len()));
		fs::write(layout.analysis_path(&id), full).expect("analysis");
		assert_eq!(rebuilt_levels(&store, &layout)[1].1, 2);
	}

	#[test]
	fn a_rebuild_does_not_trust_an_analysis_from_a_newer_version() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let mut newer = good_doc();
		newer["schema_version"] = json!(RECORD_POLICY.current + 1);
		plant_analysis_doc(&layout, "SLUS-21672", &newer);
		assert_c1_for_both(&store, &layout);
	}

	#[test]
	fn a_rebuild_does_not_read_an_oversized_analysis() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let mut big = good_doc();
		let pad = usize::try_from(MAX_STORED_READ).expect("fits") + 1;
		big["pad"] = json!("x".repeat(pad));
		plant_analysis_doc(&layout, "SLUS-21672", &big);
		assert_c1_for_both(&store, &layout);
	}

	#[test]
	fn a_rebuild_does_not_read_a_sparse_file_above_the_cap() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let id = GameId::new("SLUS-21672").expect("id");
		let file = File::create(layout.analysis_path(&id)).expect("create");
		file.set_len(MAX_STORED_READ + 1).expect("sparse");
		assert_c1_for_both(&store, &layout);
		let refused = read_regular_capped(&layout.analysis_path(&id), MAX_STORED_READ);
		assert!(
			refused.is_err(),
			"the helper itself refuses the sparse file"
		);
	}

	#[test]
	fn a_rebuild_skips_an_oversized_identity() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let id = GameId::new("SCUS-97481").expect("id");
		let file = File::create(layout.identity_path(&id)).expect("create");
		file.set_len(MAX_STORED_READ + 1).expect("sparse");
		fs::write(layout.library_path(), b"x").expect("corrupt");
		fs::remove_file(layout.root().join("library.json.bak")).expect("rm bak");
		assert_eq!(
			store.recover_index().expect("recover"),
			RecoveryOutcome::Rebuilt {
				entries: 1,
				skipped: 1
			}
		);
	}

	/// Links a file in place of `link`; `None` when the platform refuses to create links.
	fn try_symlink(target: &Path, link: &Path) -> Option<()> {
		#[cfg(unix)]
		let made = std::os::unix::fs::symlink(target, link);
		#[cfg(windows)]
		let made = std::os::windows::fs::symlink_file(target, link);
		match made {
			Ok(()) => Some(()),
			// 1314 is ERROR_PRIVILEGE_NOT_HELD, which std does not map to PermissionDenied.
			Err(e)
				if e.kind() == std::io::ErrorKind::PermissionDenied
					|| e.raw_os_error() == Some(1314) =>
			{
				eprintln!("skipped: symbolic links need a privilege here ({e})");
				None
			}
			Err(e) => panic!("symlink: {e}"),
		}
	}

	#[test]
	fn a_rebuild_does_not_follow_a_symlinked_analysis() {
		let (dir, layout, store) = setup();
		two_games(&store);
		let real = dir.path().join("elsewhere.json");
		fs::write(&real, serde_json::to_vec(&good_doc()).expect("json")).expect("real");
		let id = GameId::new("SLUS-21672").expect("id");
		if try_symlink(&real, &layout.analysis_path(&id)).is_none() {
			return;
		}
		assert_c1_for_both(&store, &layout);
	}

	#[test]
	fn a_rebuild_skips_a_symlinked_identity() {
		let (dir, layout, store) = setup();
		two_games(&store);
		let id = GameId::new("SCUS-97481").expect("id");
		let real = dir.path().join("identity-elsewhere.json");
		fs::copy(layout.identity_path(&id), &real).expect("copy");
		fs::remove_file(layout.identity_path(&id)).expect("rm");
		if try_symlink(&real, &layout.identity_path(&id)).is_none() {
			return;
		}
		fs::write(layout.library_path(), b"x").expect("corrupt");
		fs::remove_file(layout.root().join("library.json.bak")).expect("rm bak");
		assert_eq!(
			store.recover_index().expect("recover"),
			RecoveryOutcome::Rebuilt {
				entries: 1,
				skipped: 1
			}
		);
	}

	#[test]
	fn a_rebuild_does_not_follow_a_junction_in_place_of_analysis() {
		let (dir, layout, store) = setup();
		two_games(&store);
		let real = dir.path().join("elsewhere");
		fs::create_dir(&real).expect("real");
		fs::write(
			real.join("analysis.json"),
			serde_json::to_vec(&good_doc()).expect("json"),
		)
		.expect("doc");
		let id = GameId::new("SLUS-21672").expect("id");
		let made = crate::test_links::try_dir_link(&real, &layout.analysis_path(&id));
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		assert_c1_for_both(&store, &layout);
	}

	#[test]
	fn a_rebuild_counts_a_broken_identity_link_as_skipped() {
		let (dir, layout, store) = setup();
		two_games(&store);
		let id = GameId::new("SCUS-97481").expect("id");
		fs::remove_file(layout.identity_path(&id)).expect("rm");
		if try_symlink(&dir.path().join("missing.json"), &layout.identity_path(&id)).is_none() {
			return;
		}
		fs::write(layout.library_path(), b"x").expect("corrupt");
		fs::remove_file(layout.root().join("library.json.bak")).expect("rm bak");
		assert_eq!(
			store.recover_index().expect("recover"),
			RecoveryOutcome::Rebuilt {
				entries: 1,
				skipped: 1
			}
		);
	}

	#[cfg(unix)]
	#[test]
	fn a_rebuild_does_not_block_on_a_fifo_in_place_of_analysis() {
		let (dir, layout, store) = setup();
		two_games(&store);
		let id = GameId::new("SLUS-21672").expect("id");
		let made = std::process::Command::new("mkfifo")
			.arg(layout.analysis_path(&id))
			.status()
			.expect("mkfifo runs");
		assert!(made.success(), "mkfifo failed");
		let (tx, rx) = std::sync::mpsc::channel();
		std::thread::spawn(move || {
			let _keep = dir;
			let _ = tx.send(rebuilt_levels(&store, &layout));
		});
		// A regression blocks in open(2) forever; the timeout turns that into a failure.
		let levels = rx
			.recv_timeout(std::time::Duration::from_secs(20))
			.expect("the rebuild must not block on a FIFO");
		assert_eq!(
			levels,
			[("SCUS-97481".to_owned(), 1), ("SLUS-21672".to_owned(), 1)]
		);
	}

	#[test]
	fn an_oversized_backup_is_not_restored() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let backup = layout.root().join("library.json.bak");
		let mut doc: Value =
			serde_json::from_slice(&fs::read(&backup).expect("bak")).expect("json");
		let pad = usize::try_from(MAX_STORED_READ).expect("fits") + 1;
		doc["pad"] = json!("x".repeat(pad));
		fs::write(&backup, serde_json::to_vec(&doc).expect("json")).expect("big bak");
		fs::write(layout.library_path(), b"x").expect("corrupt");
		assert!(matches!(
			store.recover_index().expect("recover"),
			RecoveryOutcome::Rebuilt { entries: 2, .. }
		));
	}

	#[test]
	fn a_rebuilt_entry_is_relocated_when_the_image_is_added_again() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		fs::write(layout.library_path(), b"x").expect("corrupt");
		fs::remove_file(layout.root().join("library.json.bak")).expect("rm bak");
		store.recover_index().expect("recover");
		let outcome = store
			.add(&identity("SLUS-21672", SHA_A), "/new/a.iso")
			.expect("re-add");
		assert!(matches!(outcome, crate::AddOutcome::Relocated(_)));
	}

	#[test]
	fn unusable_identity_files_are_skipped_and_counted() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		fs::write(layout.library_path(), b"x").expect("corrupt");
		fs::remove_file(layout.root().join("library.json.bak")).expect("rm bak");
		fs::write(
			layout.identity_path(&GameId::new("SCUS-97481").expect("id")),
			b"nope",
		)
		.expect("break");
		fs::create_dir(layout.games_dir().join("not-a-game")).expect("stray dir");
		assert_eq!(
			store.recover_index().expect("recover"),
			RecoveryOutcome::Rebuilt {
				entries: 1,
				skipped: 2
			}
		);
	}

	#[test]
	fn a_newer_index_is_refused_not_rebuilt() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let newer = fs::read_to_string(layout.library_path())
			.expect("read")
			.replace("\"schema_version\": 1", "\"schema_version\": 7");
		fs::write(layout.library_path(), &newer).expect("write");
		let err = store.recover_index().expect_err("refused");
		assert_eq!(err.code(), Some("RF-LIB-003"));
		assert_eq!(
			fs::read_to_string(layout.library_path()).expect("read"),
			newer
		);
		assert!(!names(layout.root()).iter().any(|n| n.contains("corrupt")));
	}

	#[test]
	fn open_repairs_a_corrupt_index() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		fs::write(layout.library_path(), b"{").expect("corrupt");
		let reopened = LibraryStore::open(&layout).expect("open repairs");
		assert_eq!(reopened.list().expect("list").len(), 1);
	}

	/// Counts the processes asked to end.
	#[derive(Default)]
	struct CountingOps(std::sync::atomic::AtomicUsize);

	impl ProcessOps for CountingOps {
		fn start_token(&self, _pid: u32) -> Option<String> {
			Some("token".to_owned())
		}

		fn terminate(&self, _pid: u32) -> bool {
			self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
			true
		}
	}

	fn started_line(job: &JobId, kind: JobKind) -> String {
		let mut line = Event::new(
			Some(job.as_str().to_owned()),
			Some("SLUS-21672".to_owned()),
			EventBody::JobStarted {
				kind,
				args: json!({}),
			},
		)
		.to_json_line();
		line.push('\n');
		line
	}

	fn plant_log(layout: &DataDirLayout, job: &JobId, kind: JobKind) -> PathBuf {
		fs::create_dir_all(layout.logs_dir()).expect("logs");
		fs::create_dir_all(layout.locks_dir()).expect("locks");
		let log = layout.logs_dir().join(format!("{}.jsonl", job.as_str()));
		fs::write(&log, started_line(job, kind)).expect("log");
		log
	}

	// A second process holds a lock through its own open file description (flock) or handle
	// (LockFileEx), which is exactly what another handle on the same file in this process is:
	// both contend with a handle of another process in the same way.
	#[test]
	fn a_job_that_is_being_announced_is_never_judged_gone() {
		let (_dir, layout, store) = setup();
		let job = JobId::new();
		let log = plant_log(&layout, &job, JobKind::Run);
		// Another process is inside `announce`: it holds the presence lock and has created
		// the `alive` file but not yet locked it or written the pid record.
		let announcing = lock_registry(&layout, Duration::from_millis(50)).expect("registry");
		File::create(alive_path(&layout, &job)).expect("alive");
		let before = fs::read(&log).expect("log");

		let ops = CountingOps::default();
		let recovered = recover_jobs(&layout, &ops, &store);
		assert_eq!(recovered.len(), 0);
		assert_eq!(fs::read(&log).expect("log"), before, "no interrupted line");
		assert!(alive_path(&layout, &job).exists(), "the lock file stays");
		drop(announcing);
	}

	#[test]
	fn a_pid_record_without_its_alive_file_is_never_acted_on() {
		let (_dir, layout, store) = setup();
		let job = JobId::new();
		let log = plant_log(&layout, &job, JobKind::Run);
		write_versioned(
			&pid_path(&layout, &job),
			&PidRecord {
				schema_version: 1,
				job_id: job.as_str().to_owned(),
				kind: "run".to_owned(),
				game_id: Some("SLUS-21672".to_owned()),
				host_pid: 1,
				started_at: "2026-11-28T12:00:00Z".to_owned(),
				child: Some(crate::process::ChildRecord {
					pid: 4242,
					start_token: "token".to_owned(),
				}),
				extra: Extra::new(),
			},
			&PID_POLICY,
		)
		.expect("record");
		let before = fs::read(&log).expect("log");

		let ops = CountingOps::default();
		let recovered = recover_jobs(&layout, &ops, &store);
		assert_eq!(recovered.len(), 0);
		assert_eq!(ops.0.load(std::sync::atomic::Ordering::SeqCst), 0);
		assert_eq!(fs::read(&log).expect("log"), before);
		assert!(pid_path(&layout, &job).exists());
	}

	#[test]
	fn announcing_and_recovering_concurrently_never_disturb_a_live_job() {
		use crate::process::JobPresence;
		use std::sync::Arc;
		use std::sync::atomic::{AtomicBool, Ordering};

		// Set on every exit of the scope body, panics included: the thread scope joins the
		// recovering thread, which would otherwise spin forever after a failed assertion.
		struct Stop<'a>(&'a AtomicBool);
		impl Drop for Stop<'_> {
			fn drop(&mut self) {
				self.0.store(true, Ordering::SeqCst);
			}
		}

		let (_dir, layout, store) = setup();
		let done = AtomicBool::new(false);
		let ops: Arc<dyn ProcessOps> = Arc::new(CountingOps::default());
		std::thread::scope(|scope| {
			scope.spawn(|| {
				while !done.load(Ordering::SeqCst) {
					let _ = recover_jobs(&layout, ops.as_ref(), &store);
					// Without a pause the recovering thread re-takes the presence lock faster
					// than an announcing thread polls for it.
					std::thread::sleep(Duration::from_millis(1));
				}
			});
			let _stop = Stop(&done);
			for _ in 0..60 {
				let job = JobId::new();
				let presence =
					JobPresence::announce(&layout, &job, JobKind::Run, None, Arc::clone(&ops))
						.expect("announce");
				let log = plant_log(&layout, &job, JobKind::Run);
				std::thread::sleep(Duration::from_millis(3));
				assert_eq!(
					fs::read_to_string(&log).expect("log").lines().count(),
					1,
					"recovery wrote to the log of a live job"
				);
				assert!(alive_path(&layout, &job).exists());
				assert!(pid_path(&layout, &job).exists());
				drop(presence);
			}
			done.store(true, Ordering::SeqCst);
		});
	}

	// ---- BUG-016: nothing is repaired because of a failure that is not corruption --------------

	fn aside(layout: &DataDirLayout) -> Vec<String> {
		names(layout.root())
			.into_iter()
			.filter(|n| n.starts_with("library.json.corrupt-"))
			.collect()
	}

	#[test]
	fn a_newer_index_written_while_the_recovery_waited_for_the_lock_is_left_alone() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let newer = fs::read_to_string(layout.library_path())
			.expect("read")
			.replace("\"schema_version\": 1", "\"schema_version\": 7");
		fs::write(layout.library_path(), b"x").expect("corrupt");
		let result = store.recover_index_with(&|| {
			fs::write(layout.library_path(), &newer).expect("a newer version repairs it");
		});
		assert_eq!(
			fs::read_to_string(layout.library_path()).expect("read"),
			newer
		);
		assert_eq!(aside(&layout), Vec::<String>::new());
		assert_eq!(
			result.expect_err("refused like on the first look").code(),
			Some("RF-LIB-003")
		);
	}

	#[test]
	fn an_index_that_cannot_be_read_under_the_lock_is_never_moved_aside() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let good = fs::read(layout.library_path()).expect("read");
		fs::write(layout.library_path(), b"x").expect("corrupt");
		let held = std::cell::RefCell::new(None);
		let result = store.recover_index_with(&|| {
			fs::write(layout.library_path(), &good).expect("another process repairs it");
			held.replace(Unreadable::new(&layout.library_path()));
		});
		if held.borrow_mut().take().is_none() {
			return;
		}
		assert_eq!(fs::read(layout.library_path()).expect("still there"), good);
		assert_eq!(aside(&layout), Vec::<String>::new());
		let err = result.expect_err("an unreadable index is not corrupt");
		assert!(
			err.code().is_some_and(|c| c.starts_with("RF-IO-")),
			"{err:?}"
		);
	}

	#[test]
	fn a_backup_that_cannot_be_read_stops_the_recovery_before_anything_is_changed() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		fs::write(layout.library_path(), b"x").expect("corrupt");
		let Some(held) = Unreadable::new(&layout.root().join("library.json.bak")) else {
			return;
		};
		let result = store.recover_index();
		drop(held);
		assert_eq!(fs::read(layout.library_path()).expect("there"), b"x");
		assert_eq!(aside(&layout), Vec::<String>::new());
		assert!(result.is_err(), "{result:?}");
		assert_eq!(
			store.recover_index().expect("the next start"),
			RecoveryOutcome::RestoredFromBackup
		);
	}

	#[test]
	fn an_identity_that_cannot_be_read_stops_the_rebuild_before_anything_is_changed() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		fs::write(layout.library_path(), b"x").expect("corrupt");
		fs::remove_file(layout.root().join("library.json.bak")).expect("rm bak");
		let id = GameId::new("SCUS-97481").expect("id");
		let Some(held) = Unreadable::new(&layout.identity_path(&id)) else {
			return;
		};
		let result = store.recover_index();
		drop(held);
		assert_eq!(fs::read(layout.library_path()).expect("there"), b"x");
		assert_eq!(aside(&layout), Vec::<String>::new());
		assert!(result.is_err(), "{result:?}");
		assert_eq!(
			store.recover_index().expect("the next start"),
			RecoveryOutcome::Rebuilt {
				entries: 2,
				skipped: 0
			}
		);
	}

	#[test]
	fn a_broken_link_in_place_of_the_index_is_kept_aside_and_not_replaced() {
		let (dir, layout, store) = setup();
		let target = dir.path().join("elsewhere");
		fs::create_dir(&target).expect("target");
		let made = crate::test_links::try_dir_link(&target, &layout.library_path());
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		fs::remove_dir(&target).expect("break the link");
		let result = store.recover_index();
		let kept = aside(&layout);
		assert_eq!(kept.len(), 1, "{result:?}");
		let meta = fs::symlink_metadata(layout.root().join(&kept[0])).expect("kept");
		assert!(crate::scan::is_link(&meta));
		assert_eq!(store.list().expect("list").len(), 0);
	}

	/// The files of a job are what the next start repairs it with, so they stay while one of
	/// them cannot be read.
	#[test]
	fn a_job_whose_files_cannot_be_read_is_left_for_the_next_start() {
		let (_dir, layout, store) = setup();
		for blocked in ["record", "log"] {
			let job = JobId::new();
			let log = plant_log(&layout, &job, JobKind::Run);
			let record = pid_path(&layout, &job);
			fs::write(&record, b"{}").expect("record");
			File::create(alive_path(&layout, &job)).expect("alive");
			let Some(held) = Unreadable::new(if blocked == "record" { &record } else { &log })
			else {
				return;
			};
			let ops = CountingOps::default();
			assert!(recover_jobs(&layout, &ops, &store).is_empty(), "{blocked}");
			drop(held);
			assert!(record.exists(), "{blocked}");
			assert!(alive_path(&layout, &job).exists(), "{blocked}");
			assert_eq!(recover_jobs(&layout, &ops, &store).len(), 1, "{blocked}");
			assert!(!record.exists(), "{blocked}");
		}
	}

	#[test]
	fn a_corrupt_file_goes_back_when_its_replacement_cannot_be_written() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("library.json");
		fs::write(&path, b"x").expect("corrupt");
		let failure = || CoreError::storage(ErrorCode::IO_NO_SPACE, "disk full");
		let err = replace_corrupt(&path, || Err(failure())).expect_err("reported");
		assert_eq!(err.code(), Some(ErrorCode::IO_NO_SPACE.as_str()));
		assert_eq!(names(dir.path()), ["library.json"]);
		assert_eq!(fs::read(&path).expect("read"), b"x");
		// A write that failed after its rename: the new content stays.
		replace_corrupt(&path, || {
			fs::write(&path, b"new").expect("new");
			Err(failure())
		})
		.expect_err("reported");
		assert_eq!(fs::read(&path).expect("read"), b"new");
		assert_eq!(names(dir.path()).len(), 2);
	}

	#[test]
	fn a_backup_of_a_newer_version_is_kept_when_the_index_is_rebuilt() {
		let (_dir, layout, store) = setup();
		two_games(&store);
		let newer = br#"{"schema_version": 7}"#;
		fs::write(layout.library_path(), b"x").expect("corrupt");
		fs::write(layout.root().join("library.json.bak"), newer).expect("bak");
		store.recover_index().expect("recover");
		for path in ["/new/a.iso", "/new/b.iso"] {
			store
				.add(&identity("SLUS-21672", SHA_A), path)
				.expect("a save replaces the backup");
		}
		assert!(names(layout.root()).iter().any(|n| {
			n.contains("corrupt-") && fs::read(layout.root().join(n)).expect("read") == newer
		}));
	}
}
