//! The per-game directory of the extension and its writer lock (EPIC-020 D-5).
//!
//! `games/<GameId>/extensions/gh3/` under the data directory, reached through the core's
//! confinement. One writer at a time takes an operating-system lock on a fixed file, so a
//! process that is killed never leaves a marker that blocks the next writer.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use reforgeon_core::{DataDirLayout, GameId};

use crate::error::{GhCode, GhError};

/// File name of the writer lock inside the extension directory.
const LOCK_FILE: &str = "writer.lock";
/// How long a writer waits for another one.
const LOCK_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);

/// Largest stored file of the extension that this module reads.
pub const MAX_STORED_BYTES: u64 = 8 * 1024 * 1024;

fn io_error(what: &str) -> GhError {
	GhError::new(GhCode::InvalidValue, format!("storage error: {what}"))
}

/// The confined directory of the extension for `game`; nothing is created.
///
/// # Errors
/// `RF-GH-007` when the path would leave the data directory or cross a link.
pub fn ext_dir(layout: &DataDirLayout, game: &GameId) -> Result<PathBuf, GhError> {
	let wanted = layout.game_dir(game).join("extensions").join("gh3");
	layout
		.confine(&wanted)
		.map_err(|_| io_error("the extension directory is not inside the data directory"))
}

/// Creates the extension directory (and its parents) and returns it.
///
/// # Errors
/// `RF-GH-007` when the directory cannot be made.
pub fn ensure_ext_dir(layout: &DataDirLayout, game: &GameId) -> Result<PathBuf, GhError> {
	let dir = ext_dir(layout, game)?;
	fs::create_dir_all(&dir).map_err(|_| io_error("cannot create the extension directory"))?;
	// The directory now exists, so the confinement can see any link the creation crossed.
	ext_dir(layout, game)
}

/// Reads `path` when it is a regular file of at most `cap` bytes. `Ok(None)` when absent.
///
/// # Errors
/// `RF-GH-007` for a link, a non-regular file, a file over `cap` or a read failure.
pub fn read_regular(path: &Path, cap: u64) -> Result<Option<Vec<u8>>, GhError> {
	let meta = match fs::symlink_metadata(path) {
		Ok(m) => m,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
		Err(_) => return Err(io_error("cannot inspect a stored file")),
	};
	if meta.file_type().is_symlink() || !meta.is_file() {
		return Err(io_error("a stored file is not a regular file"));
	}
	if meta.len() > cap {
		return Err(io_error("a stored file is too large"));
	}
	let file = File::open(path).map_err(|_| io_error("cannot open a stored file"))?;
	let opened = file
		.metadata()
		.map_err(|_| io_error("cannot inspect a stored file"))?;
	if !opened.is_file() {
		return Err(io_error("a stored file is not a regular file"));
	}
	let mut bytes = Vec::new();
	file.take(cap + 1)
		.read_to_end(&mut bytes)
		.map_err(|_| io_error("cannot read a stored file"))?;
	if bytes.len() as u64 > cap {
		return Err(io_error("a stored file is too large"));
	}
	Ok(Some(bytes))
}

/// The writer lock of one game's extension directory; released on drop.
#[derive(Debug)]
pub struct ExtLock {
	file: File,
}

impl ExtLock {
	/// Takes the lock, waiting up to a few seconds for another writer.
	///
	/// # Errors
	/// `RF-GH-007` when the lock file is a link, cannot be opened, or stays held.
	pub fn acquire(dir: &Path) -> Result<Self, GhError> {
		let path = dir.join(LOCK_FILE);
		if let Ok(meta) = fs::symlink_metadata(&path)
			&& (meta.file_type().is_symlink() || !meta.is_file())
		{
			return Err(io_error("the lock file is not a regular file"));
		}
		let file = OpenOptions::new()
			.create(true)
			.truncate(false)
			.write(true)
			.open(&path)
			.map_err(|_| io_error("cannot open the lock file"))?;
		let started = Instant::now();
		loop {
			match file.try_lock() {
				Ok(()) => return Ok(Self { file }),
				Err(TryLockError::WouldBlock) => {
					if started.elapsed() >= LOCK_TIMEOUT {
						return Err(io_error("another writer holds the lock"));
					}
					thread::sleep(POLL);
				}
				Err(TryLockError::Error(_)) => return Err(io_error("cannot lock the lock file")),
			}
		}
	}
}

impl Drop for ExtLock {
	fn drop(&mut self) {
		// Closing the handle releases the lock too; an explicit unlock failing changes nothing.
		let _ = self.file.unlock();
	}
}
