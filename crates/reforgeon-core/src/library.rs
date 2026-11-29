//! The library store: the index `library.json` and the per-game folders.
//!
//! The per-game files are authoritative and the index can be rebuilt from them. Every
//! mutation holds the `library` lock, then the `game` lock (lock order of D-11), and ends
//! with one atomic write of the index.

use std::fs;
use std::path::Path;
use std::time::Duration;

use reforgeon_disc::GameId;

use crate::compat::CompatLevel;
use crate::error::{CoreError, ErrorCode};
use crate::layout::{DataDirLayout, create_private_dir};
use crate::locks::{LockManager, LockName};
use crate::records::{
	IdentityRecord, LibraryEntry, LibraryFile, RECORD_POLICY, RECORD_SCHEMA_VERSION,
	is_persisted_state,
};
use crate::schema::{parse_versioned, presence, read_versioned, write_versioned};
use crate::state::{BUILD_FROM, GameEvent, GameState, next_state};
use crate::time::utc_now;

const REGIONS: &[&str] = &["NTSC-U", "PAL", "NTSC-J", "NTSC-K", "unknown"];

/// Result of [`LibraryStore::add`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddOutcome {
	/// A new entry was created.
	Added(LibraryEntry),
	/// The same image was already known and only its path changed.
	Relocated(LibraryEntry),
}

/// What [`LibraryStore::remove`] deletes besides the index entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoveScope {
	/// Entry, identity, analysis, builds and older reports; saves, patches, mods and settings stay.
	Entry,
	/// The whole game folder and its builds.
	Everything,
}

/// Paths removed by [`LibraryStore::remove`], relative to the data directory with `/`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemoveReport {
	pub removed: Vec<String>,
}

/// Reads and writes the library of one data directory.
#[derive(Debug, Clone)]
pub struct LibraryStore {
	pub(crate) layout: DataDirLayout,
	pub(crate) locks: LockManager,
}

impl LibraryStore {
	/// Opens the store and repairs a corrupt index (see [`LibraryStore::recover_index`]).
	///
	/// # Errors
	/// `RF-LIB-003` when the index was written by a newer version; `RF-IO-*` when it cannot
	/// be read or repaired.
	pub fn open(layout: &DataDirLayout) -> Result<Self, CoreError> {
		let store = Self {
			layout: layout.clone(),
			locks: LockManager::new(layout),
		};
		store.recover_index()?;
		Ok(store)
	}

	/// A store without the repair step of [`LibraryStore::open`], for `Core::open` and
	/// `doctor`, which must work when the index cannot be repaired (for example a newer schema).
	pub(crate) fn unchecked(layout: &DataDirLayout) -> Self {
		Self {
			layout: layout.clone(),
			locks: LockManager::new(layout),
		}
	}

	/// The same store with another lock timeout, for callers that must not wait.
	#[must_use]
	pub fn with_lock_timeout(mut self, timeout: Duration) -> Self {
		self.locks = self.locks.with_timeout(timeout);
		self
	}

	/// Admits a game, or records a new location for a known image.
	///
	/// # Errors
	/// `RF-LIB-002` when the same `GameId` and image hash are already stored at that path;
	/// `RF-LIB-006` (detail `same serial, different image`) when the `GameId` is known with
	/// another hash; `RF-CFG-004` for a malformed identity; `RF-IO-*` and `RF-LIB-003` on
	/// storage problems.
	pub fn add(
		&self,
		identity: &IdentityRecord,
		image_path: &str,
	) -> Result<AddOutcome, CoreError> {
		let id = validate_identity(identity, image_path)?;
		let _library = self.locks.acquire(&LockName::Library)?;
		let _game = self.locks.acquire(&LockName::Game(id.clone()))?;

		let mut index = self.load_index()?;
		let now = utc_now();
		if let Some(existing) = index
			.games
			.iter_mut()
			.find(|e| e.game_id == identity.game_id)
		{
			if existing.image_sha256 != identity.image.sha256 {
				return Err(CoreError::library(
					ErrorCode::LIB_CONFLICT,
					"the game is already in the library with another image",
				)
				.with_detail("same serial, different image"));
			}
			if existing.image_path == image_path {
				return Err(CoreError::library(
					ErrorCode::LIB_ALREADY_ADDED,
					"the game is already in the library",
				));
			}
			image_path.clone_into(&mut existing.image_path);
			let entry = existing.clone();
			index.updated_at = now;
			self.save_index(&index)?;
			return Ok(AddOutcome::Relocated(entry));
		}

		self.create_game_dirs(&id)?;
		write_versioned(&self.layout.identity_path(&id), identity, &RECORD_POLICY)?;
		let entry = LibraryEntry {
			game_id: identity.game_id.clone(),
			title: None,
			image_path: image_path.to_owned(),
			image_sha256: identity.image.sha256.clone(),
			image_format: identity.image.format.clone(),
			added_at: now.clone(),
			state: GameState::Imported,
			base_state: None,
			last_error: None,
			latest_build_id: None,
			compat_level: CompatLevel::new(1).map_err(|_| internal("compat level"))?,
			last_played_at: None,
			extra: crate::schema::Extra::new(),
		};
		index.games.push(entry.clone());
		index.updated_at = now;
		self.save_index(&index)?;
		Ok(AddOutcome::Added(entry))
	}

