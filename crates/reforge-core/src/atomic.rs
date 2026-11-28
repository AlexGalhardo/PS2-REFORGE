//! Crash-safe file replacement.
//!
//! Protocol: write a temporary file next to the target (exclusive creation, flush,
//! `sync_all`), keep the previous generation as `<name>.bak`, rename the temporary file
//! over the target, then sync the directory on Unix. A crash at any point leaves either the
//! old or the new content in place, never a partial file.
//!
//! On Windows the directory cannot be flushed through safe APIs; the window between the
//! rename and the metadata reaching the disk stays open there (documented residual risk).

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use crate::error::{CoreError, ErrorCode};

/// Marker inside the name of a temporary file: `.<name>.tmp-<pid>-<n>`.
const TEMP_MARKER: &str = ".tmp-";

/// Temporary files older than this are removed by [`cleanup_stale_temps`].
pub const STALE_TEMP_AGE: Duration = Duration::from_secs(60);

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The file operations the writer needs, so tests can inject faults between them.
pub trait FileOps {
	/// Creates `path` exclusively, writes `bytes`, flushes and syncs the file.
	///
	/// # Errors
	/// Any I/O error, including `AlreadyExists` when `path` exists.
	fn create_and_write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
	/// Renames `from` over `to`, replacing it.
	///
	/// # Errors
	/// Any I/O error.
	fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
	/// Reads a whole file.
	///
	/// # Errors
	/// Any I/O error.
	fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
	/// Removes a file.
	///
	/// # Errors
	/// Any I/O error.
	fn remove_file(&self, path: &Path) -> io::Result<()>;
	/// Flushes a directory entry change to disk where the platform allows it.
	///
	/// # Errors
	/// Any I/O error.
	fn sync_dir(&self, dir: &Path) -> io::Result<()>;
}

/// The operations on the real file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealFileOps;

impl FileOps for RealFileOps {
	fn create_and_write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
		let mut options = fs::OpenOptions::new();
		options.write(true).create_new(true);
		#[cfg(unix)]
		{
			use std::os::unix::fs::OpenOptionsExt;
			options.mode(0o600);
		}
		let mut file = options.open(path)?;
		file.write_all(bytes)?;
		file.flush()?;
		file.sync_all()
	}

	fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
		fs::rename(from, to)
	}

	fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
		fs::read(path)
	}

	fn remove_file(&self, path: &Path) -> io::Result<()> {
		fs::remove_file(path)
	}

	#[cfg(unix)]
	fn sync_dir(&self, dir: &Path) -> io::Result<()> {
		fs::File::open(dir)?.sync_all()
	}

	#[cfg(not(unix))]
	fn sync_dir(&self, _dir: &Path) -> io::Result<()> {
		Ok(())
	}
}

fn sibling(path: &Path, name: &str) -> PathBuf {
	path.with_file_name(name)
}

fn file_name(path: &Path) -> Option<String> {
	path.file_name().map(|n| n.to_string_lossy().into_owned())
}

fn temp_path(path: &Path, name: &str) -> PathBuf {
	let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
	sibling(
		path,
		&format!(".{name}{TEMP_MARKER}{}-{n}", std::process::id()),
	)
}

fn failure(step: &str, err: &io::Error) -> CoreError {
	CoreError::storage(
		ErrorCode::IO_ATOMIC_WRITE,
		format!("atomic write failed at {step}: {}", err.kind()),
	)
}

/// Writes `data` to `path` so that readers see the old or the new content, never a mix.
///
/// # Errors
/// `RF-IO-005` when any step fails. On failure the target still holds its previous content
/// (or the new content, if the failure came after the rename).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
	write_atomic_with(&RealFileOps, path, bytes)
}

/// [`write_atomic`] over a chosen [`FileOps`].
///
/// # Errors
/// `RF-IO-005` when any step fails.
pub fn write_atomic_with(ops: &dyn FileOps, path: &Path, bytes: &[u8]) -> Result<(), CoreError> {
	let name = file_name(path).ok_or_else(|| {
		CoreError::storage(
			ErrorCode::IO_ATOMIC_WRITE,
			"atomic write failed: target has no file name",
		)
	})?;
	let dir = path
		.parent()
		.filter(|p| !p.as_os_str().is_empty())
		.unwrap_or_else(|| Path::new("."));

	replace(ops, path, &name, bytes, true)?;
	ops.sync_dir(dir).map_err(|e| failure("directory sync", &e))
}

