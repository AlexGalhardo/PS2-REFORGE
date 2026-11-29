//! The one place that chooses the data directory for both programs, and migrates the directory
//! of the old name (ADR-0019 rules 2 and 3, EPIC-028).
//!
//! Order of choice: `--data-dir`, then `REFORGEON_DATA_DIR` (or its deprecated spelling), then the
//! per-user location of the system. Only the default location is ever migrated: an explicit
//! directory is used as given and never triggers a migration.
//!
//! Migration, only when the default `reforgeon` directory is missing and the sibling `ps2-reforge`
//! exists:
//!
//! 1. refuse when the old directory or the target is a link or a reparse point;
//! 2. write a marker file inside the old directory, so that a crash can be resumed. It lists the
//!    prepared engines: the name of each directory directly under `engine/` that holds a
//!    preparation record, and the SHA-256 of that record. If an engine cannot be checked (a link,
//!    a reparse point, something unreadable), nothing is renamed;
//! 3. rename the old directory to the new name, which is one atomic step because both share a
//!    parent. Nothing is copied and nothing is deleted. If the rename fails the old directory
//!    keeps being used and the reason is reported;
//! 4. rewrite the absolute paths that the stored files keep and that point into the old
//!    directory (`image_path` of the library, `paths.library_dirs` of the settings), each with
//!    the atomic writer;
//! 5. set aside the preparation record of every listed engine (rename, never delete), so that
//!    the engine counts as not prepared: its tool folders hold absolute paths of the old
//!    directory, and `engine prepare` replaces an engine that is not prepared. Then remove the
//!    marker. A crash before that is finished by the next start.
//!
//! The list is made before the rename, so it can only name engines prepared in the old directory,
//! and it is never changed after the rename. A record is set aside only while its content is the
//! listed one. Preparing again writes another record (it holds the time of the preparation), so
//! that engine is never reset, whatever the file times say and for as long as the marker stays.
//!
//! If both directories exist the new one is used and the old one is only reported (`doctor`).
//!
//! Programs that start together take turns through a lock file next to both directories (inside
//! the directory it would stop the rename on Windows). It is exclusive while one of them
//! migrates, so the others wait until the stored paths are rewritten. A program that keeps the
//! old directory holds it shared until it exits ([`Resolved::in_use`]), so no other one renames
//! the directory under it. A version from before the rename does not know this lock, so a job
//! lock it holds inside the old directory stops the migration too.
//! The caller shows [`Migration`] to the user; the fixed sentences never repeat a path.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, File, TryLockError};
use std::io::{self, Write as _};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::atomic::write_atomic;
use crate::env_fallback;
use crate::error::CoreError;
use crate::layout::{DataDirLayout, PREPARED_RECORD};
use crate::library::LibraryStore;
use crate::locks::{LockManager, LockName};
use crate::patches::hex_lower;
use crate::schema::{MAX_STORED_READ, presence, read_regular_capped};
use crate::settings::MAX_FILE_BYTES;

/// Name of the data directory.
pub const DIR_NAME: &str = "reforgeon";
/// Name the directory had before ADR-0019; kept only to find and report it.
pub const LEGACY_DIR_NAME: &str = "ps2-reforge";
/// Name of the marker file that makes a half-finished migration resumable. It holds [`Engines`].
const MARKER_NAME: &str = ".reforgeon-migration";
/// Appended to the name of a preparation record that the migration sets aside.
const RESET_SUFFIX: &str = ".before-migration";
/// Name of the lock file next to both directories. It is removed when the migration is done.
const TURN_NAME: &str = ".reforgeon-migration.lock";
/// How long a start waits for the one that is migrating: longer than its two lock timeouts.
const TURN_TIMEOUT: Duration = Duration::from_secs(30);
const TURN_POLL: Duration = Duration::from_millis(10);
/// Name of the environment variable that chooses the directory.
pub const DATA_DIR_VAR: &str = "REFORGEON_DATA_DIR";

/// Operating system family, for the per-user location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
	Windows,
	Linux,
	MacOs,
}

impl Platform {
	/// The platform this binary was built for. Other targets use the Linux layout.
	#[must_use]
	pub fn current() -> Self {
		if cfg!(windows) {
			Self::Windows
		} else if cfg!(target_os = "macos") {
			Self::MacOs
		} else {
			Self::Linux
		}
	}
}

/// Why no directory could be chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocateError {
	/// `--data-dir` was given with an empty value (BUG-008).
	EmptyFlag,
	/// The variable the default location is built from is not set.
	MissingBase(&'static str),
}

impl std::fmt::Display for LocateError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::EmptyFlag => f.write_str("--data-dir requires a non-empty value"),
			Self::MissingBase(var) => write!(
				f,
				"cannot choose a data directory: {var} is not set; pass --data-dir or set {DATA_DIR_VAR}"
			),
		}
	}
}

impl std::error::Error for LocateError {}

/// The directory chosen from the flag, the environment and the platform, before any file system
/// access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
	pub path: PathBuf,
	/// True for `--data-dir` and `REFORGEON_DATA_DIR`: such a directory is never migrated.
	pub explicit: bool,
	/// Warnings about a deprecated variable name that was read.
	pub warnings: Vec<String>,
}

/// What happened to the old directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Migration {
	/// An explicit directory, or no old directory to look at.
	NotNeeded,
	/// The old directory was renamed (or a half-finished migration was resumed).
	Migrated {
		/// Stored paths that were rewritten from the old directory to the new one.
		paths_rewritten: usize,
		/// True when a stored file could not be rewritten; the next start tries again.
		paths_pending: bool,
		/// Engines that the migration marked as not prepared, by this start or an earlier one,
		/// and that were not prepared again since.
		engines_reset: usize,
		/// True when an engine could not be handled; the next start tries again.
		engines_pending: bool,
	},
	/// The old directory keeps being used; nothing was moved.
	Kept(KeptReason),
	/// Both directories exist: the new one is used and the old one is left untouched.
	LegacyLeftover,
}

impl Migration {
	/// The sentence to show the user, when there is one. It never repeats a path.
	#[must_use]
	pub fn notice(&self) -> Option<String> {
		match self {
			Self::NotNeeded | Self::LegacyLeftover => None,
			Self::Migrated {
				paths_pending,
				engines_reset,
				engines_pending,
				..
			} => {
				let mut text = String::from(
					"the data directory was renamed to reforgeon (nothing was copied or deleted)",
				);
				if *engines_reset > 0 {
					text.push_str(
						"; the engine must be prepared again before the next build (run 'reforgeon engine prepare', which replaces the engine folder), and games built before may have to be built again",
					);
				}
				if *paths_pending {
					text.push_str(
						"; some stored paths could not be updated yet and are tried again at the next start",
					);
				}
				if *engines_pending {
					text.push_str(
						"; an engine could not be marked as not prepared and is tried again at the next start, so do not build before that",
					);
				}
				Some(text)
			}
			Self::Kept(reason) => Some(format!(
				"warning: {}; the old directory keeps being used",
				reason.as_str()
			)),
		}
	}
}

/// Why the old directory was not renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeptReason {
	/// The old directory is a link or a reparse point.
	SourceIsLink,
	/// The new name is a dangling link or a reparse point.
	TargetIsLink,
	/// The old directory cannot be inspected or the marker cannot be written into it.
	NotWritable,
	/// An engine directory or its preparation record is a link or cannot be read, so it could
	/// not be marked as not prepared afterwards.
	EngineUnchecked,
	/// Another program is using the old directory.
	InUse,
	/// The rename failed; the kind is the operating system's reason.
	RenameFailed(io::ErrorKind),
}

impl KeptReason {
	/// A fixed sentence that never repeats a path.
	#[must_use]
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::SourceIsLink => "the old data directory is a link, so it was not renamed",
			Self::TargetIsLink => "the new data directory name is a link, so nothing was renamed",
			Self::NotWritable => "the old data directory cannot be written, so it was not renamed",
			Self::InUse => "another program is using the old data directory, so it was not renamed",
			Self::EngineUnchecked => {
				"an engine folder in the old data directory is a link or cannot be read, so nothing was renamed"
			}
			Self::RenameFailed(_) => "the old data directory could not be renamed",
		}
	}
}

/// The directory to use and what the migration did.
#[derive(Debug)]
pub struct Resolved {
	pub path: PathBuf,
	pub migration: Migration,
	pub warnings: Vec<String>,
	/// Set when the old directory keeps being used. The caller keeps it until it no longer uses
	/// the directory: while it lives, no other program renames the directory.
	pub in_use: Option<File>,
}

/// Chooses the directory without touching the file system.
///
/// `get` reads one environment variable. An empty value counts as unset.
///
/// # Errors
/// [`LocateError`] when the flag is empty or the default location cannot be built.
pub fn locate(
	flag: Option<&Path>,
	get: &dyn Fn(&str) -> Option<String>,
	platform: Platform,
) -> Result<Location, LocateError> {
	if let Some(dir) = flag {
		if dir.as_os_str().is_empty() {
			return Err(LocateError::EmptyFlag);
		}
		return Ok(Location {
			path: dir.to_path_buf(),
			explicit: true,
			warnings: Vec::new(),
		});
	}
	if let Some(found) = env_fallback::lookup(get, DATA_DIR_VAR) {
		return Ok(Location {
			path: PathBuf::from(found.value),
			explicit: true,
			warnings: found.warning.into_iter().collect(),
		});
	}
	let need = |var: &'static str| {
		get(var)
			.filter(|v| !v.is_empty())
			.map(PathBuf::from)
			.ok_or(LocateError::MissingBase(var))
	};
	let path = match platform {
		Platform::Windows => need("LOCALAPPDATA")?.join(DIR_NAME),
		Platform::MacOs => need("HOME")?
			.join("Library")
			.join("Application Support")
			.join(DIR_NAME),
		Platform::Linux => match get("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
			// The XDG specification says a relative path is invalid and shall be ignored. The check
			// is textual so that it gives the same answer on every host.
			Some(base) if base.starts_with('/') => PathBuf::from(base).join(DIR_NAME),
			_ => need("HOME")?.join(".local").join("share").join(DIR_NAME),
		},
	};
	Ok(Location {
		path,
		explicit: false,
		warnings: Vec::new(),
	})
}

