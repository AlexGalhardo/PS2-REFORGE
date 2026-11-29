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
//! 2. create a small marker file inside the old directory (so a crash can be resumed);
//! 3. rename the old directory to the new name, which is one atomic step because both share a
//!    parent. Nothing is copied and nothing is deleted. If the rename fails the old directory
//!    keeps being used and the reason is reported;
//! 4. rewrite the absolute paths that the stored files keep and that point into the old
//!    directory (`image_path` of the library, `paths.library_dirs` of the settings), each with
//!    the atomic writer, then remove the marker. A crash before the marker is removed is
//!    finished by the next start.
//!
//! If both directories exist the new one is used and the old one is only reported (`doctor`).
//! The caller shows [`Migration`] to the user; the fixed sentences never repeat a path.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::atomic::write_atomic;
use crate::env_fallback;
use crate::layout::DataDirLayout;
use crate::library::LibraryStore;
use crate::locks::{LockManager, LockName};

/// Name of the data directory.
pub const DIR_NAME: &str = "reforgeon";
/// Name the directory had before ADR-0019; kept only to find and report it.
pub const LEGACY_DIR_NAME: &str = "ps2-reforge";
/// Name of the marker file that makes a half-finished migration resumable.
const MARKER_NAME: &str = ".reforgeon-migration";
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
			Self::Migrated { paths_pending, .. } => Some(if *paths_pending {
				"the data directory was renamed to reforgeon (nothing was copied or deleted); some stored paths could not be updated yet and are tried again at the next start".to_owned()
			} else {
				"the data directory was renamed to reforgeon (nothing was copied or deleted)"
					.to_owned()
			}),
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
			Self::RenameFailed(_) => "the old data directory could not be renamed",
		}
	}
}

/// The directory to use and what the migration did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
	pub path: PathBuf,
	pub migration: Migration,
	pub warnings: Vec<String>,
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

/// Migrates the old directory when the location is the default one. See the module comment.
#[must_use]
pub fn migrate(location: &Location) -> Resolved {
	let done = |path: PathBuf, migration| Resolved {
		path,
		migration,
		warnings: location.warnings.clone(),
	};
	let new = &location.path;
	let keep_new = |migration| done(new.clone(), migration);
	if location.explicit {
		return keep_new(Migration::NotNeeded);
	}
	let Some(old) = legacy_sibling(new) else {
		return keep_new(Migration::NotNeeded);
	};
	let (old_entry, new_entry) = (probe(&old), probe(new));
	match (new_entry, old_entry) {
		(Entry::Link, Entry::Dir) => done(old, Migration::Kept(KeptReason::TargetIsLink)),
		(Entry::Dir, _) if new.join(MARKER_NAME).is_file() => {
			let outcome = rewrite_stored_paths(new, &old);
			if outcome.complete {
				let _ = fs::remove_file(new.join(MARKER_NAME));
			}
			keep_new(Migration::Migrated {
				paths_rewritten: outcome.rewritten,
				paths_pending: !outcome.complete,
			})
		}
		(Entry::Dir | Entry::Other | Entry::Link, Entry::Dir | Entry::Link | Entry::Other) => {
			keep_new(Migration::LegacyLeftover)
		}
		(Entry::Missing, Entry::Dir) => rename_old_to_new(&old, new, location),
		(Entry::Missing, Entry::Link) => done(old, Migration::Kept(KeptReason::SourceIsLink)),
		(Entry::Missing, Entry::Unreadable) => done(old, Migration::Kept(KeptReason::NotWritable)),
		_ => keep_new(Migration::NotNeeded),
	}
}

fn rename_old_to_new(old: &Path, new: &Path, location: &Location) -> Resolved {
	let kept = |reason| Resolved {
		path: old.to_path_buf(),
		migration: Migration::Kept(reason),
		warnings: location.warnings.clone(),
	};
	let marker = old.join(MARKER_NAME);
	if fs::OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(&marker)
		.is_err()
	{
		// A marker left by an earlier attempt that failed before the rename is harmless; reuse it.
		if !marker.is_file() {
			return lost_race(old, new, location).unwrap_or_else(|| kept(KeptReason::NotWritable));
		}
	}
	if let Err(e) = fs::rename(old, new) {
		let _ = fs::remove_file(&marker);
		return lost_race(old, new, location)
			.unwrap_or_else(|| kept(KeptReason::RenameFailed(e.kind())));
	}
	let outcome = rewrite_stored_paths(new, old);
	if outcome.complete {
		let _ = fs::remove_file(new.join(MARKER_NAME));
	}
	Resolved {
		path: new.to_path_buf(),
		migration: Migration::Migrated {
			paths_rewritten: outcome.rewritten,
			paths_pending: !outcome.complete,
		},
		warnings: location.warnings.clone(),
	}
}

/// Another process (the launcher and the command line may start together) renamed the old
/// directory between the probe and this call: the old name is gone and the new one is there.
/// Using the old name now would make the core create an empty directory under it.
fn lost_race(old: &Path, new: &Path, location: &Location) -> Option<Resolved> {
	(probe(old) == Entry::Missing && probe(new) == Entry::Dir).then(|| Resolved {
		path: new.to_path_buf(),
		migration: Migration::NotNeeded,
		warnings: location.warnings.clone(),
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
	let text = match fs::read_to_string(&path) {
		Ok(text) => text,
		Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
		Err(_) => return Err(()),
	};
	let _lock = LockManager::new(layout)
		.acquire(&LockName::Settings)
		.map_err(|_| ())?;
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
	if !layout.library_path().exists() {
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
		assert_eq!(
			resolved.migration,
			Migration::Migrated {
				paths_rewritten: 0,
				paths_pending: false
			}
		);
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
			let parent_dir = p.old.parent().expect("parent").to_path_buf();
			fs::set_permissions(&parent_dir, fs::Permissions::from_mode(0o555)).expect("lock");
			struct Restore(PathBuf);
			impl Drop for Restore {
				fn drop(&mut self) {
					let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
				}
			}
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
		assert_eq!(
			resolved.migration,
			Migration::Migrated {
				paths_rewritten: 2,
				paths_pending: false
			}
		);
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
		assert_eq!(
			resolved.migration,
			Migration::Migrated {
				paths_rewritten: 0,
				paths_pending: false
			}
		);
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
		assert_eq!(
			resolved.migration,
			Migration::Migrated {
				paths_rewritten: 1,
				paths_pending: false
			}
		);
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
		assert_eq!(
			resolved.migration,
			Migration::Migrated {
				paths_rewritten: 0,
				paths_pending: true
			}
		);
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
}