	/// All entries sorted by `game_id`.
	///
	/// # Errors
	/// `RF-LIB-003` for a corrupt or newer index; `RF-IO-*` on read failure.
	pub fn list(&self) -> Result<Vec<LibraryEntry>, CoreError> {
		Ok(self.load_index()?.games)
	}

	/// One entry.
	///
	/// # Errors
	/// `RF-LIB-001` when the game is not in the library.
	pub fn get(&self, id: &GameId) -> Result<LibraryEntry, CoreError> {
		self.load_index()?
			.games
			.into_iter()
			.find(|e| e.game_id == id.as_str())
			.ok_or_else(|| not_found(id))
	}

	/// Applies a game event to the stored state and returns the resulting state.
	///
	/// Transient results (`analyzing`, `building`, `running`) are validated and returned but
	/// never written, so a crash cannot leave a game stuck in them. For events that end a
	/// transient state, the stored state must be a legal predecessor of it.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-LIB-006` for a transition SDD-000 section 3.2
	/// does not list.
	pub fn set_state(&self, id: &GameId, event: GameEvent) -> Result<GameState, CoreError> {
		let _library = self.locks.acquire(&LockName::Library)?;
		let _game = self.locks.acquire(&LockName::Game(id.clone()))?;
		let mut index = self.load_index()?;
		let entry = index
			.games
			.iter_mut()
			.find(|e| e.game_id == id.as_str())
			.ok_or_else(|| not_found(id))?;
		let stored = entry.state;

		let refuse = || {
			CoreError::library(ErrorCode::LIB_CONFLICT, "invalid state transition")
				.with_detail(format!("{stored} -> {event:?}"))
		};
		// The stored state is the state before the transient one that the event ends.
		let (from, event) = match event {
			GameEvent::AnalyzeSucceeded | GameEvent::AnalyzeFailed => {
				if stored != GameState::AnalysisPending {
					return Err(refuse());
				}
				(GameState::Analyzing, event)
			}
			GameEvent::BuildSucceeded => {
				if !BUILD_FROM.contains(&stored) {
					return Err(refuse());
				}
				(GameState::Building, event)
			}
			GameEvent::BuildFailed {
				had_successful_build,
				..
			} => (
				GameState::Building,
				GameEvent::BuildFailed {
					had_successful_build,
					previous: stored,
				},
			),
			GameEvent::BuildCancelled {
				had_successful_build,
				..
			} => (
				GameState::Building,
				GameEvent::BuildCancelled {
					had_successful_build,
					previous: stored,
				},
			),
			GameEvent::RunEnded { .. } => {
				(GameState::Running, GameEvent::RunEnded { previous: stored })
			}
			other => (stored, other),
		};
		let next = next_state(from, event)?;
		if is_persisted_state(next) && next != stored {
			entry.state = next;
			index.updated_at = utc_now();
			self.save_index(&index)?;
		}
		Ok(next)
	}

	/// Changes the record fields that jobs own (build id, last error, compatibility level,
	/// last played) under the library and game locks. The state is not touched; use
	/// [`LibraryStore::set_state`] for that.
	pub(crate) fn update_entry(
		&self,
		id: &GameId,
		change: impl FnOnce(&mut LibraryEntry),
	) -> Result<LibraryEntry, CoreError> {
		let _library = self.locks.acquire(&LockName::Library)?;
		let _game = self.locks.acquire(&LockName::Game(id.clone()))?;
		let mut index = self.load_index()?;
		let entry = index
			.games
			.iter_mut()
			.find(|e| e.game_id == id.as_str())
			.ok_or_else(|| not_found(id))?;
		change(entry);
		let updated = entry.clone();
		index.updated_at = utc_now();
		self.save_index(&index)?;
		Ok(updated)
	}

	/// Removes a game from the library. The disc image is never touched.
	///
	/// # Errors
	/// `RF-LIB-001` when the game is unknown; `RF-LIB-006` (detail `job active`) while a job
	/// holds the game lock; `RF-IO-*` when a deletion fails.
	pub fn remove(&self, id: &GameId, scope: RemoveScope) -> Result<RemoveReport, CoreError> {
		let _library = self.locks.acquire(&LockName::Library)?;
		let _game = self
			.locks
			.clone()
			.with_timeout(Duration::ZERO)
			.acquire(&LockName::Game(id.clone()))
			.map_err(|_| {
				CoreError::library(ErrorCode::LIB_CONFLICT, "a job is active for this game")
					.with_detail("job active")
			})?;

		let mut index = self.load_index()?;
		let before = index.games.len();
		index.games.retain(|e| e.game_id != id.as_str());
		if index.games.len() == before {
			return Err(not_found(id));
		}
		index.updated_at = utc_now();

		// Files go first and the index last: a failure in between leaves an entry that can be
		// removed again, never files that no entry accounts for.
		let mut report = RemoveReport::default();
		match scope {
			RemoveScope::Entry => {
				self.delete_with_siblings(&self.layout.identity_path(id), &mut report)?;
				self.delete_with_siblings(&self.layout.analysis_path(id), &mut report)?;
				self.delete_dir(&self.layout.builds_dir(id), &mut report)?;
				self.delete_old_reports(id, &mut report)?;
			}
			RemoveScope::Everything => {
				self.delete_dir(&self.layout.game_dir(id), &mut report)?;
				self.delete_dir(&self.layout.builds_dir(id), &mut report)?;
			}
		}
		self.save_index(&index)?;
		Ok(report)
	}