/// [`locate`] followed by [`migrate`]: the single resolver of both programs.
///
/// # Errors
/// [`LocateError`], as [`locate`].
pub fn resolve(
	flag: Option<&Path>,
	get: &dyn Fn(&str) -> Option<String>,
	platform: Platform,
) -> Result<Resolved, LocateError> {
	Ok(migrate(&locate(flag, get, platform)?))
}

/// The old directory next to `new`, when `new` is the default directory.
#[must_use]
pub fn legacy_sibling(new: &Path) -> Option<PathBuf> {
	if new.file_name() != Some(OsStr::new(DIR_NAME)) {
		return None;
	}
	Some(new.parent()?.join(LEGACY_DIR_NAME))
}

#[derive(Debug, PartialEq, Eq)]
enum Entry {
	Missing,
	Dir,
	/// A link, a reparse point, or anything that must not be followed.
	Link,
	/// A file or something else that is not a directory.
	Other,
	Unreadable,
}

fn is_reparse(meta: &fs::Metadata) -> bool {
	#[cfg(windows)]
	{
		use std::os::windows::fs::MetadataExt;
		const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
		meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
	}
	#[cfg(not(windows))]
	{
		let _ = meta;
		false
	}
}

fn probe(path: &Path) -> Entry {
	match fs::symlink_metadata(path) {
		Ok(meta) if meta.file_type().is_symlink() || is_reparse(&meta) => Entry::Link,
		Ok(meta) if meta.is_dir() => Entry::Dir,
		Ok(_) => Entry::Other,
		Err(e) if e.kind() == io::ErrorKind::NotFound => Entry::Missing,
		Err(_) => Entry::Unreadable,
	}
}

/// What to do about the two names.
enum Plan {
	/// Use the new directory; there is nothing to migrate.
	Settled(Migration),
	/// Keep using the old directory.
	Keep(KeptReason),
	Rename,
	/// The rename is done; the stored paths may not be.
	Resume,
}

fn plan(old: &Path, new: &Path) -> Plan {
	// The old name is looked at first: a rename in between shows both names, never neither.
	let (old_entry, new_entry) = (probe(old), probe(new));
	match (new_entry, old_entry) {
		(Entry::Dir, _) if new.join(MARKER_NAME).is_file() => Plan::Resume,
		// A link that leads to a directory (or a directory that is a reparse point, such as a
		// cloud placeholder) is a new directory in use: both exist.
		(Entry::Link, Entry::Dir) if !new.is_dir() => Plan::Keep(KeptReason::TargetIsLink),
		(Entry::Dir | Entry::Other | Entry::Link, Entry::Dir | Entry::Link | Entry::Other) => {
			Plan::Settled(Migration::LegacyLeftover)
		}
		(Entry::Missing, Entry::Dir) => Plan::Rename,
		(Entry::Missing, Entry::Link) => Plan::Keep(KeptReason::SourceIsLink),
		(Entry::Missing, Entry::Unreadable) => Plan::Keep(KeptReason::NotWritable),
		_ => Plan::Settled(Migration::NotNeeded),
	}
}

/// Opens the lock file next to `new`. A link in its place is not followed.
fn open_turn(new: &Path) -> Option<(PathBuf, File)> {
	let path = new.with_file_name(TURN_NAME);
	if !matches!(probe(&path), Entry::Missing | Entry::Other) {
		return None;
	}
	let mut options = fs::OpenOptions::new();
	options.read(true).write(true).create(true).truncate(false);
	#[cfg(unix)]
	{
		use std::os::unix::fs::OpenOptionsExt;
		options.mode(0o600);
	}
	let file = options.open(&path).ok()?;
	Some((path, file))
}

/// True when a program holds a job lock inside `old`.
fn has_running_job(old: &Path) -> bool {
	let layout = DataDirLayout::new(old);
	let Ok(entries) = layout
		.confine(&layout.locks_dir())
		.and_then(|dir| fs::read_dir(dir).map_err(|e| CoreError::from_io(&e, "read locks")))
	else {
		return false;
	};
	entries.flatten().any(|entry| {
		let name = entry.file_name();
		let name = name.to_string_lossy();
		(name.ends_with(".lock") || name.ends_with(".alive"))
			&& entry.file_type().is_ok_and(|kind| kind.is_file())
			&& fs::OpenOptions::new()
				.read(true)
				.write(true)
				.open(entry.path())
				.is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
	})
}

/// Migrates the old directory when the location is the default one. See the module comment.
#[must_use]
pub fn migrate(location: &Location) -> Resolved {
	let new = &location.path;
	let resolved = |path: &Path, migration, in_use| Resolved {
		path: path.to_path_buf(),
		migration,
		warnings: location.warnings.clone(),
		in_use,
	};
	let old = match legacy_sibling(new) {
		Some(old) if !location.explicit => old,
		_ => return resolved(new, Migration::NotNeeded, None),
	};
	let deadline = Instant::now() + TURN_TIMEOUT;
	loop {
		if let Plan::Settled(migration) = plan(&old, new) {
			return resolved(new, migration, None);
		}
		let Some((turn_path, turn)) = open_turn(new) else {
			break;
		};
		let reason = match turn.try_lock() {
			Ok(()) => {
				let outcome = match plan(&old, new) {
					Plan::Settled(migration) => resolved(new, migration, None),
					Plan::Resume => resolved(new, finish(&old, new), None),
					Plan::Rename => rename_old_to_new(&old, new, location),
					Plan::Keep(reason) => resolved(&old, Migration::Kept(reason), None),
				};
				let Migration::Kept(reason) = outcome.migration else {
					// Whoever waits on the removed file finds the new directory in place.
					let _ = fs::remove_file(turn_path);
					return outcome;
				};
				// An exclusive lock cannot become a shared one in one step, so another start may
				// migrate in between: the names are looked at again below.
				let _ = turn.unlock();
				while turn.try_lock_shared().is_err() && Instant::now() < deadline {
					thread::sleep(TURN_POLL);
				}
				reason
			}
			Err(TryLockError::WouldBlock) if turn.try_lock_shared().is_ok() => {
				// Nobody is migrating: the other holders keep using the old directory.
				KeptReason::InUse
			}
			Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
				thread::sleep(TURN_POLL);
				continue;
			}
			Err(_) => break,
		};
		return match plan(&old, new) {
			Plan::Settled(migration) => resolved(new, migration, None),
			Plan::Resume => resolved(new, finish(&old, new), None),
			Plan::Keep(reason) => resolved(&old, Migration::Kept(reason), Some(turn)),
			Plan::Rename => resolved(&old, Migration::Kept(reason), Some(turn)),
		};
	}
	// There is no turn to take (a parent that cannot be written, a file system without locks, or
	// a start that hangs while it migrates), so nothing is renamed.
	match plan(&old, new) {
		Plan::Settled(migration) => resolved(new, migration, None),
		Plan::Resume => resolved(new, finish(&old, new), None),
		Plan::Keep(reason) => resolved(&old, Migration::Kept(reason), None),
		Plan::Rename => resolved(&old, Migration::Kept(KeptReason::NotWritable), None),
	}
}

/// The part of the migration after the rename. Each stored file has its own lock, and doing it
/// twice changes nothing.
fn finish(old: &Path, new: &Path) -> Migration {
	let paths = rewrite_stored_paths(new, old);
	let engines = reset_engines(new);
	if paths.complete && engines.complete {
		let _ = fs::remove_file(new.join(MARKER_NAME));
	}
	Migration::Migrated {
		paths_rewritten: paths.rewritten,
		paths_pending: !paths.complete,
		engines_reset: engines.reset,
		engines_pending: !engines.complete,
	}
}

/// The prepared engines: directory name under `engine/` and SHA-256 of the preparation record.
type Engines = BTreeMap<String, String>;

fn record_digest(record: &Path) -> Option<String> {
	let bytes = read_regular_capped(record, MAX_STORED_READ).ok()?;
	Some(hex_lower(&Sha256::digest(&bytes)))
}

/// The prepared engines of the data directory `root`. `None` when one cannot be checked: it could
/// still count as prepared. A link is never followed.
fn list_engines(root: &Path) -> Option<Engines> {
	let engine_root = root.join("engine");
	match probe(&engine_root) {
		Entry::Missing => return Some(Engines::new()),
		Entry::Dir => {}
		_ => return None,
	}
	let mut engines = Engines::new();
	for entry in fs::read_dir(&engine_root).ok()? {
		let entry = entry.ok()?;
		match probe(&entry.path()) {
			Entry::Dir => {}
			Entry::Missing | Entry::Other => continue,
			Entry::Link | Entry::Unreadable => return None,
		}
		let record = entry.path().join(PREPARED_RECORD);
		match probe(&record) {
			// No record, or a directory in its place: the engine does not count as prepared.
			Entry::Missing | Entry::Dir => {}
			Entry::Other => {
				// An engine directory is named after a commit, so its name is text.
				let name = entry.file_name().into_string().ok()?;
				engines.insert(name, record_digest(&record)?);
			}
			Entry::Link | Entry::Unreadable => return None,
		}
	}
	Some(engines)
}

/// Writes a new marker. One that an earlier attempt left behind is replaced, because its list
/// can be older than the engines.
fn write_marker(marker: &Path, engines: &Engines) -> io::Result<()> {
	match fs::remove_file(marker) {
		Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
		_ => {}
	}
	let mut file = fs::OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(marker)?;
	file.write_all(&serde_json::to_vec(engines)?)?;
	// The rename must not reach the disk before the list.
	file.sync_all()
}

/// The list of the marker. `None` when it cannot be used: no guess is made then.
fn read_marker(new: &Path) -> Option<Engines> {
	let bytes = read_regular_capped(&new.join(MARKER_NAME), MAX_FILE_BYTES).ok()?;
	let engines: Engines = serde_json::from_slice(&bytes).ok()?;
	// The marker is a file in the data directory: its names are checked like any other input.
	let plain = |name: &String| {
		let mut parts = Path::new(name).components();
		matches!(
			(parts.next(), parts.next()),
			(Some(Component::Normal(part)), None) if part == OsStr::new(name)
		)
	};
	engines.keys().all(plain).then_some(engines)
}

struct EngineStep {
	reset: usize,
	complete: bool,
}

