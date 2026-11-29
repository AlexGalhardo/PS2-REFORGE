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

/// Creates the extension directory and returns it. Each missing folder is made on its own,
/// under the confined root, with mode 0700 on Unix (the core's rule for its own folders; on
/// Windows the folder inherits the parent's permissions). Every folder on the way, existing or
/// new, must be a real folder (no link, junction or file), checked before and after it is made.
/// A folder that already exists keeps its permissions. A missing data root is made first, the
/// way the core makes it.
///
/// What this does not cover: between the check of a folder and the creation of its child, a
/// concurrent writer could swap the folder for a link, and std has no call that creates a
/// folder relative to an open one. Two programs that make the same folder at the same time are
/// fine: `AlreadyExists` counts only when the check then finds a real folder.
///
/// # Errors
/// `RF-GH-007` when a folder cannot be made or one on the way is not a real folder.
pub fn ensure_ext_dir(layout: &DataDirLayout, game: &GameId) -> Result<PathBuf, GhError> {
	let dir = ext_dir(layout, game)?;
	let root = layout.root();
	if !root.exists() {
		let mut builder = fs::DirBuilder::new();
		builder.recursive(true);
		private_mode(&mut builder);
		builder
			.create(root)
			.map_err(|_| io_error("cannot create the data directory"))?;
	}
	let relative = dir
		.strip_prefix(root)
		.map_err(|_| io_error("the extension directory is not inside the data directory"))?;
	let mut current = root.to_path_buf();
	for part in relative.components() {
		current.push(part);
		make_checked_dir(&current)?;
	}
	// The directory now exists, so the confinement can see any link the creation crossed.
	ext_dir(layout, game)
}

#[cfg(unix)]
fn private_mode(builder: &mut fs::DirBuilder) {
	use std::os::unix::fs::DirBuilderExt;
	builder.mode(0o700);
}

#[cfg(not(unix))]
fn private_mode(_builder: &mut fs::DirBuilder) {}

/// Whether `path` is a real folder: `Ok(false)` when absent, an error for a link, a junction,
/// a file or anything else.
fn is_real_dir(path: &Path) -> Result<bool, GhError> {
	match fs::symlink_metadata(path) {
		Ok(meta) if meta.is_dir() && !crate::pack::is_link(&meta) => Ok(true),
		Ok(_) => Err(io_error("a folder on the way is not a real folder")),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
		Err(_) => Err(io_error("cannot inspect a folder on the way")),
	}
}

/// Makes one folder when it is missing: checked before, made without creating parents, and
/// checked again.
fn make_checked_dir(path: &Path) -> Result<(), GhError> {
	if is_real_dir(path)? {
		return Ok(());
	}
	let mut builder = fs::DirBuilder::new();
	private_mode(&mut builder);
	match builder.create(path) {
		Ok(()) => {}
		Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
		Err(_) => return Err(io_error("cannot create the extension directory")),
	}
	if is_real_dir(path)? {
		Ok(())
	} else {
		Err(io_error("a folder vanished while it was being made"))
	}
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