/// Temp file, optional backup of the previous generation, rename.
fn replace(
	ops: &dyn FileOps,
	path: &Path,
	name: &str,
	bytes: &[u8],
	keep_backup: bool,
) -> Result<(), CoreError> {
	let temp = temp_path(path, name);
	if let Err(e) = ops.create_and_write(&temp, bytes) {
		// Best effort: the failure may have left a partial temporary file behind.
		let _ = ops.remove_file(&temp);
		return Err(failure("temporary file", &e));
	}
	if keep_backup && let Ok(previous) = ops.read(path) {
		let backup = sibling(path, &format!("{name}.bak"));
		let backup_name = format!("{name}.bak");
		if let Err(e) = replace(ops, &backup, &backup_name, &previous, false) {
			let _ = ops.remove_file(&temp);
			return Err(e);
		}
	}
	if let Err(e) = ops.rename(&temp, path) {
		let _ = ops.remove_file(&temp);
		return Err(failure("rename", &e));
	}
	Ok(())
}

/// Removes temporary files of the writer older than [`STALE_TEMP_AGE`] under `root`.
///
/// Symbolic links are neither followed nor removed. Returns how many files were removed.
///
/// # Errors
/// `RF-IO-001` family when a directory cannot be read.
pub fn cleanup_stale_temps(root: &Path) -> Result<usize, CoreError> {
	cleanup_stale_temps_older_than(root, STALE_TEMP_AGE)
}

pub(crate) fn cleanup_stale_temps_older_than(
	root: &Path,
	age: Duration,
) -> Result<usize, CoreError> {
	let removed = scan_stale_temps(root, age)?
		.into_iter()
		.filter(|p| fs::remove_file(p).is_ok())
		.count();
	Ok(removed)
}

/// Lists temporary files of the writer older than `age` under `root`, without removing them.
pub(crate) fn scan_stale_temps(root: &Path, age: Duration) -> Result<Vec<PathBuf>, CoreError> {
	let now = SystemTime::now();
	let mut found = Vec::new();
	let mut pending = vec![root.to_path_buf()];
	while let Some(dir) = pending.pop() {
		let entries = match fs::read_dir(&dir) {
			Ok(e) => e,
			Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
			Err(e) => return Err(CoreError::from_io(&e, "scan for temporary files")),
		};
		for entry in entries.flatten() {
			let Ok(kind) = entry.file_type() else {
				continue;
			};
			let path = entry.path();
			if kind.is_dir() {
				pending.push(path);
			} else if kind.is_file() && is_temp_name(&entry.file_name()) {
				let old = entry
					.metadata()
					.and_then(|m| m.modified())
					.ok()
					.and_then(|m| now.duration_since(m).ok())
					.is_some_and(|d| d > age);
				if old {
					found.push(path);
				}
			}
		}
	}
	Ok(found)
}

fn is_temp_name(name: &OsString) -> bool {
	let name = name.to_string_lossy();
	name.starts_with('.') && name.contains(TEMP_MARKER)
}

#[cfg(test)]
pub(crate) mod fault {
	use std::cell::Cell;

	use super::*;

	/// Where the injected failure strikes.
	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
	pub enum Fault {
		BeforeCreate,
		/// The temporary file is written fully, then the call reports failure.
		AfterWrite,
		/// The temporary file is left half written, then the call reports failure.
		MidWrite,
		BeforeRename,
		/// The rename happens, then the call reports failure.
		AfterRename,
	}

	/// Real file operations that fail once at the chosen point. Rename faults strike only the
	/// rename onto the target, not the one that stores the backup.
	pub struct FaultOps {
		pub fault: Fault,
		tripped: Cell<bool>,
	}

	impl FaultOps {
		pub fn new(fault: Fault) -> Self {
			Self {
				fault,
				tripped: Cell::new(false),
			}
		}

		fn trip(&self, at: Fault) -> bool {
			let hit = self.fault == at && !self.tripped.get();
			if hit {
				self.tripped.set(true);
			}
			hit
		}
	}

	fn injected() -> io::Error {
		io::Error::other("injected fault")
	}

	impl FileOps for FaultOps {
		fn create_and_write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
			if self.trip(Fault::BeforeCreate) {
				return Err(injected());
			}
			if self.trip(Fault::MidWrite) {
				fs::write(path, &bytes[..bytes.len() / 2])?;
				return Err(injected());
			}
			RealFileOps.create_and_write(path, bytes)?;
			if self.trip(Fault::AfterWrite) {
				return Err(injected());
			}
			Ok(())
		}

		fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
			let is_backup = to.extension().is_some_and(|e| e == "bak");
			if !is_backup && self.trip(Fault::BeforeRename) {
				return Err(injected());
			}
			RealFileOps.rename(from, to)?;
			if !is_backup && self.trip(Fault::AfterRename) {
				return Err(injected());
			}
			Ok(())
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
}