/// Step 5. Doing it twice changes nothing more.
fn reset_engines(new: &Path) -> EngineStep {
	let Some(engines) = read_marker(new) else {
		// Which records are old is not known. Without any record there is nothing to reset.
		return EngineStep {
			reset: 0,
			complete: list_engines(new).is_some_and(|found| found.is_empty()),
		};
	};
	let mut step = EngineStep {
		reset: 0,
		complete: true,
	};
	for (name, digest) in &engines {
		match reset_engine(new, name, digest) {
			Some(true) => step.reset += 1,
			Some(false) => {}
			None => step.complete = false,
		}
	}
	step
}

/// Sets the record of one listed engine aside. True when the engine has to be prepared again,
/// false when it was already or is gone, and `None` when it could not be done.
fn reset_engine(new: &Path, name: &str, digest: &str) -> Option<bool> {
	let engine_root = new.join("engine");
	match probe(&engine_root) {
		Entry::Missing => return Some(false),
		Entry::Dir => {}
		_ => return None,
	}
	let dir = engine_root.join(name);
	match probe(&dir) {
		Entry::Missing | Entry::Other => return Some(false),
		Entry::Dir => {}
		_ => return None,
	}
	let record = dir.join(PREPARED_RECORD);
	match probe(&record) {
		Entry::Missing | Entry::Dir => return Some(true),
		Entry::Other => {}
		_ => return None,
	}
	if record_digest(&record)? != digest {
		return Some(false);
	}
	if has_running_job(new) {
		return None;
	}
	let aside = dir.join(format!("{PREPARED_RECORD}{RESET_SUFFIX}"));
	fs::rename(&record, aside).ok().map(|()| true)
}

fn rename_old_to_new(old: &Path, new: &Path, location: &Location) -> Resolved {
	let kept = |reason| Resolved {
		path: old.to_path_buf(),
		migration: Migration::Kept(reason),
		warnings: location.warnings.clone(),
		in_use: None,
	};
	if has_running_job(old) {
		return kept(KeptReason::InUse);
	}
	let Some(engines) = list_engines(old) else {
		return lost_race(old, new, location).unwrap_or_else(|| kept(KeptReason::EngineUnchecked));
	};
	let marker = old.join(MARKER_NAME);
	if write_marker(&marker, &engines).is_err() {
		// Half a marker in a directory that is kept would be of no use.
		let _ = fs::remove_file(&marker);
		return lost_race(old, new, location).unwrap_or_else(|| kept(KeptReason::NotWritable));
	}
	if let Err(e) = fs::rename(old, new) {
		let _ = fs::remove_file(&marker);
		return lost_race(old, new, location)
			.unwrap_or_else(|| kept(KeptReason::RenameFailed(e.kind())));
	}
	Resolved {
		path: new.to_path_buf(),
		migration: finish(old, new),
		warnings: location.warnings.clone(),
		in_use: None,
	}
}

/// Another program renamed the old directory or created the new one between the probe and this
/// call. The new one wins; using an old name that is gone would make the core create an empty
/// directory under it.
fn lost_race(old: &Path, new: &Path, location: &Location) -> Option<Resolved> {
	(probe(new) == Entry::Dir).then(|| Resolved {
		path: new.to_path_buf(),
		migration: if probe(old) == Entry::Missing {
			Migration::NotNeeded
		} else {
			Migration::LegacyLeftover
		},
		warnings: location.warnings.clone(),
		in_use: None,
	})
}

struct Rewrite {
	rewritten: usize,
	complete: bool,
}

/// Rewrites the stored absolute paths that point into `old` so that they point into `new`.
/// Idempotent: a path that no longer starts with `old` is left alone.
fn rewrite_stored_paths(new: &Path, old: &Path) -> Rewrite {
	let layout = DataDirLayout::new(new);
	let mut outcome = Rewrite {
		rewritten: 0,
		complete: true,
	};
	for step in [
		rewrite_settings(&layout, new, old),
		rewrite_library(&layout, new, old),
	] {
		match step {
			Ok(count) => outcome.rewritten += count,
			Err(()) => outcome.complete = false,
		}
	}
	outcome
}

fn rewrite_settings(layout: &DataDirLayout, new: &Path, old: &Path) -> Result<usize, ()> {
	let path = layout.config_path();
	// A file that cannot be looked at is not an absent one: the step is then left for the next start.
	if !presence(fs::symlink_metadata(&path).map(|_| ())).map_err(|_| ())? {
		return Ok(0);
	}
	// Taken before the read: a setting changed while this waits for the lock must be kept.
	let _lock = LockManager::new(layout)
		.acquire(&LockName::Settings)
		.map_err(|_| ())?;
	let meta = fs::metadata(&path).map_err(|_| ())?;
	if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
		return Err(());
	}
	let text = fs::read_to_string(&path).map_err(|_| ())?;
	let mut table: toml::Table = text.parse().map_err(|_| ())?;
	let mut count = 0;
	if let Some(toml::Value::Table(paths)) = table.get_mut("paths")
		&& let Some(toml::Value::Array(dirs)) = paths.get_mut("library_dirs")
	{
		for dir in dirs.iter_mut() {
			if let toml::Value::String(text) = dir
				&& let Some(rebased) = rebase(text, old, new)
			{
				*text = rebased;
				count += 1;
			}
		}
	}
	if count > 0 {
		let bytes = toml::to_string(&table).map_err(|_| ())?;
		write_atomic(&path, bytes.as_bytes()).map_err(|_| ())?;
	}
	Ok(count)
}

fn rewrite_library(layout: &DataDirLayout, new: &Path, old: &Path) -> Result<usize, ()> {
	if !presence(fs::symlink_metadata(layout.library_path()).map(|_| ())).map_err(|_| ())? {
		return Ok(0);
	}
	let store = LibraryStore::unchecked(layout);
	let _lock = store.locks.acquire(&LockName::Library).map_err(|_| ())?;
	let mut index = store.load_index().map_err(|_| ())?;
	let mut count = 0;
	for entry in &mut index.games {
		if let Some(rebased) = rebase(&entry.image_path, old, new) {
			entry.image_path = rebased;
			count += 1;
		}
	}
	if count > 0 {
		store.save_index(&index).map_err(|_| ())?;
	}
	Ok(count)
}

fn same_component(a: Component<'_>, b: Component<'_>) -> bool {
	if cfg!(windows) {
		a.as_os_str()
			.to_string_lossy()
			.eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
	} else {
		a == b
	}
}

