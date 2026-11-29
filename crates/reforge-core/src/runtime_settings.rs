//! The effective-settings snapshot the runtime reads at start (EPIC-021, D-3 and D-21).
//!
//! Before each run the core writes `games/<GameId>/runtime-settings.json`: the effective
//! value and source of the keys the in-game menu shows, and a fresh 128-bit token that the
//! runtime must repeat on every event it sends back. The file holds no path and no game
//! content. It is created exclusively with owner-only permissions where the platform has them,
//! never gets a `.bak` generation (a previous token must not stay on disk), and is removed when
//! the run ends and by start-up recovery.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use reforgeon_disc::GameId;
use serde_json::{Map, Value, json};

use crate::core::Core;
use crate::error::CoreError;
use crate::layout::DataDirLayout;
use crate::locks::{LockManager, LockName};
use crate::scan::{is_link, is_same_file};
use crate::settings::{ResolvedValue, SettingsStore, Source, is_menu_key};

/// Schema of the snapshot file.
pub const SNAPSHOT_SCHEMA: u32 = 1;

/// File name inside the game directory.
pub const SNAPSHOT_FILE: &str = reforgeon_engine::SETTINGS_SNAPSHOT_FILE;

/// The one snapshot key outside the menu: the interface language.
const LANGUAGE: &str = "ui.language";

/// Most bytes overwritten in a file that cannot be removed; a snapshot is far smaller. The
/// game can replace the file, so its size is not trusted.
const ZERO_LIMIT: usize = 64 * 1024;

/// Bits of the token.
const TOKEN_BYTES: usize = 16;

/// 80 bits from the random source. Never `ulid::Generator`: it is monotonic, and with a clock
/// at or before 1970 it counts up from zero instead of drawing random bits. The time given
/// here does not affect them.
fn random_80() -> u128 {
	ulid::Ulid::from_datetime(std::time::UNIX_EPOCH).random()
}

/// The per-run secret of the overlay channel: 128 random bits.
///
/// It is never `Display`ed, never serialised by `serde`, and `Debug` prints a placeholder, so
/// that a log line or a report that formats a snapshot cannot carry it. The only ways to read
/// it are [`OverlayToken::hex`], used to write the snapshot file, and [`OverlayToken::matches`].
#[derive(Clone, PartialEq, Eq)]
pub struct OverlayToken([u8; TOKEN_BYTES]);

impl std::fmt::Debug for OverlayToken {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("OverlayToken(<redacted>)")
	}
}

impl OverlayToken {
	/// A new random token.
	///
	/// Random source: the 80 random bits of a ULID, which `ulid` draws from the `rand` crate's
	/// thread generator, a 12-round `ChaCha` generator seeded from the operating system's
	/// random source (it panics when that source fails, it never falls back). Two ULIDs give 160 bits; the timestamps are discarded and 128
	/// random bits kept. No dependency was added for this (`ulid` is already used for job
	/// identifiers).
	#[must_use]
	pub fn generate() -> Self {
		const LOW_48: u128 = (1 << 48) - 1;
		let (high, low) = (random_80(), random_80());
		let bits = (high << 48) | (low & LOW_48);
		Self(bits.to_be_bytes())
	}

	/// A token from 32 lower-case hexadecimal characters; `None` for anything else.
	#[must_use]
	pub fn from_hex(text: &str) -> Option<Self> {
		if text.len() != TOKEN_BYTES * 2 {
			return None;
		}
		let mut bytes = [0_u8; TOKEN_BYTES];
		for (slot, pair) in bytes.iter_mut().zip(text.as_bytes().as_chunks::<2>().0) {
			let digit = |b: u8| match b {
				b'0'..=b'9' => Some(b - b'0'),
				b'a'..=b'f' => Some(b - b'a' + 10),
				_ => None,
			};
			*slot = digit(pair[0])? << 4 | digit(pair[1])?;
		}
		Some(Self(bytes))
	}

	/// The 32 lower-case hexadecimal characters. Only for writing the snapshot file; never log
	/// the result.
	#[must_use]
	pub fn hex(&self) -> String {
		let mut out = String::with_capacity(TOKEN_BYTES * 2);
		for byte in &self.0 {
			// Writing to a `String` cannot fail.
			let _ = write!(out, "{byte:02x}");
		}
		out
	}

	/// True when `candidate` is exactly this token in hexadecimal. The comparison looks at every
	/// byte whatever the first difference is; only the length, which is public, ends it early.
	#[must_use]
	pub fn matches(&self, candidate: &str) -> bool {
		let expected = self.hex();
		let (a, b) = (expected.as_bytes(), candidate.as_bytes());
		if a.len() != b.len() {
			return false;
		}
		a.iter().zip(b).fold(0_u8, |acc, (x, y)| acc | (x ^ y)) == 0
	}
}