	pub(crate) fn load_index(&self) -> Result<LibraryFile, CoreError> {
		let path = self.layout.library_path();
		// Only a file that is not there is an empty library. A failure to look at it is an error:
		// an empty index returned here would be written back over the real one by the next add.
		if !presence(fs::symlink_metadata(&path).map(|_| ()))? {
			return Ok(LibraryFile::empty(utc_now()));
		}
		let mut index: LibraryFile = read_versioned(&path, &RECORD_POLICY)?;
		check_entries(&index)?;
		index.games.sort_by(|a, b| a.game_id.cmp(&b.game_id));
		Ok(index)
	}

	pub(crate) fn save_index(&self, index: &LibraryFile) -> Result<(), CoreError> {
		let mut sorted = index.clone();
		sorted.games.sort_by(|a, b| a.game_id.cmp(&b.game_id));
		write_versioned(&self.layout.library_path(), &sorted, &RECORD_POLICY)
	}

	fn create_game_dirs(&self, id: &GameId) -> Result<(), CoreError> {
		for dir in [
			self.layout.saves_dir(id),
			self.layout.patches_dir(id),
			self.layout.mods_dir(id),
			self.layout.reports_dir(id),
		] {
			let dir = self.layout.confine(&dir)?;
			create_private_dir(&dir)
				.map_err(|e| CoreError::from_io(&e, "create game directory"))?;
		}
		Ok(())
	}

	fn relative(&self, path: &Path) -> String {
		path.strip_prefix(self.layout.root())
			.unwrap_or(path)
			.components()
			.map(|c| c.as_os_str().to_string_lossy().into_owned())
			.collect::<Vec<_>>()
			.join("/")
	}

	fn delete_file(&self, path: &Path, report: &mut RemoveReport) -> Result<(), CoreError> {
		let path = self.layout.confine(path)?;
		match fs::remove_file(&path) {
			Ok(()) => report.removed.push(self.relative(&path)),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
			Err(e) => return Err(CoreError::from_io(&e, "remove file")),
		}
		Ok(())
	}

	/// Deletes `path` and its `.bak`, `.bak.vN` and `.corrupt-*` siblings. Symlinks are never
	/// followed or removed.
	fn delete_with_siblings(
		&self,
		path: &Path,
		report: &mut RemoveReport,
	) -> Result<(), CoreError> {
		self.delete_file(path, report)?;
		let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
			return Ok(());
		};
		let name = name.to_string_lossy().into_owned();
		let Ok(entries) = fs::read_dir(self.layout.confine(parent)?) else {
			return Ok(());
		};
		for entry in entries.flatten() {
			let other = entry.file_name().to_string_lossy().into_owned();
			let sibling = other.strip_prefix(&name).is_some_and(|rest| {
				rest == ".bak" || rest.starts_with(".bak.v") || rest.starts_with(".corrupt-")
			});
			if sibling && entry.file_type().is_ok_and(|t| t.is_file()) {
				self.delete_file(&entry.path(), report)?;
			}
		}
		Ok(())
	}

	fn delete_dir(&self, path: &Path, report: &mut RemoveReport) -> Result<(), CoreError> {
		let path = self.layout.confine(path)?;
		match fs::remove_dir_all(&path) {
			Ok(()) => report.removed.push(self.relative(&path)),
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
			Err(e) => return Err(CoreError::from_io(&e, "remove directory")),
		}
		Ok(())
	}

	/// Keeps the newest report pair (`<BuildId>.json` and `.md`; build ids sort by time).
	fn delete_old_reports(&self, id: &GameId, report: &mut RemoveReport) -> Result<(), CoreError> {
		let dir = self.layout.confine(&self.layout.reports_dir(id))?;
		let Ok(entries) = fs::read_dir(&dir) else {
			return Ok(());
		};
		let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
		for entry in entries.flatten() {
			let is_file = entry.file_type().is_ok_and(|t| t.is_file());
			let path = entry.path();
			let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
			let known_ext = path.extension().is_some_and(|e| e == "json" || e == "md");
			if let (true, true, Some(stem)) = (is_file, known_ext, stem) {
				files.push((stem, path));
			}
		}
		let Some(newest) = files.iter().map(|(s, _)| s.clone()).max() else {
			return Ok(());
		};
		for (stem, path) in files {
			if stem != newest {
				self.delete_file(&path, report)?;
			}
		}
		Ok(())
	}
}