/// `stored` with the leading `old` replaced by `new`, when it points into `old`.
fn rebase(stored: &str, old: &Path, new: &Path) -> Option<String> {
	let mut rest = Path::new(stored).components();
	for expected in old.components() {
		if !same_component(rest.next()?, expected) {
			return None;
		}
	}
	Some(new.join(rest.as_path()).to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn reader<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
		move |key| {
			pairs
				.iter()
				.find(|(k, _)| *k == key)
				.map(|(_, v)| (*v).to_owned())
		}
	}

	#[test]
	fn locate_uses_the_per_user_location_of_each_system() {
		let get = reader(&[
			("LOCALAPPDATA", "C:\\Users\\u\\AppData\\Local"),
			("HOME", "/home/u"),
		]);
		let at = |platform| locate(None, &get, platform).map(|l| (l.path, l.explicit));
		assert_eq!(
			at(Platform::Windows),
			Ok((
				PathBuf::from("C:\\Users\\u\\AppData\\Local").join("reforgeon"),
				false
			))
		);
		assert_eq!(
			at(Platform::Linux),
			Ok((
				PathBuf::from("/home/u").join(".local/share/reforgeon"),
				false
			))
		);
		assert_eq!(
			at(Platform::MacOs),
			Ok((
				PathBuf::from("/home/u").join("Library/Application Support/reforgeon"),
				false
			))
		);
	}

	#[test]
	fn locate_prefers_an_absolute_xdg_data_home_and_ignores_a_relative_one() {
		let get = reader(&[("XDG_DATA_HOME", "/data"), ("HOME", "/home/u")]);
		assert_eq!(
			locate(None, &get, Platform::Linux).map(|l| l.path),
			Ok(PathBuf::from("/data").join("reforgeon"))
		);
		let get = reader(&[("XDG_DATA_HOME", "relative"), ("HOME", "/home/u")]);
		assert_eq!(
			locate(None, &get, Platform::Linux).map(|l| l.path),
			Ok(PathBuf::from("/home/u").join(".local/share/reforgeon"))
		);
	}

	#[test]
	fn locate_precedence_is_flag_then_environment_then_default() {
		let get = reader(&[("REFORGEON_DATA_DIR", "from-env"), ("HOME", "/h")]);
		let flag = PathBuf::from("from-flag");
		let by_flag = locate(Some(&flag), &get, Platform::Linux);
		assert_eq!(by_flag.map(|l| (l.path, l.explicit)), Ok((flag, true)));
		let by_env = locate(None, &get, Platform::Linux);
		assert_eq!(
			by_env.map(|l| (l.path, l.explicit)),
			Ok((PathBuf::from("from-env"), true))
		);
		let get = reader(&[("REFORGEON_DATA_DIR", ""), ("HOME", "/h")]);
		assert_eq!(
			locate(None, &get, Platform::Linux).map(|l| (l.path, l.explicit)),
			Ok((PathBuf::from("/h").join(".local/share/reforgeon"), false))
		);
	}

	#[test]
	fn locate_errors_keep_their_sentences() {
		let get = reader(&[]);
		assert_eq!(
			locate(Some(Path::new("")), &get, Platform::Linux),
			Err(LocateError::EmptyFlag)
		);
		let err = locate(None, &get, Platform::Windows).unwrap_err();
		assert_eq!(
			err.to_string(),
			"cannot choose a data directory: LOCALAPPDATA is not set; pass --data-dir or set REFORGEON_DATA_DIR"
		);
	}

	use crate::compat::CompatLevel;
	use crate::records::{LibraryEntry, LibraryFile};
	use crate::schema::Extra;
	use crate::state::GameState;

	/// A parent directory with the new and old names inside it. Every test works under it, never
	/// under the real per-user location.
	struct Parent {
		_dir: tempfile::TempDir,
		new: PathBuf,
		old: PathBuf,
	}

	fn parent() -> Parent {
		let dir = tempfile::tempdir().expect("temporary parent");
		let root = dir.path().to_path_buf();
		Parent {
			new: root.join(DIR_NAME),
			old: root.join(LEGACY_DIR_NAME),
			_dir: dir,
		}
	}

	/// A migration that rewrote `paths_rewritten` paths and found no engine to handle.
	fn migrated(paths_rewritten: usize, paths_pending: bool) -> Migration {
		Migration::Migrated {
			paths_rewritten,
			paths_pending,
			engines_reset: 0,
			engines_pending: false,
		}
	}

	fn default_location(new: &Path) -> Location {
		Location {
			path: new.to_path_buf(),
			explicit: false,
			warnings: Vec::new(),
		}
	}

	fn write(path: &Path, text: &str) {
		fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
		fs::write(path, text).expect("write");
	}

	fn entry(image_path: &str) -> LibraryEntry {
		LibraryEntry {
			game_id: "SCUS-97481".to_owned(),
			title: None,
			image_path: image_path.to_owned(),
			image_sha256: "0".repeat(64),
			image_format: "iso".to_owned(),
			added_at: "2026-01-01T00:00:00Z".to_owned(),
			state: GameState::Imported,
			base_state: None,
			last_error: None,
			latest_build_id: None,
			compat_level: CompatLevel::new(1).expect("level"),
			last_played_at: None,
			extra: Extra::new(),
		}
	}

	fn store_library(root: &Path, image_paths: &[String]) {
		let store = LibraryStore::unchecked(&DataDirLayout::new(root));
		let mut file = LibraryFile::empty("2026-01-01T00:00:00Z".to_owned());
		for (index, path) in image_paths.iter().enumerate() {
			let mut item = entry(path);
			item.game_id = format!("SCUS-9748{index}");
			file.games.push(item);
		}
		fs::create_dir_all(root).expect("root");
		store.save_index(&file).expect("save the library");
	}

	fn stored_paths(root: &Path) -> Vec<String> {
		let store = LibraryStore::unchecked(&DataDirLayout::new(root));
		let index = store.load_index().expect("load the library");
		index.games.into_iter().map(|g| g.image_path).collect()
	}

	#[test]
	fn data_dir_old_only_is_renamed_and_keeps_its_content() {
		let p = parent();
		write(&p.old.join("games/SCUS-97481/note.txt"), "kept");
		write(&p.old.join("config.toml"), "[engine]\njobs = 4\n");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.path, p.new);
		assert_eq!(resolved.migration, migrated(0, false));
		assert!(
			!p.old.exists(),
			"the old name is gone: it was renamed, not copied"
		);
		assert_eq!(
			fs::read_to_string(p.new.join("games/SCUS-97481/note.txt")).expect("moved"),
			"kept"
		);
		assert_eq!(
			fs::read_to_string(p.new.join("config.toml")).expect("moved"),
			"[engine]\njobs = 4\n"
		);
		assert!(!p.new.join(MARKER_NAME).exists(), "the marker is removed");
	}

	#[test]
	fn data_dir_new_only_is_left_alone() {
		let p = parent();
		write(&p.new.join("config.toml"), "x = 1\n");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.path, p.new);
		assert_eq!(resolved.migration, Migration::NotNeeded);
		assert!(!p.old.exists());
	}

	#[test]
	fn data_dir_neither_directory_is_not_created() {
		let p = parent();
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.migration, Migration::NotNeeded);
		assert!(!p.new.exists() && !p.old.exists());
	}

	#[test]
	fn data_dir_both_exist_uses_the_new_one_and_touches_neither() {
		let p = parent();
		write(&p.old.join("library.json"), "old");
		write(&p.new.join("library.json"), "new");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.path, p.new);
		assert_eq!(resolved.migration, Migration::LegacyLeftover);
		assert_eq!(
			fs::read_to_string(p.old.join("library.json")).expect("old"),
			"old"
		);
		assert_eq!(
			fs::read_to_string(p.new.join("library.json")).expect("new"),
			"new"
		);
		assert!(!p.old.join(MARKER_NAME).exists() && !p.new.join(MARKER_NAME).exists());
	}

	#[test]
	fn data_dir_explicit_directory_never_migrates_the_default_one() {
		let p = parent();
		write(&p.old.join("library.json"), "old");
		// The flag and the variable both name a directory that is called like the default one.
		let flag = locate(Some(&p.new), &reader(&[]), Platform::Linux).expect("flag");
		assert!(flag.explicit);
		let var = p.new.to_string_lossy().into_owned();
		let pairs = [("REFORGEON_DATA_DIR", var.as_str())];
		let get = reader(&pairs);
		let env = locate(None, &get, Platform::Linux).expect("env");
		assert!(env.explicit);
		for location in [flag, env] {
			let resolved = migrate(&location);
			assert_eq!(resolved.path, p.new);
			assert_eq!(resolved.migration, Migration::NotNeeded);
		}
		assert!(
			p.old.join("library.json").is_file(),
			"the old directory was not moved"
		);
		assert!(!p.new.exists());
	}

	#[test]
	fn data_dir_the_deprecated_variable_is_explicit_too_and_warns() {
		let p = parent();
		write(&p.old.join("library.json"), "old");
		let var = p.new.to_string_lossy().into_owned();
		let pairs = [("REFORGE_DATA_DIR", var.as_str())];
		let get = reader(&pairs);
		let resolved = resolve(None, &get, Platform::Linux).expect("resolve");
		assert_eq!(resolved.migration, Migration::NotNeeded);
		assert_eq!(resolved.warnings.len(), 1);
		assert!(p.old.is_dir() && !p.new.exists());
	}

	#[test]
	fn data_dir_a_refused_rename_keeps_using_the_old_directory() {
		let p = parent();
		write(&p.old.join("library.json"), "old");
		// On Windows a directory cannot be renamed while a file inside it is open without delete
		// sharing; on Unix the parent loses its write permission.
		#[cfg(windows)]
		let _guard = {
			use std::os::windows::fs::OpenOptionsExt;
			fs::OpenOptions::new()
				.read(true)
				.share_mode(1) // FILE_SHARE_READ only
				.open(p.old.join("library.json"))
				.expect("hold the file open")
		};
		#[cfg(unix)]
		let _restore = {
			use std::os::unix::fs::PermissionsExt;
			struct Restore(PathBuf);
			impl Drop for Restore {
				fn drop(&mut self) {
					let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
				}
			}
			let parent_dir = p.old.parent().expect("parent").to_path_buf();
			fs::set_permissions(&parent_dir, fs::Permissions::from_mode(0o555)).expect("lock");
			Restore(parent_dir)
		};
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.path, p.old, "the old directory keeps being used");
		assert!(
			matches!(resolved.migration, Migration::Kept(_)),
			"{:?}",
			resolved.migration
		);
		assert!(!p.new.exists());
		assert!(p.old.join("library.json").is_file());
		assert!(
			!p.old.join(MARKER_NAME).exists(),
			"no marker is left behind"
		);
	}

	#[cfg(unix)]
	#[test]
	fn data_dir_refuses_a_link_as_source_or_target() {
		use std::os::unix::fs::symlink;
		let elsewhere = tempfile::tempdir().expect("elsewhere");
		let p = parent();
		symlink(elsewhere.path(), &p.old).expect("link as the old directory");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(
			resolved.migration,
			Migration::Kept(KeptReason::SourceIsLink)
		);
		assert!(!p.new.exists());
		fs::remove_file(&p.old).expect("unlink");
		write(&p.old.join("library.json"), "old");
		symlink(elsewhere.path().join("dangling"), &p.new).expect("dangling target");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(
			resolved.migration,
			Migration::Kept(KeptReason::TargetIsLink)
		);
		assert_eq!(resolved.path, p.old);
		assert!(p.old.join("library.json").is_file());
	}

	#[test]
	fn data_dir_stored_paths_into_the_old_directory_are_rewritten_and_others_are_not() {
		let p = parent();
		let inside = p
			.old
			.join("elsewhere-inside")
			.to_string_lossy()
			.into_owned();
		let outside = tempfile::tempdir().expect("outside");
		let outside_text = outside
			.path()
			.join("disc.iso")
			.to_string_lossy()
			.into_owned();
		let lookalike = format!("{}-other/disc.iso", p.old.to_string_lossy());
		store_library(
			&p.old,
			&[inside.clone(), outside_text.clone(), lookalike.clone()],
		);
		let config = format!(
			"[paths]\nlibrary_dirs = [{}, {}]\n",
			toml::Value::String(inside.clone()),
			toml::Value::String(outside_text.clone())
		);
		write(&p.old.join("config.toml"), &config);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.migration, migrated(2, false));
		let moved = p
			.new
			.join("elsewhere-inside")
			.to_string_lossy()
			.into_owned();
		assert_eq!(
			stored_paths(&p.new),
			vec![moved.clone(), outside_text.clone(), lookalike]
		);
		let text = fs::read_to_string(p.new.join("config.toml")).expect("config");
		let table: toml::Table = text.parse().expect("toml");
		let dirs = table["paths"]["library_dirs"].as_array().expect("array");
		assert_eq!(dirs[0].as_str(), Some(moved.as_str()));
		assert_eq!(dirs[1].as_str(), Some(outside_text.as_str()));
		// Running the rewrite again changes nothing.
		let again = rewrite_stored_paths(&p.new, &p.old);
		assert_eq!((again.rewritten, again.complete), (0, true));
	}

	#[test]
	fn data_dir_no_stored_path_points_into_the_old_directory_in_the_usual_case() {
		let p = parent();
		let outside = tempfile::tempdir().expect("outside");
		let disc = outside
			.path()
			.join("disc.iso")
			.to_string_lossy()
			.into_owned();
		store_library(&p.old, std::slice::from_ref(&disc));
		write(
			&p.old.join("config.toml"),
			&format!(
				"[paths]\nlibrary_dirs = [{}]\n",
				toml::Value::String(disc.clone())
			),
		);
		let before_library = fs::read(p.old.join("library.json")).expect("library");
		let before_config = fs::read(p.old.join("config.toml")).expect("config");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.migration, migrated(0, false));
		// No path pointed in, so no file was rewritten: the bytes are the same.
		assert_eq!(
			fs::read(p.new.join("library.json")).expect("library"),
			before_library
		);
		assert_eq!(
			fs::read(p.new.join("config.toml")).expect("config"),
			before_config
		);
	}

	#[test]
	fn data_dir_an_interrupted_migration_is_finished_by_the_next_start() {
		let p = parent();
		let inside = p.old.join("inside").to_string_lossy().into_owned();
		store_library(&p.new, std::slice::from_ref(&inside));
		// The state after a crash between the rename and the rewrite: the directory has its new
		// name, the marker is still there and the stored path still names the old directory.
		write(&p.new.join(MARKER_NAME), "");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.migration, migrated(1, false));
		assert_eq!(
			stored_paths(&p.new),
			vec![p.new.join("inside").to_string_lossy().into_owned()]
		);
		assert!(!p.new.join(MARKER_NAME).exists());
		assert_eq!(
			migrate(&default_location(&p.new)).migration,
			Migration::NotNeeded
		);
	}

	#[test]
	fn data_dir_an_unreadable_stored_file_leaves_the_marker_for_the_next_start() {
		let p = parent();
		write(&p.old.join("library.json"), "{ not json");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.migration, migrated(0, true));
		assert_eq!(resolved.path, p.new, "the directory itself was moved");
		assert!(
			p.new.join(MARKER_NAME).is_file(),
			"kept so the rewrite is tried again"
		);
		assert_eq!(
			fs::read_to_string(p.new.join("library.json")).expect("untouched"),
			"{ not json"
		);
	}

	#[test]
	fn data_dir_losing_the_race_to_another_process_uses_the_new_directory() {
		let p = parent();
		// The state after the other process renamed: no old directory, the new one is there.
		write(&p.new.join("library.json"), "new");
		let resolved = rename_old_to_new(&p.old, &p.new, &default_location(&p.new));
		assert_eq!(
			resolved.path, p.new,
			"never the old name, which no longer exists"
		);
		assert_eq!(resolved.migration, Migration::NotNeeded);
		assert!(!p.old.exists(), "no empty old directory is created");
	}

	/// A start that keeps the old directory for a reason that goes away later: a directory is in
	/// the place of the marker. Works the same on every system and for every user.
	fn keep_old_once(p: &Parent) -> Resolved {
		let obstacle = p.old.join(MARKER_NAME);
		fs::create_dir(&obstacle).expect("obstacle");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.path, p.old);
		fs::remove_dir(&obstacle).expect("remove the obstacle");
		resolved
	}

	#[test]
	fn data_dir_is_not_renamed_under_a_running_program_that_kept_the_old_one() {
		let p = parent();
		write(&p.old.join("library.json"), "old");
		let running = keep_old_once(&p);
		let second = migrate(&default_location(&p.new));
		assert!(running.path.is_dir(), "renamed under a running program");
		assert_eq!(second.path, p.old);
		assert!(matches!(second.migration, Migration::Kept(_)));
		drop((running, second));
		let third = migrate(&default_location(&p.new));
		assert_eq!(third.path, p.new);
		assert!(!p.old.exists() && p.new.join("library.json").is_file());
	}

	#[test]
	fn data_dir_concurrent_starts_agree_on_one_directory_and_lose_nothing() {
		const STARTS: usize = 8;
		for round in 0..40 {
			let p = parent();
			let inside = p.old.join("inside").to_string_lossy().into_owned();
			store_library(&p.old, std::slice::from_ref(&inside));
			write(&p.old.join("games/SCUS-97480/saves/card.ps2"), "save");
			let barrier = std::sync::Barrier::new(STARTS);
			let opened: Vec<(Resolved, Vec<String>)> = std::thread::scope(|scope| {
				let starts: Vec<_> = (0..STARTS)
					.map(|_| {
						scope.spawn(|| {
							barrier.wait();
							let resolved = migrate(&default_location(&p.new));
							// What opening the core does first: it creates the directory.
							DataDirLayout::new(&resolved.path)
								.ensure_dirs()
								.expect("open");
							let seen = stored_paths(&resolved.path);
							(resolved, seen)
						})
					})
					.collect();
				starts
					.into_iter()
					.map(|start| start.join().expect("a start panicked"))
					.collect()
			});
			assert!(
				p.old.exists() != p.new.exists(),
				"round {round}: two directories"
			);
			let live = if p.new.exists() { &p.new } else { &p.old };
			let expected = live.join("inside").to_string_lossy().into_owned();
			for (resolved, seen) in &opened {
				assert_eq!(&resolved.path, live, "round {round}");
				assert_eq!(seen, std::slice::from_ref(&expected), "round {round}");
			}
			assert!(live.join("games/SCUS-97480/saves/card.ps2").is_file());
			assert!(!live.join(MARKER_NAME).exists(), "round {round}: marker");
			drop(opened);
			if p.new.exists() {
				let names: Vec<_> = fs::read_dir(p.new.parent().expect("parent"))
					.expect("list")
					.map(|e| e.expect("entry").file_name())
					.collect();
				assert_eq!(names, [DIR_NAME], "round {round}: nothing is left behind");
			}
		}
	}

	#[test]
	fn data_dir_with_a_job_running_in_the_old_directory_is_not_renamed() {
		let p = parent();
		write(&p.old.join("library.json"), "old");
		// A version from before the rename holds this lock while a game runs; the running game
		// saves to an absolute path inside the old directory.
		let id = "SCUS-97481".parse().expect("id");
		let running = LockManager::new(&DataDirLayout::new(&p.old))
			.acquire(&LockName::Game(id))
			.expect("game lock");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.path, p.old);
		assert_eq!(resolved.migration, Migration::Kept(KeptReason::InUse));
		assert!(!p.new.exists() && !p.old.join(MARKER_NAME).exists());
		drop((resolved, running));
		assert_eq!(migrate(&default_location(&p.new)).path, p.new);
	}

	#[test]
	fn data_dir_a_refused_rename_uses_the_new_directory_when_it_appeared_meanwhile() {
		let p = parent();
		write(&p.old.join("library.json"), "old");
		write(&p.new.join("library.json"), "new");
		let resolved = rename_old_to_new(&p.old, &p.new, &default_location(&p.new));
		assert_eq!(resolved.path, p.new, "both exist, so the new one wins");
		assert_eq!(resolved.migration, Migration::LegacyLeftover);
		for (dir, text) in [(&p.old, "old"), (&p.new, "new")] {
			let found = fs::read_to_string(dir.join("library.json")).expect("untouched");
			assert_eq!(found, text);
		}
		assert!(!p.old.join(MARKER_NAME).exists());
	}

	#[test]
	fn data_dir_the_path_rewrite_keeps_a_setting_changed_while_it_waits_for_the_lock() {
		let p = parent();
		let inside = p.old.join("inside").to_string_lossy().into_owned();
		let config = |jobs: u8| {
			format!(
				"[engine]\njobs = {jobs}\n\n[paths]\nlibrary_dirs = [{}]\n",
				toml::Value::String(inside.clone())
			)
		};
		write(&p.new.join("config.toml"), &config(4));
		write(&p.new.join(MARKER_NAME), "");
		let guard = LockManager::new(&DataDirLayout::new(&p.new))
			.acquire(&LockName::Settings)
			.expect("settings lock");
		std::thread::scope(|scope| {
			let start = scope.spawn(|| migrate(&default_location(&p.new)));
			std::thread::sleep(std::time::Duration::from_millis(300));
			write(&p.new.join("config.toml"), &config(7));
			drop(guard);
			start.join().expect("start");
		});
		let text = fs::read_to_string(p.new.join("config.toml")).expect("config");
		let table: toml::Table = text.parse().expect("toml");
		assert_eq!(table["engine"]["jobs"].as_integer(), Some(7), "{text}");
		assert!(!text.contains(LEGACY_DIR_NAME), "{text}");
	}

	#[test]
	fn data_dir_an_oversized_settings_file_is_not_read_and_stays_pending() {
		let p = parent();
		let inside = p.old.join("inside").to_string_lossy().into_owned();
		let mut config = format!(
			"[paths]\nlibrary_dirs = [{}]\n#",
			toml::Value::String(inside)
		);
		let limit = usize::try_from(crate::settings::MAX_FILE_BYTES).expect("limit");
		config.push_str(&"x".repeat(limit));
		write(&p.old.join("config.toml"), &config);
		assert_eq!(
			migrate(&default_location(&p.new)).migration,
			migrated(0, true)
		);
		let after = fs::read_to_string(p.new.join("config.toml")).expect("config");
		assert_eq!(after, config, "untouched");
	}

	#[test]
	fn data_dir_a_new_directory_behind_a_working_link_wins_over_the_old_one() {
		let target = tempfile::tempdir().expect("target");
		let p = parent();
		write(&p.old.join("library.json"), "old");
		write(&target.path().join("library.json"), "new");
		let made = crate::test_links::try_dir_link(target.path(), &p.new);
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.path, p.new, "both exist, so the new one wins");
		assert_eq!(resolved.migration, Migration::LegacyLeftover);
		assert!(p.old.join("library.json").is_file());
		assert!(!p.old.join(MARKER_NAME).exists());
		// Only the link itself goes away.
		#[cfg(windows)]
		fs::remove_dir(&p.new).expect("remove the link");
		#[cfg(unix)]
		fs::remove_file(&p.new).expect("remove the link");
		assert!(target.path().join("library.json").is_file());
	}

	// ---- TASK-568: the migration marks every engine as not prepared ----

	use crate::layout::PREPARED_RECORD as RECORD;
	use std::collections::BTreeMap;
	use std::time::{SystemTime, UNIX_EPOCH};

	type Tree = BTreeMap<String, Vec<u8>>;

	const ENGINE: &str = "955a12562134";
	const OTHER_ENGINE: &str = "0123456789ab";
	const RECORD_TEXT: &str = r#"{"schema_version":1,"engine_ref":{"commit":"955a12562134aaaa"},"prepared_at":"2026-01-01T00:00:00Z"}"#;

	/// Every entry below `root` by relative name with its bytes; links are listed, never followed.
	fn tree(root: &Path) -> Tree {
		fn walk(root: &Path, dir: &Path, out: &mut Tree) {
			let Ok(entries) = fs::read_dir(dir) else {
				return;
			};
			for entry in entries.flatten() {
				let path = entry.path();
				let rel = path
					.strip_prefix(root)
					.expect("below the root")
					.to_string_lossy()
					.replace('\\', "/");
				let meta = fs::symlink_metadata(&path).expect("metadata");
				if meta.file_type().is_symlink() || is_reparse(&meta) {
					out.insert(rel, b"<link>".to_vec());
				} else if meta.is_dir() {
					out.insert(format!("{rel}/"), Vec::new());
					walk(root, &path, out);
				} else {
					out.insert(rel, fs::read(&path).expect("read"));
				}
			}
		}
		let mut out = Tree::new();
		walk(root, root, &mut out);
		out
	}

	/// A synthetic engine directory: tool folders that name the data directory, a runner built in
	/// place, what a run records beside it, a seeded download, and (optionally) the record.
	fn put_engine(root: &Path, name: &str, record: Option<&str>) {
		let dir = root.join("engine").join(name);
		write(&dir.join("tools/clang.exe"), "tool");
		write(
			&dir.join("tools/config.txt"),
			&format!("path={}", root.display()),
		);
		write(&dir.join("build/native-G/ps2run.exe"), "runner");
		write(&dir.join("games/G/vu1/a.bin"), "vu");
		write(&dir.join("games/G/entries.txt"), "entries");
		write(&dir.join("downloads/a.tar"), "archive");
		if let Some(text) = record {
			write(&dir.join(RECORD), text);
		}
	}

	/// What the migration must never touch: downloads, builds, saves, backups, states, disc copy.
	fn put_other_data(root: &Path) {
		write(&root.join("cache/downloads/a.tar"), "cached");
		write(&root.join("builds/G/B/native/ps2run.exe"), "built");
		write(&root.join("games/G/saves/card.ps2"), "card");
		write(&root.join("games/G/saves/backups/b1/card.ps2"), "backup");
		write(&root.join("games/G/saves/states/s1"), "state");
		write(&root.join("games/G/disc.copy"), "disc");
	}

	/// `before` with the records of `names` renamed as the migration is expected to do.
	fn with_records_set_aside(mut before: Tree, names: &[&str]) -> Tree {
		for name in names {
			let key = format!("engine/{name}/{RECORD}");
			let bytes = before.remove(&key).expect("a record");
			before.insert(format!("{key}{RESET_SUFFIX}"), bytes);
		}
		before
	}

	fn engines_of(migration: &Migration) -> (usize, bool) {
		match migration {
			Migration::Migrated {
				engines_reset,
				engines_pending,
				..
			} => (*engines_reset, *engines_pending),
			other => panic!("not migrated: {other:?}"),
		}
	}

	fn record_path(root: &Path, name: &str) -> PathBuf {
		root.join("engine").join(name).join(RECORD)
	}

	/// The state of a start that crashed right after the rename: the new name, and the marker
	/// that was written before the rename.
	fn crashed_after_the_rename(p: &Parent) {
		let engines = list_engines(&p.new).expect("every engine can be checked");
		write_marker(&p.new.join(MARKER_NAME), &engines).expect("marker");
	}

	/// Nothing was renamed or changed because an engine could not be checked.
	fn assert_engine_unchecked(p: &Parent, old_before: &Tree, outside: (&Path, &Tree)) {
		for round in 0..2 {
			let resolved = migrate(&default_location(&p.new));
			assert_eq!(resolved.path, p.old, "round {round}");
			assert_eq!(
				resolved.migration,
				Migration::Kept(KeptReason::EngineUnchecked),
				"round {round}"
			);
			let text = resolved.migration.notice().expect("a notice");
			assert!(!text.contains('/') && !text.contains('\\'), "{text}");
			assert!(!p.new.exists(), "round {round}");
			assert_eq!(&tree(&p.old), old_before, "round {round}");
			assert_eq!(&tree(outside.0), outside.1, "round {round}");
		}
	}

	/// Makes the rename of a record fail until the guard is dropped. `None` when this machine
	/// cannot (a Unix user that ignores permissions).
	#[cfg_attr(
		windows,
		allow(clippy::unnecessary_wraps, reason = "only Unix can say no")
	)]
	fn block_rename(record: &Path) -> Option<Box<dyn std::any::Any>> {
		#[cfg(windows)]
		{
			use std::os::windows::fs::OpenOptionsExt;
			let handle = fs::OpenOptions::new()
				.read(true)
				.share_mode(1) // FILE_SHARE_READ only: no delete sharing, so no rename
				.open(record)
				.expect("hold the record open");
			Some(Box::new(handle))
		}
		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			struct Restore(PathBuf);
			impl Drop for Restore {
				fn drop(&mut self) {
					let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
				}
			}
			let dir = record.parent().expect("engine directory").to_path_buf();
			fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).expect("lock");
			let guard = Restore(dir.clone());
			if fs::File::create(dir.join(".probe")).is_ok() {
				let _ = fs::remove_file(dir.join(".probe"));
				return None;
			}
			Some(Box::new(guard))
		}
		#[cfg(not(any(windows, unix)))]
		{
			let _ = record;
			None
		}
	}

	#[test]
	fn data_dir_engine_with_a_record_is_not_prepared_after_the_migration_and_nothing_else_changes()
	{
		let p = parent();
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		put_other_data(&p.old);
		let before = tree(&p.old);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (1, false));
		assert!(
			!record_path(&p.new, ENGINE).exists(),
			"without its record the engine is not prepared"
		);
		let after = tree(&p.new);
		assert_eq!(
			after,
			with_records_set_aside(before, &[ENGINE]),
			"the record was set aside, every other name and byte is the same; the marker and the \
			 list in it are gone"
		);
		assert_eq!(
			fs::read_to_string(
				p.new
					.join("engine")
					.join(ENGINE)
					.join(format!("{RECORD}{RESET_SUFFIX}"))
			)
			.expect("the old record is kept"),
			RECORD_TEXT
		);
	}

	#[test]
	fn data_dir_several_engines_each_with_a_record_are_all_reset_and_one_without_is_not_touched() {
		let p = parent();
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		put_engine(&p.old, OTHER_ENGINE, Some(RECORD_TEXT));
		put_engine(&p.old, "ffffffffffff", None);
		write(
			&p.old.join("engine").join("stray.txt"),
			"a file, not an engine",
		);
		let before = tree(&p.old);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (2, false));
		assert_eq!(
			tree(&p.new),
			with_records_set_aside(before, &[ENGINE, OTHER_ENGINE])
		);
	}

	#[test]
	fn data_dir_without_an_engine_directory_nothing_is_created_or_reported() {
		let p = parent();
		write(&p.old.join("note.txt"), "kept");
		let before = tree(&p.old);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(resolved.migration, migrated(0, false));
		assert_eq!(tree(&p.new), before, "no engine directory appears");
		assert_eq!(
			resolved.migration.notice().map(|n| n.contains("engine")),
			Some(false)
		);
	}

	#[test]
	fn data_dir_an_engine_without_a_record_is_left_exactly_as_it_is() {
		let p = parent();
		put_engine(&p.old, ENGINE, None);
		let before = tree(&p.old);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, false));
		assert_eq!(tree(&p.new), before);
	}

	#[test]
	fn data_dir_an_engine_directory_that_is_a_link_keeps_the_old_directory() {
		let outside = tempfile::tempdir().expect("outside");
		put_engine(outside.path(), ENGINE, Some(RECORD_TEXT));
		let p = parent();
		write(&p.old.join("config.toml"), "x = 1\n");
		fs::create_dir_all(p.old.join("engine")).expect("engine directory");
		let made = crate::test_links::try_dir_link(
			&outside.path().join("engine").join(ENGINE),
			&p.old.join("engine").join(ENGINE),
		);
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		let before = (tree(&p.old), tree(outside.path()));
		assert_engine_unchecked(&p, &before.0, (outside.path(), &before.1));
	}

	#[test]
	fn data_dir_a_record_that_is_a_link_keeps_the_old_directory() {
		let outside = tempfile::tempdir().expect("outside");
		write(&outside.path().join("record.json"), RECORD_TEXT);
		let p = parent();
		put_engine(&p.old, ENGINE, None);
		let made = crate::test_links::try_file_symlink(
			&outside.path().join("record.json"),
			&record_path(&p.old, ENGINE),
		);
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		let before = (tree(&p.old), tree(outside.path()));
		assert_engine_unchecked(&p, &before.0, (outside.path(), &before.1));
	}

	/// Unlike a file link, a junction needs no privilege, so this also runs where that one cannot.
	#[test]
	fn data_dir_a_record_that_is_a_directory_link_keeps_the_old_directory() {
		let outside = tempfile::tempdir().expect("outside");
		write(&outside.path().join("inner.txt"), "inside");
		let p = parent();
		put_engine(&p.old, ENGINE, None);
		let made = crate::test_links::try_dir_link(outside.path(), &record_path(&p.old, ENGINE));
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		let before = (tree(&p.old), tree(outside.path()));
		assert_engine_unchecked(&p, &before.0, (outside.path(), &before.1));
	}

	#[test]
	fn data_dir_a_record_that_is_a_directory_cannot_make_an_engine_prepared_and_is_left_alone() {
		let p = parent();
		put_engine(&p.old, ENGINE, None);
		write(&record_path(&p.old, ENGINE).join("inner.txt"), "inside");
		let before = tree(&p.old);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, false));
		assert_eq!(tree(&p.new), before);
	}

	#[test]
	fn data_dir_the_folder_of_the_engines_that_is_a_link_keeps_the_old_directory() {
		let outside = tempfile::tempdir().expect("outside");
		put_engine(outside.path(), ENGINE, Some(RECORD_TEXT));
		let p = parent();
		write(&p.old.join("config.toml"), "x = 1\n");
		let made =
			crate::test_links::try_dir_link(&outside.path().join("engine"), &p.old.join("engine"));
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		let before = (tree(&p.old), tree(outside.path()));
		assert_engine_unchecked(&p, &before.0, (outside.path(), &before.1));
	}

	#[test]
	fn data_dir_a_record_that_cannot_be_changed_keeps_the_marker_and_the_next_start_finishes() {
		let p = parent();
		put_engine(&p.new, ENGINE, Some(RECORD_TEXT));
		crashed_after_the_rename(&p);
		let Some(guard) = block_rename(&record_path(&p.new, ENGINE)) else {
			eprintln!("skipped: a record cannot be made unchangeable here");
			return;
		};
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, true));
		assert!(record_path(&p.new, ENGINE).is_file(), "still there");
		assert!(p.new.join(MARKER_NAME).is_file(), "the marker stays");
		let notice = resolved.migration.notice().expect("a notice");
		assert!(notice.contains("tried again at the next start"), "{notice}");
		drop(guard);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (1, false));
		assert!(!record_path(&p.new, ENGINE).exists());
		assert!(!p.new.join(MARKER_NAME).exists(), "finished");
	}

	#[test]
	fn data_dir_a_start_that_crashed_before_the_step_resets_the_engines() {
		let p = parent();
		put_engine(&p.new, ENGINE, Some(RECORD_TEXT));
		crashed_after_the_rename(&p);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (1, false));
		assert!(!record_path(&p.new, ENGINE).exists());
		assert!(!p.new.join(MARKER_NAME).exists());
	}

	#[test]
	fn data_dir_a_start_that_crashed_during_the_step_finishes_what_is_left() {
		let p = parent();
		put_engine(&p.new, ENGINE, Some(RECORD_TEXT));
		put_engine(&p.new, OTHER_ENGINE, Some(RECORD_TEXT));
		crashed_after_the_rename(&p);
		// The first start set one record aside and then died.
		fs::rename(
			record_path(&p.new, ENGINE),
			record_path(&p.new, ENGINE).with_file_name(format!("{RECORD}{RESET_SUFFIX}")),
		)
		.expect("set one aside");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(
			engines_of(&resolved.migration),
			(2, false),
			"both have to be prepared again, also the one an earlier start set aside"
		);
		assert!(!record_path(&p.new, ENGINE).exists());
		assert!(!record_path(&p.new, OTHER_ENGINE).exists());
		assert!(!p.new.join(MARKER_NAME).exists());
		assert_eq!(
			fs::read_to_string(
				p.new
					.join("engine")
					.join(ENGINE)
					.join(format!("{RECORD}{RESET_SUFFIX}"))
			)
			.expect("kept"),
			RECORD_TEXT
		);
	}

	#[test]
	fn data_dir_a_start_that_crashed_after_the_step_only_removes_the_marker() {
		let p = parent();
		put_engine(&p.new, ENGINE, Some(RECORD_TEXT));
		crashed_after_the_rename(&p);
		fs::rename(
			record_path(&p.new, ENGINE),
			record_path(&p.new, ENGINE).with_file_name(format!("{RECORD}{RESET_SUFFIX}")),
		)
		.expect("set aside");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(
			engines_of(&resolved.migration),
			(1, false),
			"nobody may have seen the notice of the start that died"
		);
		assert!(!p.new.join(MARKER_NAME).exists());
		// A list without engines changes nothing.
		crashed_after_the_rename(&p);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, false));
		assert!(!p.new.join(MARKER_NAME).exists());
	}

	/// The marker stays for another reason (an unreadable library), the engine is reset by the
	/// first start, and the user prepares it again: later starts must leave it alone.
	fn stay_pending_with_one_reset_engine(p: &Parent) {
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		write(&p.old.join("library.json"), "{ not json");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(
			resolved.migration,
			Migration::Migrated {
				paths_rewritten: 0,
				paths_pending: true,
				engines_reset: 1,
				engines_pending: false,
			}
		);
		assert!(p.new.join(MARKER_NAME).is_file(), "kept for the library");
	}

	#[test]
	fn data_dir_an_engine_prepared_again_is_not_reset_by_a_later_start() {
		let p = parent();
		stay_pending_with_one_reset_engine(&p);
		// Preparing again replaces the whole engine directory with a new record inside.
		fs::remove_dir_all(p.new.join("engine").join(ENGINE)).expect("replaced");
		put_engine(
			&p.new,
			ENGINE,
			Some(
				r#"{"schema_version":1,"engine_ref":{"commit":"955a12562134aaaa"},"prepared_at":"2026-11-30T10:00:00Z","tools":[]}"#,
			),
		);
		let prepared = tree(&p.new.join("engine"));
		for round in 0..3 {
			let resolved = migrate(&default_location(&p.new));
			assert_eq!(engines_of(&resolved.migration), (0, false), "round {round}");
			assert_eq!(tree(&p.new.join("engine")), prepared, "round {round}");
			assert!(
				p.new.join(MARKER_NAME).is_file(),
				"still kept for the library"
			);
		}
	}

	#[test]
	fn data_dir_a_record_rewritten_in_place_is_not_reset_even_with_the_same_length() {
		let p = parent();
		stay_pending_with_one_reset_engine(&p);
		let new_record = record_path(&p.new, ENGINE);
		// Same length as the old record, a different time: the clock may even have moved back,
		// because only equality of the length and the time is ever compared.
		for time in [
			UNIX_EPOCH + Duration::from_secs(1),
			SystemTime::now() + Duration::from_hours(24),
		] {
			write(
				&new_record,
				&RECORD_TEXT.replace("2026-01-01", "2027-02-02"),
			);
			fs::File::options()
				.write(true)
				.open(&new_record)
				.expect("open")
				.set_modified(time)
				.expect("set the time");
			let resolved = migrate(&default_location(&p.new));
			assert_eq!(engines_of(&resolved.migration), (0, false));
			assert!(new_record.is_file(), "left alone");
		}
	}

	#[test]
	fn data_dir_an_engine_replaced_by_a_link_after_the_rename_is_not_followed() {
		let outside = tempfile::tempdir().expect("outside");
		put_engine(outside.path(), ENGINE, Some(RECORD_TEXT));
		let outside_before = tree(outside.path());
		let p = parent();
		put_engine(&p.new, ENGINE, Some(RECORD_TEXT));
		crashed_after_the_rename(&p);
		let dir = p.new.join("engine").join(ENGINE);
		// The link leads to a record with the listed content, so only the link protects it.
		for (link, to) in [
			(dir.clone(), outside.path().join("engine").join(ENGINE)),
			(p.new.join("engine"), outside.path().join("engine")),
		] {
			fs::remove_dir_all(&link).expect("replaced");
			let made = crate::test_links::try_dir_link(&to, &link);
			if !crate::test_links::link_made_or_skip(made) {
				return;
			}
			let resolved = migrate(&default_location(&p.new));
			assert_eq!(engines_of(&resolved.migration), (0, true));
			assert_eq!(tree(outside.path()), outside_before);
			assert!(p.new.join(MARKER_NAME).is_file(), "tried again later");
			// Only the link itself goes away.
			#[cfg(windows)]
			fs::remove_dir(&link).expect("remove the link");
			#[cfg(unix)]
			fs::remove_file(&link).expect("remove the link");
			fs::create_dir_all(&dir).expect("a real directory again");
		}
		prepare_again(&p);
		let prepared = tree(&p.new.join("engine"));
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, false));
		assert_eq!(tree(&p.new.join("engine")), prepared);
		assert!(!p.new.join(MARKER_NAME).exists(), "nothing is pending");
	}

	/// The record of an engine that the user prepared after the migration: the same length as
	/// [`RECORD_TEXT`], with another time of preparation inside.
	fn new_record() -> String {
		RECORD_TEXT.replace("2026-01-01", "2027-02-02")
	}

	/// What preparing again does: the whole directory is replaced, with a new record inside.
	fn prepare_again(p: &Parent) {
		fs::remove_dir_all(p.new.join("engine").join(ENGINE)).expect("replaced");
		put_engine(&p.new, ENGINE, Some(&new_record()));
	}

	#[test]
	fn data_dir_a_crash_while_the_migration_ends_never_resets_an_engine_prepared_again() {
		let p = parent();
		stay_pending_with_one_reset_engine(&p);
		prepare_again(&p);
		let prepared = tree(&p.new.join("engine"));
		// The library is repaired, and the next start dies just before it removes the marker.
		fs::remove_file(p.new.join("library.json")).expect("repaired");
		let marker = fs::read(p.new.join(MARKER_NAME)).expect("marker");
		let _ = migrate(&default_location(&p.new));
		fs::write(p.new.join(MARKER_NAME), marker).expect("the marker was not removed");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, false));
		assert_eq!(tree(&p.new.join("engine")), prepared, "left alone");
		assert!(!p.new.join(MARKER_NAME).exists());
	}

	#[test]
	fn data_dir_an_engine_prepared_between_the_rename_and_the_next_start_is_not_reset() {
		let p = parent();
		put_engine(&p.new, ENGINE, Some(RECORD_TEXT));
		crashed_after_the_rename(&p);
		// A program that was given the new directory explicitly finishes no migration.
		prepare_again(&p);
		let prepared = tree(&p.new.join("engine"));
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, false));
		assert_eq!(tree(&p.new.join("engine")), prepared, "left alone");
	}

	fn set_time(path: &Path, time: SystemTime) {
		fs::File::options()
			.write(true)
			.open(path)
			.expect("open")
			.set_modified(time)
			.expect("set the time");
	}

	#[test]
	fn data_dir_a_new_record_with_the_same_length_and_time_is_not_reset() {
		// A file system with coarse times, or a clock that moved back.
		let p = parent();
		let time = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		set_time(&record_path(&p.old, ENGINE), time);
		write(&p.old.join("library.json"), "{ not json");
		let _ = migrate(&default_location(&p.new));
		prepare_again(&p);
		set_time(&record_path(&p.new, ENGINE), time);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, false));
		assert!(record_path(&p.new, ENGINE).is_file(), "left alone");
	}

	#[test]
	fn data_dir_an_old_record_with_another_time_is_still_reset() {
		// The first start cannot change the record; then the data is copied or restored, which
		// changes the times and not the content.
		let p = parent();
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		let aside = p.old.join("engine").join(ENGINE);
		let aside = aside.join(format!("{RECORD}{RESET_SUFFIX}"));
		write(&aside.join("in-the-way.txt"), "keep");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, true));
		let blocked = p.new.join("engine").join(ENGINE);
		let blocked = blocked.join(format!("{RECORD}{RESET_SUFFIX}"));
		assert_eq!(
			fs::read_to_string(blocked.join("in-the-way.txt")).expect("kept"),
			"keep",
			"what is at the target name is left alone"
		);
		fs::remove_dir_all(&blocked).expect("clear the way");
		set_time(
			&record_path(&p.new, ENGINE),
			UNIX_EPOCH + Duration::from_secs(1_600_000_000),
		);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (1, false));
		assert!(!record_path(&p.new, ENGINE).exists(), "not prepared");
	}

	#[test]
	fn data_dir_the_notice_says_to_prepare_again_after_a_crash_and_until_it_is_done() {
		let p = parent();
		stay_pending_with_one_reset_engine(&p);
		// The first start could have died before anyone saw its notice.
		for round in 0..2 {
			let text = migrate(&default_location(&p.new)).migration.notice();
			let text = text.expect("a notice");
			assert!(text.contains("must be prepared again"), "{round}: {text}");
		}
		prepare_again(&p);
		let text = migrate(&default_location(&p.new)).migration.notice();
		let text = text.expect("the library is still pending");
		assert!(!text.contains("must be prepared again"), "{text}");
	}

	#[test]
	fn data_dir_an_engine_in_use_by_a_job_is_not_reset_until_the_job_ends() {
		let p = parent();
		put_engine(&p.new, ENGINE, Some(RECORD_TEXT));
		crashed_after_the_rename(&p);
		let job = LockManager::new(&DataDirLayout::new(&p.new))
			.acquire(&LockName::Engine)
			.expect("engine lock");
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (0, true));
		assert!(record_path(&p.new, ENGINE).is_file());
		drop(job);
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (1, false));
	}

	#[test]
	fn data_dir_a_marker_that_cannot_be_used_resets_nothing_and_stays_pending() {
		let digest = hex_lower(&Sha256::digest(RECORD_TEXT.as_bytes()));
		let limit = usize::try_from(MAX_FILE_BYTES).expect("limit");
		let mut markers = vec![
			String::new(),
			"{ not json".to_owned(),
			"[]".to_owned(),
			format!("{{\"{ENGINE}\":1}}"),
			format!("{{\"{ENGINE}\":\"{digest}\"}}{}", " ".repeat(limit)),
		];
		// Each name leads to a record with the listed content, also outside `engine/`.
		for name in [
			"../engine/955a12562134",
			"..",
			"",
			".",
			"955a12562134/",
			"a/b",
		] {
			markers.push(format!(
				"{{\"{ENGINE}\":\"{digest}\",\"{name}\":\"{digest}\"}}"
			));
		}
		for marker in markers {
			let p = parent();
			put_engine(&p.new, ENGINE, Some(RECORD_TEXT));
			write(&p.new.join(MARKER_NAME), &marker);
			let before = tree(&p.new);
			let resolved = migrate(&default_location(&p.new));
			let shown: String = marker.chars().take(90).collect();
			assert_eq!(engines_of(&resolved.migration), (0, true), "{shown}");
			assert_eq!(tree(&p.new), before, "no guess is made: {shown}");
		}
	}

	#[test]
	fn data_dir_a_marker_left_by_a_failed_attempt_is_replaced() {
		// The earlier attempt listed another record: an old version prepared the engine since.
		let p = parent();
		put_engine(&p.old, ENGINE, Some(&new_record()));
		let stale = list_engines(&p.old).expect("list");
		write_marker(&p.old.join(MARKER_NAME), &stale).expect("marker");
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(engines_of(&resolved.migration), (1, false));
		assert!(!record_path(&p.new, ENGINE).exists(), "not prepared");
		assert!(!p.new.join(MARKER_NAME).exists());
	}

	#[test]
	fn data_dir_a_marker_that_is_a_link_is_not_followed() {
		let outside = tempfile::tempdir().expect("outside");
		write(&outside.path().join("keep.txt"), "keep");
		let outside_before = tree(outside.path());
		let p = parent();
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		let made = crate::test_links::try_dir_link(outside.path(), &p.old.join(MARKER_NAME));
		if !crate::test_links::link_made_or_skip(made) {
			return;
		}
		let resolved = migrate(&default_location(&p.new));
		assert_eq!(tree(outside.path()), outside_before);
		match resolved.migration {
			// The link itself was replaced, or it could not be and nothing was renamed.
			Migration::Migrated { engines_reset, .. } => assert_eq!(engines_reset, 1),
			other => assert_eq!(other, Migration::Kept(KeptReason::NotWritable)),
		}
	}

	#[test]
	fn data_dir_an_explicit_directory_never_changes_an_engine() {
		let p = parent();
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		put_engine(&p.new, OTHER_ENGINE, Some(RECORD_TEXT));
		let (old_before, new_before) = (tree(&p.old), tree(&p.new));
		for path in [&p.new, &p.old] {
			let explicit = Location {
				path: path.clone(),
				explicit: true,
				warnings: Vec::new(),
			};
			assert_eq!(migrate(&explicit).migration, Migration::NotNeeded);
		}
		assert_eq!((tree(&p.old), tree(&p.new)), (old_before, new_before));
	}

	#[test]
	fn data_dir_a_leftover_old_directory_changes_no_engine_in_either_directory() {
		let p = parent();
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		put_engine(&p.new, OTHER_ENGINE, Some(RECORD_TEXT));
		let (old_before, new_before) = (tree(&p.old), tree(&p.new));
		assert_eq!(
			migrate(&default_location(&p.new)).migration,
			Migration::LegacyLeftover
		);
		assert_eq!((tree(&p.old), tree(&p.new)), (old_before, new_before));
	}

	#[test]
	fn data_dir_a_kept_old_directory_changes_no_engine() {
		let p = parent();
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		let before = tree(&p.old);
		// A file held open (Windows) or a read-only parent (Unix) refuses the rename.
		#[cfg(windows)]
		let _guard = {
			use std::os::windows::fs::OpenOptionsExt;
			fs::OpenOptions::new()
				.read(true)
				.share_mode(1)
				.open(p.old.join("engine").join(ENGINE).join("tools/clang.exe"))
				.expect("hold a file open")
		};
		#[cfg(unix)]
		let _restore = {
			use std::os::unix::fs::PermissionsExt;
			struct Restore(PathBuf);
			impl Drop for Restore {
				fn drop(&mut self) {
					let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
				}
			}
			let parent_dir = p.old.parent().expect("parent").to_path_buf();
			fs::set_permissions(&parent_dir, fs::Permissions::from_mode(0o555)).expect("lock");
			Restore(parent_dir)
		};
		let resolved = migrate(&default_location(&p.new));
		assert!(
			matches!(resolved.migration, Migration::Kept(_)),
			"{:?}",
			resolved.migration
		);
		assert_eq!(resolved.path, p.old);
		assert_eq!(tree(&p.old), before);
	}

	#[test]
	fn data_dir_the_notice_says_to_prepare_again_only_when_an_engine_was_reset() {
		let reset = Migration::Migrated {
			paths_rewritten: 0,
			paths_pending: false,
			engines_reset: 2,
			engines_pending: false,
		};
		let text = reset.notice().expect("a notice");
		assert!(text.contains("engine prepare"), "{text}");
		assert!(text.contains("built before"), "{text}");
		assert!(
			text.contains("nothing was copied or deleted"),
			"still true: a record is set aside"
		);
		let plain = migrated(0, false).notice().expect("a notice");
		assert_eq!(
			plain,
			"the data directory was renamed to reforgeon (nothing was copied or deleted)"
		);
		let pending_paths = migrated(0, true).notice().expect("a notice");
		assert!(
			pending_paths.contains("stored paths could not be updated"),
			"{pending_paths}"
		);
		assert!(!pending_paths.contains("engine"), "{pending_paths}");
		let pending_engine = Migration::Migrated {
			paths_rewritten: 0,
			paths_pending: false,
			engines_reset: 0,
			engines_pending: true,
		}
		.notice()
		.expect("a notice");
		assert!(
			pending_engine.contains("engine could not be marked as not prepared"),
			"{pending_engine}"
		);
		assert!(
			pending_engine.contains("tried again at the next start"),
			"{pending_engine}"
		);
		let both = Migration::Migrated {
			paths_rewritten: 1,
			paths_pending: true,
			engines_reset: 1,
			engines_pending: true,
		}
		.notice()
		.expect("a notice");
		assert!(
			both.contains("engine prepare")
				&& both.contains("stored paths")
				&& both.contains("could not be marked")
		);
		for text in [&text, &plain, &pending_paths, &pending_engine, &both] {
			assert!(
				!text.contains('/') && !text.contains('\\'),
				"no path in {text}"
			);
		}
	}

	#[test]
	fn data_dir_the_notice_of_a_real_migration_with_an_engine_holds_no_path() {
		let p = parent();
		put_engine(&p.old, ENGINE, Some(RECORD_TEXT));
		let text = migrate(&default_location(&p.new))
			.migration
			.notice()
			.expect("a notice");
		assert!(text.contains("engine prepare"), "{text}");
		assert!(
			!text.contains(&*p.new.to_string_lossy()) && !text.contains(&*p.old.to_string_lossy())
		);
	}

	#[test]
	fn rebase_follows_components_not_text_prefixes() {
		let old = Path::new("/base/ps2-reforge");
		let new = Path::new("/base/reforgeon");
		assert_eq!(
			rebase("/base/ps2-reforge/engine/x", old, new).map(PathBuf::from),
			Some(PathBuf::from("/base/reforgeon/engine/x"))
		);
		assert_eq!(rebase("/base/ps2-reforge-other/x", old, new), None);
		assert_eq!(rebase("/elsewhere/x", old, new), None);
		assert_eq!(rebase("/base", old, new), None);
	}

	/// Files that cannot be looked at are not missing: the step must stay open, or the marker is
	/// removed and the stored paths keep the old name for good (BUG-016).
	#[cfg(unix)]
	#[test]
	fn data_dir_stored_files_that_cannot_be_looked_at_leave_the_rewrite_open() {
		use std::os::unix::fs::PermissionsExt;
		let dir = tempfile::tempdir().expect("tempdir");
		let (old, new) = (dir.path().join("old"), dir.path().join("new"));
		let layout = DataDirLayout::new(&new);
		layout.ensure_dirs().expect("layout");
		let mode = |m| fs::set_permissions(&new, fs::Permissions::from_mode(m)).expect("chmod");
		assert!(
			rewrite_stored_paths(&new, &old).complete,
			"both are missing"
		);
		mode(0o000);
		// Root ignores the mode: the failure cannot be made then.
		let blocked = fs::symlink_metadata(layout.config_path())
			.is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied);
		let settings = rewrite_settings(&layout, &new, &old);
		let library = rewrite_library(&layout, &new, &old);
		mode(0o700);
		if blocked {
			assert_eq!((settings, library), (Err(()), Err(())));
		}
	}
}