/// One value of the snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotValue {
	pub key: String,
	pub value: Value,
	pub source: Source,
}

/// The content of `runtime-settings.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeSnapshot {
	pub schema: u32,
	pub game: GameId,
	pub token: OverlayToken,
	pub values: Vec<SnapshotValue>,
}

impl RuntimeSnapshot {
	/// The snapshot of `values` (resolved settings of the game): only the keys of the menu.
	#[must_use]
	pub fn new(game: GameId, token: OverlayToken, values: &[ResolvedValue]) -> Self {
		let values = values
			.iter()
			.filter(|v| is_menu_key(&v.key) || v.key == LANGUAGE)
			.map(|v| SnapshotValue {
				key: v.key.clone(),
				value: v.value.clone(),
				source: v.source,
			})
			.collect();
		Self {
			schema: SNAPSHOT_SCHEMA,
			game,
			token,
			values,
		}
	}

	/// The file content: one JSON object and a newline, keys in alphabetical order.
	#[must_use]
	pub fn to_json(&self) -> Value {
		let values: Map<String, Value> = self
			.values
			.iter()
			.map(|v| {
				(
					v.key.clone(),
					json!({ "value": v.value, "source": v.source.as_str() }),
				)
			})
			.collect();
		json!({
			"schema": self.schema,
			"game": self.game.as_str(),
			"token": self.token.hex(),
			"values": values,
		})
	}
}

/// Where the snapshot of `game` is.
#[must_use]
pub fn snapshot_path(layout: &DataDirLayout, game: &GameId) -> PathBuf {
	layout.game_dir(game).join(SNAPSHOT_FILE)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Creates `path` through an exclusive temporary file of the writer's own naming (so a stale one
/// is swept by the start-up clean-up) and a rename. Unix: mode `0600` at creation. No backup of
/// a previous generation is kept.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
	let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
	let temp = path.with_file_name(format!(".{SNAPSHOT_FILE}.tmp-{}-{n}", std::process::id()));
	write_through(&temp, path, bytes)
}

fn write_through(temp: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
	let mut options = fs::OpenOptions::new();
	options.write(true).create_new(true);
	#[cfg(unix)]
	{
		use std::os::unix::fs::OpenOptionsExt;
		options.mode(0o600);
	}
	// When the name is taken this fails, and the file there is not ours to remove.
	let mut file = options.open(temp)?;
	let written = file
		.write_all(bytes)
		.and_then(|()| file.flush())
		.and_then(|()| file.sync_all());
	drop(file);
	written
		.and_then(|()| fs::rename(temp, path))
		.inspect_err(|_| {
			let _ = fs::remove_file(temp);
		})
}

/// Overwrites the start of a snapshot that cannot be removed. Best effort, and careful: the
/// game may have put a link or a huge file there, so a link is never followed and at most
/// [`ZERO_LIMIT`] bytes are written.
fn zero_out(path: &Path) {
	let Ok(meta) = fs::symlink_metadata(path) else {
		return;
	};
	if is_link(&meta) || !meta.is_file() {
		return;
	}
	let mut options = fs::OpenOptions::new();
	options.write(true);
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
		options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
	}
	let Ok(mut file) = options.open(path) else {
		return;
	};
	let Ok(opened) = file.metadata() else {
		return;
	};
	if is_link(&opened) || !opened.is_file() || !is_same_file(&meta, &opened) {
		return;
	}
	let len = usize::try_from(opened.len()).map_or(ZERO_LIMIT, |n| n.min(ZERO_LIMIT));
	let _ = file
		.write_all(&vec![0_u8; len])
		.and_then(|()| file.sync_all());
}

/// Removes the file; when removal fails the token is overwritten with zeros first (D-21).
fn remove_file(path: &Path) -> io::Result<()> {
	match fs::remove_file(path) {
		Ok(()) => Ok(()),
		Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
		Err(first) => {
			zero_out(path);
			fs::remove_file(path).or(Err(first))
		}
	}
}

/// Writes the snapshot of `game` with a fresh token; the work of [`Core::write_runtime_snapshot`]
/// for callers that hold the services and no `Core` (the run job).
pub(crate) fn write_snapshot(
	layout: &DataDirLayout,
	settings: &SettingsStore,
	game: &GameId,
) -> Result<(PathBuf, OverlayToken), CoreError> {
	let token = OverlayToken::generate();
	let values = settings.list(Some(game))?;
	let snapshot = RuntimeSnapshot::new(game.clone(), token.clone(), &values);
	let mut bytes = snapshot.to_json().to_string().into_bytes();
	bytes.push(b'\n');
	let path = snapshot_path(layout, game);
	write_private(&path, &bytes).map_err(|e| CoreError::from_io(&e, "write runtime settings"))?;
	Ok((path, token))
}