fn check_entries(index: &LibraryFile) -> Result<(), CoreError> {
	for entry in &index.games {
		let known = entry.game_id.parse::<GameId>().is_ok() && is_persisted_state(entry.state);
		if !known {
			return Err(CoreError::library(
				ErrorCode::LIB_STORED_FILE,
				"library index holds an invalid entry",
			));
		}
	}
	Ok(())
}

/// Checks the bytes of an index as `load_index` does, and writes nothing.
pub(crate) fn parse_index(bytes: &[u8]) -> Result<(), CoreError> {
	check_entries(&parse_versioned(bytes, &RECORD_POLICY)?.0)
}

fn not_found(id: &GameId) -> CoreError {
	CoreError::library(
		ErrorCode::LIB_NOT_FOUND,
		format!("game {id} is not in the library"),
	)
}

fn internal(what: &str) -> CoreError {
	CoreError::library(
		ErrorCode::LIB_STORED_FILE,
		format!("internal value rejected: {what}"),
	)
}

fn usage(what: &str) -> CoreError {
	CoreError::config(
		ErrorCode::CFG_USAGE,
		format!("invalid identity record: {what}"),
	)
}

fn is_sha256_hex(text: &str) -> bool {
	text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn validate_identity(identity: &IdentityRecord, image_path: &str) -> Result<GameId, CoreError> {
	let id = GameId::new(&identity.game_id).map_err(|_| usage("game_id"))?;
	if identity.schema_version != RECORD_SCHEMA_VERSION {
		return Err(usage("schema_version"));
	}
	if !is_sha256_hex(&identity.image.sha256) {
		return Err(usage("image.sha256"));
	}
	if identity.image.format != "iso" && identity.image.format != "chd" {
		return Err(usage("image.format"));
	}
	if !REGIONS.contains(&identity.region.as_str()) {
		return Err(usage("region"));
	}
	if identity.media != "cd" && identity.media != "dvd" {
		return Err(usage("media"));
	}
	if image_path.is_empty() {
		return Err(usage("image path"));
	}
	Ok(id)
}

#[cfg(test)]
mod tests {
	use std::time::Instant;

	use super::*;
	use crate::HasErrorCode;
	use crate::records::{BootExecutable, ImageInfo};
	use crate::schema::Extra;

	const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
	const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

	fn identity(game: &str, sha: &str) -> IdentityRecord {
		IdentityRecord {
			schema_version: 1,
			game_id: game.to_owned(),
			region: "NTSC-U".to_owned(),
			disc_version: Some("1.00".to_owned()),
			media: "dvd".to_owned(),
			boot_executable: BootExecutable {
				name: "SLUS_216.72".to_owned(),
				size_bytes: 1024,
			},
			video_mode: None,
			image: ImageInfo {
				format: "iso".to_owned(),
				size_bytes: 4096,
				sha256: sha.to_owned(),
			},
			identified_at: "2026-11-28T12:00:00Z".to_owned(),
			tool_version: "0.1.0".to_owned(),
			serial_raw: None,
			volume_id: None,
			extra: Extra::new(),
		}
	}

	fn id(text: &str) -> GameId {
		GameId::new(text).expect("id")
	}

	fn store() -> (tempfile::TempDir, DataDirLayout, LibraryStore) {
		let dir = tempfile::tempdir().expect("tempdir");
		let layout = DataDirLayout::new(dir.path());
		layout.ensure_dirs().expect("layout");
		let store = LibraryStore::open(&layout)
			.expect("open")
			.with_lock_timeout(Duration::from_millis(100));
		(dir, layout, store)
	}

	fn code<T>(r: Result<T, CoreError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	#[test]
	fn add_then_list_then_get() {
		let (_dir, layout, store) = store();
		assert_eq!(store.list().expect("empty").len(), 0);
		let outcome = store
			.add(&identity("SLUS-21672", SHA_A), "D:\\games\\a.iso")
			.expect("add");
		assert!(matches!(outcome, AddOutcome::Added(_)));
		let entry = store.get(&id("SLUS-21672")).expect("get");
		assert_eq!(entry.state, GameState::Imported);
		assert_eq!(entry.compat_level.to_string(), "C1");

		store
			.add(&identity("SCUS-97481", SHA_B), "D:\\games\\b.iso")
			.expect("add");
		let listed = store.list().expect("list");
		let ids: Vec<&str> = listed.iter().map(|e| e.game_id.as_str()).collect();
		assert_eq!(ids, ["SCUS-97481", "SLUS-21672"]);
		assert_eq!(store.get(&id("SLUS-21672")).expect("get"), entry);

		let g = id("SLUS-21672");
		assert!(layout.identity_path(&g).is_file());
		for dir in [
			layout.saves_dir(&g),
			layout.patches_dir(&g),
			layout.mods_dir(&g),
			layout.reports_dir(&g),
		] {
			assert!(dir.is_dir(), "{}", dir.display());
		}
	}

	#[test]
	fn set_state_persists_only_stored_states() {
		let (_dir, _layout, store) = store();
		let g = id("SLUS-21672");
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		let stored = |store: &LibraryStore| store.get(&id("SLUS-21672")).expect("get").state;

		assert_eq!(
			store.set_state(&g, GameEvent::AnalyzeQueued),
			Ok(GameState::AnalysisPending)
		);
		assert_eq!(stored(&store), GameState::AnalysisPending);
		assert_eq!(
			store.set_state(&g, GameEvent::AnalyzeStarted),
			Ok(GameState::Analyzing)
		);
		assert_eq!(
			stored(&store),
			GameState::AnalysisPending,
			"analyzing is never stored"
		);
		assert_eq!(
			store.set_state(&g, GameEvent::AnalyzeSucceeded),
			Ok(GameState::Imported)
		);
		assert_eq!(stored(&store), GameState::Imported);

		assert_eq!(
			store.set_state(&g, GameEvent::BuildStarted),
			Ok(GameState::Building)
		);
		assert_eq!(
			stored(&store),
			GameState::Imported,
			"building is never stored"
		);
		let failed = GameEvent::BuildFailed {
			had_successful_build: false,
			previous: GameState::Imported,
		};
		assert_eq!(store.set_state(&g, failed), Ok(GameState::BuildFailed));
		assert_eq!(stored(&store), GameState::BuildFailed);
		assert_eq!(
			store.set_state(&g, GameEvent::BuildStarted),
			Ok(GameState::Building)
		);
		assert_eq!(
			store.set_state(&g, GameEvent::BuildSucceeded),
			Ok(GameState::Built)
		);
		assert_eq!(stored(&store), GameState::Built);

		assert_eq!(
			store.set_state(&g, GameEvent::RunStarted),
			Ok(GameState::Running)
		);
		assert_eq!(stored(&store), GameState::Built);
		let ended = GameEvent::RunEnded {
			previous: GameState::Imported,
		};
		assert_eq!(
			store.set_state(&g, ended),
			Ok(GameState::Built),
			"previous comes from the store"
		);
		let level = CompatLevel::new(6).expect("level");
		assert_eq!(
			store.set_state(&g, GameEvent::ReportLevel(level)),
			Ok(GameState::Playable)
		);
		assert_eq!(stored(&store), GameState::Playable);
		let cancelled = GameEvent::BuildCancelled {
			had_successful_build: true,
			previous: GameState::Imported,
		};
		assert_eq!(store.set_state(&g, cancelled), Ok(GameState::Playable));
		assert_eq!(
			store.set_state(&g, GameEvent::EngineDrift),
			Ok(GameState::UpdateAvailable)
		);
		assert_eq!(
			stored(&store),
			GameState::Playable,
			"the overlay is never stored"
		);
	}

	#[test]
	fn set_state_rejects_invalid_transitions_and_unknown_games() {
		let (_dir, _layout, store) = store();
		let g = id("SLUS-21672");
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		for event in [
			GameEvent::RunStarted,
			GameEvent::AnalyzeStarted,
			GameEvent::AnalyzeSucceeded,
			GameEvent::ReportUnsupported,
		] {
			assert_eq!(
				code(store.set_state(&g, event)),
				Some("RF-LIB-006"),
				"{event:?}"
			);
		}
		assert_eq!(store.get(&g).expect("get").state, GameState::Imported);
		assert_eq!(
			code(store.set_state(&id("SLUS-00000"), GameEvent::AnalyzeQueued)),
			Some("RF-LIB-001")
		);
	}

	#[test]
	fn get_of_an_unknown_game_is_rf_lib_001() {
		let (_dir, _layout, store) = store();
		assert_eq!(code(store.get(&id("SLUS-00000"))), Some("RF-LIB-001"));
	}

	#[test]
	fn the_same_identity_twice_is_rf_lib_002() {
		let (_dir, _layout, store) = store();
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		assert_eq!(
			code(store.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")),
			Some("RF-LIB-002")
		);
		assert_eq!(store.list().expect("list").len(), 1);
	}

	#[test]
	fn a_new_path_for_the_same_image_relocates() {
		let (_dir, _layout, store) = store();
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		let outcome = store
			.add(&identity("SLUS-21672", SHA_A), "/y/a.iso")
			.expect("relocate");
		assert!(matches!(outcome, AddOutcome::Relocated(ref e) if e.image_path == "/y/a.iso"));
		assert_eq!(
			store.get(&id("SLUS-21672")).expect("get").image_path,
			"/y/a.iso"
		);
		assert_eq!(store.list().expect("list").len(), 1);
	}

	#[test]
	fn same_serial_with_another_image_is_rf_lib_006() {
		let (_dir, _layout, store) = store();
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		let err = store
			.add(&identity("SLUS-21672", SHA_B), "/x/b.iso")
			.expect_err("conflict");
		assert_eq!(err.code(), Some("RF-LIB-006"));
		assert_eq!(err.detail(), Some("same serial, different image"));
		assert_eq!(
			store.get(&id("SLUS-21672")).expect("get").image_sha256,
			SHA_A
		);
	}

	#[test]
	fn malformed_identities_are_usage_errors() {
		let (_dir, layout, store) = store();
		let bad = [
			identity("slus-21672", SHA_A),
			identity("../../etc", SHA_A),
			identity("SLUS-21672", "ABC"),
			identity("SLUS-21672", &SHA_A.to_uppercase()),
		];
		let mut region = identity("SLUS-21672", SHA_A);
		region.region = "MARS".to_owned();
		let mut format = identity("SLUS-21672", SHA_A);
		format.image.format = "bin".to_owned();
		let mut version = identity("SLUS-21672", SHA_A);
		version.schema_version = 2;
		for record in bad.iter().chain([&region, &format, &version]) {
			assert_eq!(code(store.add(record, "/x/a.iso")), Some("RF-CFG-004"));
		}
		assert_eq!(
			code(store.add(&identity("SLUS-21672", SHA_A), "")),
			Some("RF-CFG-004")
		);
		assert!(!layout.library_path().exists());
	}

	fn seed_game_files(layout: &DataDirLayout, g: &GameId) {
		fs::write(layout.analysis_path(g), b"{}").expect("analysis");
		fs::write(layout.settings_path(g), b"").expect("settings");
		fs::write(layout.saves_dir(g).join("mc0.ps2"), b"save").expect("save");
		fs::write(layout.mods_dir(g).join("m.txt"), b"mod").expect("mod");
		fs::write(
			layout
				.reports_dir(g)
				.join("bld-20260101T000000Z-aaaaaaaa.json"),
			b"{}",
		)
		.expect("old");
		fs::write(
			layout
				.reports_dir(g)
				.join("bld-20260101T000000Z-aaaaaaaa.md"),
			b"#",
		)
		.expect("old");
		fs::write(
			layout
				.reports_dir(g)
				.join("bld-20260202T000000Z-aaaaaaaa.json"),
			b"{}",
		)
		.expect("new");
		let build = layout
			.builds_dir(g)
			.join("bld-20260101T000000Z-aaaaaaaa")
			.join("work");
		fs::create_dir_all(&build).expect("build dir");
		fs::write(build.join("x"), b"x").expect("build file");
	}

	#[test]
	fn remove_entry_also_removes_backup_siblings() {
		let (_dir, layout, store) = store();
		let g = id("SLUS-21672");
		store
			.add(&identity("SLUS-21672", SHA_A), "/games/a.iso")
			.expect("add");
		seed_game_files(&layout, &g);
		let identity_path = layout.identity_path(&g);
		let dir = identity_path.parent().expect("parent").to_owned();
		for n in [
			"identity.json.bak",
			"identity.json.bak.v0",
			"identity.json.corrupt-20260101T000000Z",
			"analysis.json.bak",
		] {
			fs::write(dir.join(n), b"secret").expect("sibling");
		}
		store.remove(&g, RemoveScope::Entry).expect("remove");
		let left: Vec<String> = fs::read_dir(&dir)
			.expect("dir")
			.flatten()
			.map(|e| e.file_name().to_string_lossy().into_owned())
			.filter(|n| n.starts_with("identity.json") || n.starts_with("analysis.json"))
			.collect();
		assert!(left.is_empty(), "left behind: {left:?}");
	}

	#[test]
	fn a_failed_deletion_keeps_the_index_entry_and_can_be_retried() {
		let (_dir, layout, store) = store();
		let g = id("SLUS-21672");
		store
			.add(&identity("SLUS-21672", SHA_A), "/games/a.iso")
			.expect("add");
		// A directory where analysis.json should be makes the file deletion fail.
		fs::create_dir(layout.analysis_path(&g)).expect("blocker");
		fs::write(layout.analysis_path(&g).join("x"), b"x").expect("blocker file");

		assert!(store.remove(&g, RemoveScope::Entry).is_err());
		assert!(
			store.get(&g).is_ok(),
			"the entry must survive a failed deletion"
		);

		fs::remove_dir_all(layout.analysis_path(&g)).expect("unblock");
		store.remove(&g, RemoveScope::Entry).expect("retry");
		assert_eq!(code(store.get(&g)), Some("RF-LIB-001"));
	}

	#[test]
	fn remove_entry_keeps_user_data() {
		let (dir, layout, store) = store();
		let image = dir.path().join("disc.iso");
		fs::write(&image, b"disc").expect("image");
		let g = id("SLUS-21672");
		store
			.add(&identity("SLUS-21672", SHA_A), &image.to_string_lossy())
			.expect("add");
		seed_game_files(&layout, &g);

		let report = store.remove(&g, RemoveScope::Entry).expect("remove");
		assert_eq!(code(store.get(&g)), Some("RF-LIB-001"));
		assert_eq!(store.list().expect("list").len(), 0);
		assert!(!layout.identity_path(&g).exists());
		assert!(!layout.analysis_path(&g).exists());
		assert!(!layout.builds_dir(&g).exists());
		assert!(layout.saves_dir(&g).join("mc0.ps2").is_file());
		assert!(layout.mods_dir(&g).join("m.txt").is_file());
		assert!(layout.settings_path(&g).is_file());
		assert!(
			!layout
				.reports_dir(&g)
				.join("bld-20260101T000000Z-aaaaaaaa.json")
				.exists()
		);
		assert!(
			!layout
				.reports_dir(&g)
				.join("bld-20260101T000000Z-aaaaaaaa.md")
				.exists()
		);
		assert!(
			layout
				.reports_dir(&g)
				.join("bld-20260202T000000Z-aaaaaaaa.json")
				.is_file()
		);
		assert_eq!(fs::read(&image).expect("image"), b"disc");
		assert!(
			report
				.removed
				.contains(&"games/SLUS-21672/identity.json".to_owned())
		);
	}

	#[test]
	fn remove_everything_deletes_saves_but_never_the_image() {
		let (dir, layout, store) = store();
		let image = dir.path().join("disc.iso");
		fs::write(&image, b"disc").expect("image");
		let g = id("SLUS-21672");
		store
			.add(&identity("SLUS-21672", SHA_A), &image.to_string_lossy())
			.expect("add");
		seed_game_files(&layout, &g);
		store
			.add(&identity("SCUS-97481", SHA_B), "/x/b.iso")
			.expect("other");

		let report = store.remove(&g, RemoveScope::Everything).expect("remove");
		assert!(!layout.game_dir(&g).exists());
		assert!(!layout.builds_dir(&g).exists());
		assert_eq!(fs::read(&image).expect("image"), b"disc");
		assert!(layout.identity_path(&id("SCUS-97481")).is_file());
		assert_eq!(store.list().expect("list").len(), 1);
		assert!(report.removed.contains(&"games/SLUS-21672".to_owned()));
	}

	#[test]
	fn remove_of_an_unknown_game_is_rf_lib_001() {
		let (_dir, _layout, store) = store();
		assert_eq!(
			code(store.remove(&id("SLUS-00000"), RemoveScope::Entry)),
			Some("RF-LIB-001")
		);
	}

	#[test]
	fn remove_is_refused_while_a_job_holds_the_game_lock() {
		let (_dir, layout, store) = store();
		let g = id("SLUS-21672");
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		let (held_tx, held_rx) = std::sync::mpsc::channel();
		let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
		let job_layout = layout.clone();
		let job_game = g.clone();
		// The lock order is per thread, so the "job" lives on its own thread.
		let job = std::thread::spawn(move || {
			let guard = LockManager::new(&job_layout).acquire(&LockName::Game(job_game));
			held_tx.send(guard.is_ok()).expect("signal");
			let _ = release_rx.recv_timeout(std::time::Duration::from_secs(30));
			drop(guard);
		});
		assert!(
			held_rx
				.recv_timeout(std::time::Duration::from_secs(30))
				.expect("held")
		);
		let err = store
			.remove(&g, RemoveScope::Entry)
			.expect_err("active job");
		assert_eq!(err.code(), Some("RF-LIB-006"));
		assert_eq!(err.detail(), Some("job active"));
		assert!(store.get(&g).is_ok());
		assert!(layout.identity_path(&g).is_file());
		release_tx.send(()).expect("release");
		job.join().expect("job thread");
		assert!(store.remove(&g, RemoveScope::Entry).is_ok());
	}

	#[test]
	fn entry_serialises_with_exactly_the_sdd_keys() {
		let (_dir, layout, store) = store();
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		let text = fs::read_to_string(layout.library_path()).expect("read");
		let value: serde_json::Value = serde_json::from_str(&text).expect("json");
		let mut top: Vec<&str> = value
			.as_object()
			.expect("object")
			.keys()
			.map(String::as_str)
			.collect();
		top.sort_unstable();
		assert_eq!(top, ["games", "schema_version", "updated_at"]);
		let entry = value["games"][0].as_object().expect("entry");
		let mut keys: Vec<&str> = entry.keys().map(String::as_str).collect();
		keys.sort_unstable();
		let mut expected = [
			"game_id",
			"title",
			"image_path",
			"image_sha256",
			"image_format",
			"added_at",
			"state",
			"base_state",
			"last_error",
			"latest_build_id",
			"compat_level",
			"last_played_at",
		];
		expected.sort_unstable();
		assert_eq!(keys, expected);
		assert_eq!(entry["state"], "imported");
		assert!(entry["base_state"].is_null());
		assert_eq!(entry["compat_level"], "C1");
		assert_eq!(value["schema_version"], 1);
	}

	#[test]
	fn identity_json_has_the_sdd_keys_and_optional_ones_only_when_set() {
		let (_dir, layout, store) = store();
		let mut record = identity("SLUS-21672", SHA_A);
		store.add(&record, "/x/a.iso").expect("add");
		let value: serde_json::Value = serde_json::from_slice(
			&fs::read(layout.identity_path(&id("SLUS-21672"))).expect("read"),
		)
		.expect("json");
		let mut keys: Vec<&str> = value
			.as_object()
			.expect("object")
			.keys()
			.map(String::as_str)
			.collect();
		keys.sort_unstable();
		let mut expected = [
			"schema_version",
			"game_id",
			"region",
			"disc_version",
			"media",
			"boot_executable",
			"video_mode",
			"image",
			"identified_at",
			"tool_version",
		];
		expected.sort_unstable();
		assert_eq!(keys, expected);

		record.game_id = "SCUS-97481".to_owned();
		record.serial_raw = Some("SCUS_974.81".to_owned());
		record.volume_id = Some("VOL".to_owned());
		store.add(&record, "/x/b.iso").expect("add");
		let value: serde_json::Value = serde_json::from_slice(
			&fs::read(layout.identity_path(&id("SCUS-97481"))).expect("read"),
		)
		.expect("json");
		assert_eq!(value["serial_raw"], "SCUS_974.81");
		assert_eq!(value["volume_id"], "VOL");
	}

	#[test]
	fn a_transient_state_in_the_index_is_rejected() {
		let (_dir, layout, store) = store();
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		let text = fs::read_to_string(layout.library_path())
			.expect("read")
			.replace("\"imported\"", "\"building\"");
		fs::write(layout.library_path(), text).expect("write");
		assert_eq!(code(store.list()), Some("RF-LIB-003"));
	}

	#[test]
	fn a_newer_index_is_refused_and_left_alone() {
		let (_dir, layout, store) = store();
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		let text = fs::read_to_string(layout.library_path())
			.expect("read")
			.replace("\"schema_version\": 1", "\"schema_version\": 9");
		fs::write(layout.library_path(), &text).expect("write");
		assert_eq!(
			code(store.add(&identity("SCUS-97481", SHA_B), "/x/b.iso")),
			Some("RF-LIB-003")
		);
		assert_eq!(
			fs::read_to_string(layout.library_path()).expect("read"),
			text
		);
	}

	#[test]
	fn listing_a_thousand_entries_is_fast() {
		let (_dir, layout, store) = store();
		let mut index = LibraryFile::empty("2026-11-28T12:00:00Z".to_owned());
		for n in 0..1000 {
			index.games.push(LibraryEntry {
				game_id: format!("SLUS-{n:05}"),
				title: Some(format!("Game {n}")),
				image_path: format!("/games/{n}.iso"),
				image_sha256: SHA_A.to_owned(),
				image_format: "iso".to_owned(),
				added_at: "2026-11-28T12:00:00Z".to_owned(),
				state: GameState::Imported,
				base_state: None,
				last_error: None,
				latest_build_id: None,
				compat_level: CompatLevel::new(1).expect("level"),
				last_played_at: None,
				extra: Extra::new(),
			});
		}
		write_versioned(&layout.library_path(), &index, &RECORD_POLICY).expect("seed");
		let started = Instant::now();
		let listed = store.list().expect("list");
		assert_eq!(listed.len(), 1000);
		assert!(
			started.elapsed() < Duration::from_millis(500),
			"{:?}",
			started.elapsed()
		);
	}

	/// Gives the folder its mode back, also when an assertion fails.
	#[cfg(unix)]
	struct Restore(std::path::PathBuf);

	#[cfg(unix)]
	impl Drop for Restore {
		fn drop(&mut self) {
			use std::os::unix::fs::PermissionsExt;
			let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
		}
	}

	/// A failure to look at `library.json` used to read as "no file": an empty library, which the
	/// next add wrote over the real one (BUG-016).
	#[cfg(unix)]
	#[test]
	fn an_index_that_cannot_be_looked_at_is_an_error_and_not_an_empty_library() {
		use std::os::unix::fs::PermissionsExt;
		let (dir, layout, store) = store();
		store
			.add(&identity("SLUS-21672", SHA_A), "/x/a.iso")
			.expect("add");
		let restore = Restore(dir.path().to_path_buf());
		fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o000)).expect("chmod");
		if fs::symlink_metadata(layout.library_path()).is_ok() {
			// The tests run with rights that ignore the mode (root): the failure cannot be made.
			return;
		}
		assert_eq!(code(store.list()), Some("RF-IO-002"));
		assert_eq!(code(store.get(&id("SLUS-21672"))), Some("RF-IO-002"));
		drop(restore);
		assert_eq!(store.list().expect("readable again").len(), 1);
	}

	#[test]
	fn a_missing_index_is_still_an_empty_library() {
		let (_dir, layout, store) = store();
		assert!(!layout.library_path().exists());
		assert_eq!(store.list().expect("empty").len(), 0);
		assert_eq!(code(store.get(&id("SLUS-21672"))), Some("RF-LIB-001"));
	}
}