#[cfg(test)]
mod tests {
	use super::fault::{Fault, FaultOps};
	use super::*;
	use crate::HasErrorCode;

	const OLD: &[u8] = b"old content, long enough to be cut in half";
	const NEW: &[u8] = b"new content that differs and is also long enough";

	fn target() -> (tempfile::TempDir, PathBuf) {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("library.json");
		(dir, path)
	}

	fn names(dir: &Path) -> Vec<String> {
		let mut v: Vec<String> = fs::read_dir(dir)
			.expect("read_dir")
			.map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
			.collect();
		v.sort();
		v
	}

	#[test]
	fn first_write_creates_the_file_without_a_backup() {
		let (dir, path) = target();
		write_atomic(&path, NEW).expect("write");
		assert_eq!(fs::read(&path).expect("read"), NEW);
		assert_eq!(names(dir.path()), ["library.json"]);
	}

	#[test]
	fn second_write_keeps_the_previous_generation() {
		let (dir, path) = target();
		write_atomic(&path, OLD).expect("write");
		write_atomic(&path, NEW).expect("write");
		assert_eq!(fs::read(&path).expect("read"), NEW);
		assert_eq!(
			fs::read(dir.path().join("library.json.bak")).expect("bak"),
			OLD
		);
		assert_eq!(names(dir.path()), ["library.json", "library.json.bak"]);
	}

	#[test]
	fn every_fault_leaves_old_or_new_never_partial() {
		for (fault, expect_new) in [
			(Fault::BeforeCreate, false),
			(Fault::MidWrite, false),
			(Fault::AfterWrite, false),
			(Fault::BeforeRename, false),
			(Fault::AfterRename, true),
		] {
			let (dir, path) = target();
			write_atomic(&path, OLD).expect("seed");
			let err = write_atomic_with(&FaultOps::new(fault), &path, NEW)
				.expect_err("fault must surface");
			assert_eq!(err.code(), Some("RF-IO-005"), "{fault:?}");
			let content = fs::read(&path).expect("target readable");
			assert_eq!(content == NEW, expect_new, "{fault:?}");
			assert!(
				content == OLD || content == NEW,
				"{fault:?}: partial content"
			);
			let leftovers: Vec<String> = names(dir.path())
				.into_iter()
				.filter(|n| n.contains(TEMP_MARKER))
				.collect();
			assert!(leftovers.is_empty(), "{fault:?}: {leftovers:?}");
		}
	}

	#[test]
	fn fault_on_the_first_write_leaves_no_target() {
		for fault in [
			Fault::BeforeCreate,
			Fault::MidWrite,
			Fault::AfterWrite,
			Fault::BeforeRename,
		] {
			let (dir, path) = target();
			assert!(write_atomic_with(&FaultOps::new(fault), &path, NEW).is_err());
			assert!(!path.exists(), "{fault:?}");
			assert!(names(dir.path()).is_empty(), "{fault:?}");
		}
	}

	#[test]
	fn a_missing_directory_gives_rf_io_005() {
		let (dir, _) = target();
		let path = dir.path().join("missing").join("f.json");
		let err = write_atomic(&path, NEW).expect_err("no directory");
		assert_eq!(err.code(), Some("RF-IO-005"));
	}

	#[test]
	fn a_path_without_a_file_name_is_refused() {
		let err = write_atomic(Path::new(".."), NEW).expect_err("no file name");
		assert_eq!(err.code(), Some("RF-IO-005"));
	}

	#[test]
	fn stale_temp_files_are_removed_and_fresh_ones_kept() {
		let (dir, _) = target();
		let sub = dir.path().join("games");
		fs::create_dir(&sub).expect("mkdir");
		let stale = sub.join(".identity.json.tmp-1-1");
		let fresh = sub.join(".identity.json.tmp-1-2");
		let user = sub.join("identity.json");
		for p in [&stale, &fresh, &user] {
			fs::write(p, b"x").expect("write");
		}
		let two_minutes_ago = SystemTime::now() - Duration::from_secs(120);
		fs::File::options()
			.write(true)
			.open(&stale)
			.expect("open")
			.set_modified(two_minutes_ago)
			.expect("set mtime");
		assert_eq!(cleanup_stale_temps(dir.path()).expect("cleanup"), 1);
		assert!(!stale.exists());
		assert!(fresh.exists());
		assert!(user.exists());
	}

	#[test]
	fn cleanup_of_a_missing_directory_is_not_an_error() {
		let (dir, _) = target();
		assert_eq!(
			cleanup_stale_temps(&dir.path().join("none")).expect("ok"),
			0
		);
	}
}