impl Core {
	/// The snapshot of `game` with the given token, not written.
	///
	/// # Errors
	/// `RF-LIB-001` when the game has no directory; `RF-CFG-*` when a settings file is bad.
	pub fn runtime_snapshot(
		&self,
		game: &GameId,
		token: OverlayToken,
	) -> Result<RuntimeSnapshot, CoreError> {
		let values = self.settings().list(Some(game))?;
		Ok(RuntimeSnapshot::new(game.clone(), token, &values))
	}

	/// Writes `games/<GameId>/runtime-settings.json` with a fresh token and returns its path and
	/// the token. The caller removes the file when the run ends
	/// ([`Core::remove_runtime_snapshot`]).
	///
	/// # Errors
	/// `RF-LIB-001` when the game has no directory; `RF-CFG-*` for a bad settings file;
	/// `RF-IO-*` when the file cannot be written.
	pub fn write_runtime_snapshot(
		&self,
		game: &GameId,
	) -> Result<(PathBuf, OverlayToken), CoreError> {
		write_snapshot(self.layout(), self.settings(), game)
	}

	/// Removes the snapshot of `game`; nothing there is not an error.
	///
	/// # Errors
	/// `RF-IO-*` when the file cannot be removed (its content was overwritten with zeros first).
	pub fn remove_runtime_snapshot(&self, game: &GameId) -> Result<(), CoreError> {
		remove_file(&snapshot_path(self.layout(), game))
			.map_err(|e| CoreError::from_io(&e, "remove runtime settings"))
	}
}

/// Start-up recovery: removes a snapshot a crashed run left behind. A game whose lock is held
/// is running, in this or another process, and keeps its file. Returns how many were removed.
pub(crate) fn remove_orphans(layout: &DataDirLayout) -> usize {
	let Ok(games) = fs::read_dir(layout.games_dir()) else {
		return 0;
	};
	let locks = LockManager::new(layout).with_timeout(std::time::Duration::ZERO);
	let mut removed = 0;
	for dir in games.flatten() {
		let Ok(id) = dir.file_name().to_string_lossy().parse::<GameId>() else {
			continue;
		};
		let path = snapshot_path(layout, &id);
		if fs::symlink_metadata(&path).is_err() {
			continue;
		}
		let Ok(_free) = locks.acquire(&LockName::Game(id)) else {
			continue;
		};
		if remove_file(&path).is_ok() {
			removed += 1;
		}
	}
	removed
}

/// Removes the snapshot when dropped, so that every way out of a run (success, failure,
/// cancellation, a panic) removes it.
pub(crate) struct SnapshotGuard {
	path: PathBuf,
}

impl SnapshotGuard {
	pub(crate) fn new(path: PathBuf) -> Self {
		Self { path }
	}
}

impl Drop for SnapshotGuard {
	fn drop(&mut self) {
		// Best effort: a drop cannot report, and start-up recovery sweeps what is left.
		let _ = remove_file(&self.path);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_foreign_file_with_the_temporary_name_is_never_removed() {
		let dir = tempfile::tempdir().expect("tempdir");
		let temp = dir.path().join("taken.tmp");
		fs::write(&temp, b"foreign").expect("foreign");
		let target = dir.path().join(SNAPSHOT_FILE);
		assert!(write_through(&temp, &target, b"new").is_err());
		assert_eq!(fs::read(&temp).expect("foreign"), b"foreign");
		assert!(!target.exists());
	}

	#[test]
	fn the_token_does_not_depend_on_the_clock() {
		// Why `ulid::Generator` is not used: at or before 1970 it counts up from zero.
		let at_epoch = ulid::Generator::new()
			.generate_from_datetime(std::time::UNIX_EPOCH)
			.expect("no overflow");
		assert_eq!(at_epoch.random(), 1);
		assert_ne!(random_80(), random_80());
	}

	#[test]
	fn zeroing_is_bounded_and_never_follows_a_link() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join(SNAPSHOT_FILE);
		let len = ZERO_LIMIT + 4096;
		fs::write(&path, vec![7_u8; len]).expect("file");
		zero_out(&path);
		let bytes = fs::read(&path).expect("read");
		assert_eq!(bytes.len(), len);
		assert!(bytes[..ZERO_LIMIT].iter().all(|b| *b == 0));
		assert!(bytes[ZERO_LIMIT..].iter().all(|b| *b == 7));

		let victim = dir.path().join("victim");
		fs::write(&victim, b"precious").expect("victim");
		let link = dir.path().join("link");
		#[cfg(windows)]
		let made = std::os::windows::fs::symlink_file(&victim, &link);
		#[cfg(unix)]
		let made = std::os::unix::fs::symlink(&victim, &link);
		if made.is_err() {
			eprintln!("skipped: cannot create a symlink here");
			assert!(std::env::var_os("CI").is_none(), "cannot skip under CI");
			return;
		}
		zero_out(&link);
		assert_eq!(fs::read(&victim).expect("victim"), b"precious");
	}
}
