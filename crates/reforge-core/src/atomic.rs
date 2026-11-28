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

/// Streaming copy with a staged temporary file (EPIC-010 D-4, D-17).
#[allow(
	dead_code,
	reason = "first used by the saves operations of TASK-155 to TASK-159"
)]
pub(crate) mod copy {
	use std::fs;
	use std::io::{self, Read, Write};
	use std::path::{Path, PathBuf};
	use std::sync::atomic::Ordering;

	use sha2::{Digest, Sha256};

	use super::{FileOps, RealFileOps, TEMP_COUNTER, TEMP_MARKER, failure};
	use crate::error::{CoreError, ErrorCode};
	use crate::patches::hex_lower;

	// ---------------------------------------------------------------------------------------
	// Streaming copy (EPIC-010 D-4, D-17): a staged temporary file, then a commit step.
	// ---------------------------------------------------------------------------------------

	/// Size of the one buffer a streaming copy uses.
	pub(crate) const COPY_CHUNK: usize = 64 * 1024;

	/// A writer that can also be flushed to disk.
	pub(crate) trait SyncWrite: Write {
		/// Flushes the data to disk.
		///
		/// # Errors
		/// Any I/O error.
		fn sync(&mut self) -> io::Result<()>;
	}

	impl SyncWrite for fs::File {
		fn sync(&mut self) -> io::Result<()> {
			self.flush()?;
			self.sync_all()
		}
	}

	/// The operations of a streaming copy, so tests can inject a full disk or a failing or racing
	/// commit.
	pub(crate) trait CopyOps {
		/// Creates the temporary file exclusively (mode 0600 on Unix).
		fn create_temp(&self, path: &Path) -> io::Result<Box<dyn SyncWrite>>;
		/// Renames `from` over `to`, replacing it.
		fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
		/// Creates `to` as a hard link of `from`; fails with `AlreadyExists` when `to` exists.
		fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()>;
		/// Creates `path` exclusively and returns the handle (the fallback of the create-new commit).
		fn create_new(&self, path: &Path) -> io::Result<fs::File>;
		/// Removes a file.
		fn remove_file(&self, path: &Path) -> io::Result<()>;
		/// Flushes a directory entry change where the platform allows it.
		fn sync_dir(&self, dir: &Path) -> io::Result<()>;
	}

	/// The real file system.
	#[derive(Debug, Clone, Copy, Default)]
	pub(crate) struct RealCopyOps;

	fn exclusive_options() -> fs::OpenOptions {
		let mut options = fs::OpenOptions::new();
		options.write(true).create_new(true);
		#[cfg(unix)]
		{
			use std::os::unix::fs::OpenOptionsExt;
			options.mode(0o600);
		}
		options
	}

	impl CopyOps for RealCopyOps {
		fn create_temp(&self, path: &Path) -> io::Result<Box<dyn SyncWrite>> {
			Ok(Box::new(exclusive_options().open(path)?))
		}

		fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
			fs::rename(from, to)
		}

		fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
			fs::hard_link(from, to)
		}

		fn create_new(&self, path: &Path) -> io::Result<fs::File> {
			exclusive_options().open(path)
		}

		fn remove_file(&self, path: &Path) -> io::Result<()> {
			fs::remove_file(path)
		}

		fn sync_dir(&self, dir: &Path) -> io::Result<()> {
			RealFileOps.sync_dir(dir)
		}
	}

	/// How [`commit_staged`] puts the staged file in place.
	#[derive(Debug, Clone, Copy, PartialEq, Eq)]
	pub(crate) enum CommitMode {
		/// Rename over the target, replacing it.
		Replace,
		/// Fail with `RF-SAVE-002` when the target exists, and never replace it.
		CreateNew,
	}

	/// A fully written, synced temporary file waiting for its commit. It is removed on drop
	/// unless it was committed.
	#[derive(Debug)]
	pub(crate) struct Staged {
		temp: PathBuf,
		size: u64,
		sha256: String,
		armed: bool,
	}

	impl Staged {
		/// Bytes written.
		pub(crate) fn size(&self) -> u64 {
			self.size
		}

		/// Lower-case hexadecimal SHA-256 of what was written.
		pub(crate) fn sha256(&self) -> &str {
			&self.sha256
		}

		/// The temporary file, for a check just before the commit.
		pub(crate) fn temp_path(&self) -> &Path {
			&self.temp
		}
	}

	impl Drop for Staged {
		fn drop(&mut self) {
			if self.armed {
				let _ = fs::remove_file(&self.temp);
			}
		}
	}

	fn temp_in(dir: &Path) -> PathBuf {
		let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
		dir.join(format!(".copy{TEMP_MARKER}{}-{n}", std::process::id()))
	}

	fn write_failure(err: &io::Error) -> CoreError {
		if err.kind() == io::ErrorKind::StorageFull {
			CoreError::from_io(err, "write the temporary file")
		} else {
			failure("temporary file", err)
		}
	}

	fn over_the_cap(cap: u64) -> CoreError {
		CoreError::storage(ErrorCode::IO_VALIDATION, "the file is over the size cap")
			.with_detail(format!("more than {cap} bytes"))
	}

	/// Streams `reader` into a new temporary file in `dir`, in chunks of at most 64 KiB, and
	/// hashes it on the way. At most `cap` bytes are accepted: a source that grows is cut off.
	///
	/// # Errors
	/// `RF-IO-007` when the source is longer than `cap`; `RF-IO-003` when the disk is full;
	/// `RF-IO-005` for another write failure; an `RF-IO-*` code when the reader fails. The
	/// temporary file is removed on any failure.
	pub(crate) fn copy_staged(
		reader: &mut dyn Read,
		dir: &Path,
		cap: u64,
	) -> Result<Staged, CoreError> {
		copy_staged_with(&RealCopyOps, reader, dir, cap)
	}

	/// [`copy_staged`] over chosen operations.
	///
	/// # Errors
	/// As [`copy_staged`].
	pub(crate) fn copy_staged_with(
		ops: &dyn CopyOps,
		reader: &mut dyn Read,
		dir: &Path,
		cap: u64,
	) -> Result<Staged, CoreError> {
		// The guard is declared before the writer, so the handle closes before the file is removed.
		let mut staged = Staged {
			temp: temp_in(dir),
			size: 0,
			sha256: String::new(),
			armed: false,
		};
		let mut writer = ops
			.create_temp(&staged.temp)
			.map_err(|e| write_failure(&e))?;
		// Only now is the file ours: when the name was taken, the file there is not removed.
		staged.armed = true;
		let mut hasher = Sha256::new();
		let mut buffer = vec![0_u8; COPY_CHUNK];
		let mut total: u64 = 0;
		loop {
			let read = match reader.read(&mut buffer) {
				Ok(0) => break,
				Ok(n) => n,
				Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
				Err(e) => return Err(CoreError::from_io(&e, "read the source")),
			};
			total = total.saturating_add(read as u64);
			if total > cap {
				return Err(over_the_cap(cap));
			}
			let chunk = &buffer[..read];
			writer.write_all(chunk).map_err(|e| write_failure(&e))?;
			hasher.update(chunk);
		}
		writer.sync().map_err(|e| write_failure(&e))?;
		drop(writer);
		staged.size = total;
		staged.sha256 = hex_lower(&hasher.finalize());
		Ok(staged)
	}

	fn parent_of(target: &Path) -> &Path {
		target
			.parent()
			.filter(|p| !p.as_os_str().is_empty())
			.unwrap_or_else(|| Path::new("."))
	}

	/// Puts a staged file in place at `target`.
	///
	/// # Errors
	/// `RF-SAVE-002` when `mode` is `CreateNew` and `target` exists; `RF-IO-005` when the commit
	/// fails otherwise. On failure the target is unchanged (a `CreateNew` fallback that fails part
	/// way removes the file it created) and the temporary file is removed.
	pub(crate) fn commit_staged(
		staged: Staged,
		target: &Path,
		mode: CommitMode,
	) -> Result<(), CoreError> {
		commit_staged_with(&RealCopyOps, staged, target, mode)
	}

	/// [`commit_staged`] over chosen operations.
	///
	/// # Errors
	/// As [`commit_staged`].
	pub(crate) fn commit_staged_with(
		ops: &dyn CopyOps,
		mut staged: Staged,
		target: &Path,
		mode: CommitMode,
	) -> Result<(), CoreError> {
		match mode {
			CommitMode::Replace => {
				ops.rename(&staged.temp, target)
					.map_err(|e| failure("rename", &e))?;
				staged.armed = false;
			}
			CommitMode::CreateNew => commit_create_new(ops, &mut staged, target)?,
		}
		ops.sync_dir(parent_of(target))
			.map_err(|e| failure("directory sync", &e))
	}

	fn exists_error() -> CoreError {
		CoreError::library(
			ErrorCode::SAVE_EXISTS,
			"the destination already exists and was not replaced",
		)
	}

	fn commit_create_new(
		ops: &dyn CopyOps,
		staged: &mut Staged,
		target: &Path,
	) -> Result<(), CoreError> {
		match ops.hard_link(&staged.temp, target) {
			Ok(()) => {
				// The link is the committed file; the temporary name is no longer needed.
				let _ = ops.remove_file(&staged.temp);
				staged.armed = false;
				Ok(())
			}
			Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(exists_error()),
			Err(e)
				if matches!(
					e.kind(),
					io::ErrorKind::Unsupported
						| io::ErrorKind::InvalidInput
						| io::ErrorKind::PermissionDenied
				) =>
			{
				create_new_by_copy(ops, staged, target)
			}
			Err(e) => Err(failure("link", &e)),
		}
	}

	/// Not atomic (D-17): a crash can leave a partial destination, which the user can recognise
	/// as a short file and delete.
	fn create_new_by_copy(
		ops: &dyn CopyOps,
		staged: &mut Staged,
		target: &Path,
	) -> Result<(), CoreError> {
		let mut handle = match ops.create_new(target) {
			Ok(h) => h,
			Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(exists_error()),
			Err(e) => return Err(failure("create the destination", &e)),
		};
		let copied = fs::File::open(&staged.temp)
			.and_then(|mut source| io::copy(&mut source, &mut handle))
			.and_then(|_| handle.sync());
		drop(handle);
		if let Err(e) = copied {
			// The handle that create_new returned made this file, so removing it is safe.
			let _ = ops.remove_file(target);
			return Err(write_failure(&e));
		}
		let _ = ops.remove_file(&staged.temp);
		staged.armed = false;
		Ok(())
	}

	/// Copies `reader` over `target` atomically: [`copy_staged`] in the target's directory, then
	/// [`commit_staged`] with [`CommitMode::Replace`]. No `.bak` sibling is made. Returns the size
	/// and the SHA-256 of what was written.
	///
	/// # Errors
	/// As [`copy_staged`] and [`commit_staged`]; the target is unchanged on failure.
	pub(crate) fn copy_atomic(
		reader: &mut dyn Read,
		target: &Path,
		cap: u64,
	) -> Result<(u64, String), CoreError> {
		copy_atomic_with(&RealCopyOps, reader, target, cap)
	}

	/// [`copy_atomic`] over chosen operations.
	///
	/// # Errors
	/// As [`copy_atomic`].
	pub(crate) fn copy_atomic_with(
		ops: &dyn CopyOps,
		reader: &mut dyn Read,
		target: &Path,
		cap: u64,
	) -> Result<(u64, String), CoreError> {
		let staged = copy_staged_with(ops, reader, parent_of(target), cap)?;
		let result = (staged.size, staged.sha256.clone());
		commit_staged_with(ops, staged, target, CommitMode::Replace)?;
		Ok(result)
	}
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

	mod copy {
		use std::cell::{Cell, RefCell};
		use std::io::{self, Cursor, Read, Write};

		use super::super::copy::{
			COPY_CHUNK, CommitMode, CopyOps, RealCopyOps, SyncWrite, commit_staged,
			commit_staged_with, copy_atomic, copy_atomic_with, copy_staged, copy_staged_with,
		};
		use super::super::is_temp_name;
		use super::*;

		const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

		fn dir() -> tempfile::TempDir {
			tempfile::tempdir().expect("tempdir")
		}

		fn listing(dir: &Path) -> Vec<String> {
			names(dir)
		}

		/// Real operations with a switch for each failure the tests need.
		#[derive(Default)]
		struct TestOps {
			/// The temporary writer reports a full disk after this many bytes.
			disk_full_after: Option<usize>,
			/// A foreign file takes the temporary name just before it is created.
			temp_taken: bool,
			/// `rename` fails.
			rename_fails: bool,
			/// `hard_link` fails with this kind.
			link_error: Option<io::ErrorKind>,
			/// Created just before `hard_link` or `rename`, as a racing process would.
			race: RefCell<Option<PathBuf>>,
			/// How often `create_new` was called.
			create_new_calls: Cell<u32>,
		}

		struct LimitedWriter {
			inner: fs::File,
			left: usize,
		}

		impl Write for LimitedWriter {
			fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
				if self.left == 0 {
					return Err(io::Error::from(io::ErrorKind::StorageFull));
				}
				let n = buf.len().min(self.left);
				self.left -= n;
				self.inner.write(&buf[..n])
			}

			fn flush(&mut self) -> io::Result<()> {
				self.inner.flush()
			}
		}

		impl SyncWrite for LimitedWriter {
			fn sync(&mut self) -> io::Result<()> {
				self.inner.sync_all()
			}
		}

		impl TestOps {
			fn run_race(&self) {
				if let Some(path) = self.race.borrow_mut().take() {
					fs::write(path, b"the racing file").expect("race file");
				}
			}
		}

		impl CopyOps for TestOps {
			fn create_temp(&self, path: &Path) -> io::Result<Box<dyn SyncWrite>> {
				if self.temp_taken {
					fs::write(path, b"foreign")?;
				}
				match self.disk_full_after {
					Some(left) => {
						let inner = RealCopyOps.create_new(path)?;
						Ok(Box::new(LimitedWriter { inner, left }))
					}
					None => RealCopyOps.create_temp(path),
				}
			}

			fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
				self.run_race();
				if self.rename_fails {
					return Err(io::Error::other("injected rename failure"));
				}
				RealCopyOps.rename(from, to)
			}

			fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
				self.run_race();
				if let Some(kind) = self.link_error {
					return Err(io::Error::from(kind));
				}
				RealCopyOps.hard_link(from, to)
			}

			fn create_new(&self, path: &Path) -> io::Result<fs::File> {
				self.create_new_calls.set(self.create_new_calls.get() + 1);
				RealCopyOps.create_new(path)
			}

			fn remove_file(&self, path: &Path) -> io::Result<()> {
				RealCopyOps.remove_file(path)
			}

			fn sync_dir(&self, dir: &Path) -> io::Result<()> {
				RealCopyOps.sync_dir(dir)
			}
		}

		#[test]
		fn a_foreign_file_with_the_temporary_name_is_never_removed() {
			let dir = dir();
			let ops = TestOps {
				temp_taken: true,
				..TestOps::default()
			};
			let err = copy_staged_with(&ops, &mut Cursor::new(b"abc"), dir.path(), 64)
				.expect_err("the name is taken");
			assert_eq!(err.code(), Some("RF-IO-005"));
			let names = listing(dir.path());
			assert_eq!(names.len(), 1, "the foreign file stays: {names:?}");
			assert_eq!(
				fs::read(dir.path().join(&names[0])).expect("foreign"),
				b"foreign"
			);
		}

		struct Pattern {
			left: u64,
			largest_request: usize,
		}

		impl Read for Pattern {
			fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
				self.largest_request = self.largest_request.max(buf.len());
				let n = usize::try_from(self.left).map_or(buf.len(), |l| l.min(buf.len()));
				for (i, b) in buf[..n].iter_mut().enumerate() {
					*b = u8::try_from(i % 251).unwrap_or(0);
				}
				self.left -= n as u64;
				Ok(n)
			}
		}

		struct FailsAfter {
			good: usize,
		}

		impl Read for FailsAfter {
			fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
				if self.good == 0 {
					return Err(io::Error::other("injected read failure"));
				}
				let n = self.good.min(buf.len()).min(4);
				buf[..n].fill(7);
				self.good -= n;
				Ok(n)
			}
		}

		#[test]
		fn copy_is_byte_exact_with_the_sha256_of_a_known_vector() {
			let d = dir();
			let target = d.path().join("card.ps2");
			let (size, sha) =
				copy_atomic(&mut Cursor::new(b"abc".to_vec()), &target, 1024).expect("copy");
			assert_eq!((size, sha.as_str()), (3, ABC_SHA256));
			assert_eq!(fs::read(&target).expect("read"), b"abc");
			assert_eq!(listing(d.path()), ["card.ps2"], "no .bak and no temp");
		}

		#[test]
		fn copy_replaces_an_existing_file_without_a_backup_sibling() {
			let d = dir();
			let target = d.path().join("card.ps2");
			fs::write(&target, OLD).expect("seed");
			copy_atomic(&mut Cursor::new(NEW.to_vec()), &target, 1024).expect("copy");
			assert_eq!(fs::read(&target).expect("read"), NEW);
			assert_eq!(listing(d.path()), ["card.ps2"]);
		}

		#[test]
		fn copy_of_a_source_over_the_cap_fails_and_changes_nothing() {
			let d = dir();
			let target = d.path().join("card.ps2");
			fs::write(&target, OLD).expect("seed");
			let mut source = Cursor::new(vec![1_u8; 101]);
			let err = copy_atomic(&mut source, &target, 100).expect_err("over the cap");
			assert_eq!(err.code(), Some("RF-IO-007"));
			assert_eq!(fs::read(&target).expect("read"), OLD);
			assert_eq!(listing(d.path()), ["card.ps2"]);
			// Exactly at the cap is fine.
			copy_atomic(&mut Cursor::new(vec![1_u8; 100]), &target, 100).expect("at the cap");
		}

		#[test]
		fn copy_cuts_off_a_source_that_keeps_growing() {
			let d = dir();
			let target = d.path().join("card.ps2");
			let mut endless = Pattern {
				left: u64::MAX,
				largest_request: 0,
			};
			let err = copy_atomic(&mut endless, &target, 3 * COPY_CHUNK as u64).expect_err("cut");
			assert_eq!(err.code(), Some("RF-IO-007"));
			assert!(!target.exists());
			assert_eq!(listing(d.path()), Vec::<String>::new());
		}

		#[test]
		fn copy_with_a_failing_reader_leaves_the_target_and_no_temp() {
			let d = dir();
			let target = d.path().join("card.ps2");
			fs::write(&target, OLD).expect("seed");
			let err =
				copy_atomic(&mut FailsAfter { good: 12 }, &target, 1024).expect_err("read fails");
			assert!(err.code().is_some_and(|c| c.starts_with("RF-IO-")));
			assert_eq!(fs::read(&target).expect("read"), OLD);
			assert_eq!(listing(d.path()), ["card.ps2"]);
		}

		#[test]
		fn copy_of_32_mib_never_asks_the_reader_for_more_than_64_kib() {
			let d = dir();
			let target = d.path().join("big.bin");
			let size = 32 * 1024 * 1024;
			let mut source = Pattern {
				left: size,
				largest_request: 0,
			};
			let (written, sha) = copy_atomic(&mut source, &target, size).expect("copy");
			assert_eq!(written, size);
			assert_eq!(sha.len(), 64);
			assert!(
				source.largest_request <= 64 * 1024,
				"{}",
				source.largest_request
			);
			assert_eq!(fs::metadata(&target).expect("meta").len(), size);
		}

		#[test]
		fn copy_with_a_full_disk_is_rf_io_003_with_no_temp_and_the_target_intact() {
			let d = dir();
			let target = d.path().join("card.ps2");
			fs::write(&target, OLD).expect("seed");
			let ops = TestOps {
				disk_full_after: Some(10),
				..TestOps::default()
			};
			let err = copy_atomic_with(&ops, &mut Cursor::new(vec![9_u8; 100]), &target, 1024)
				.expect_err("disk full");
			assert_eq!(err.code(), Some("RF-IO-003"));
			assert_eq!(fs::read(&target).expect("read"), OLD);
			assert_eq!(listing(d.path()), ["card.ps2"]);
		}

		#[test]
		fn a_failing_commit_leaves_the_target_and_no_temp() {
			let d = dir();
			let target = d.path().join("card.ps2");
			fs::write(&target, OLD).expect("seed");
			let staged =
				copy_staged(&mut Cursor::new(NEW.to_vec()), d.path(), 1024).expect("stage");
			assert_eq!(listing(d.path()).len(), 2, "target and the staged temp");
			let ops = TestOps {
				rename_fails: true,
				..TestOps::default()
			};
			let err = commit_staged_with(&ops, staged, &target, CommitMode::Replace)
				.expect_err("rename fails");
			assert_eq!(err.code(), Some("RF-IO-005"));
			assert_eq!(fs::read(&target).expect("read"), OLD);
			assert_eq!(listing(d.path()), ["card.ps2"]);
		}

		#[test]
		fn a_staged_file_is_removed_when_dropped_uncommitted() {
			let d = dir();
			let staged =
				copy_staged(&mut Cursor::new(b"abc".to_vec()), d.path(), 1024).expect("stage");
			assert_eq!(staged.size(), 3);
			assert_eq!(staged.sha256(), ABC_SHA256);
			assert!(staged.temp_path().exists());
			drop(staged);
			assert_eq!(listing(d.path()), Vec::<String>::new());
		}

		#[test]
		fn create_new_commits_a_missing_destination_and_refuses_an_existing_one() {
			let d = dir();
			let target = d.path().join("out.bin");
			let staged =
				copy_staged(&mut Cursor::new(NEW.to_vec()), d.path(), 1024).expect("stage");
			commit_staged(staged, &target, CommitMode::CreateNew).expect("create");
			assert_eq!(fs::read(&target).expect("read"), NEW);
			assert_eq!(listing(d.path()), ["out.bin"], "the temp name is gone");

			let staged =
				copy_staged(&mut Cursor::new(b"other".to_vec()), d.path(), 1024).expect("stage");
			let err = commit_staged(staged, &target, CommitMode::CreateNew).expect_err("exists");
			assert_eq!(err.code(), Some("RF-SAVE-002"));
			assert_eq!(fs::read(&target).expect("read"), NEW);
			assert_eq!(listing(d.path()), ["out.bin"]);
		}

		#[test]
		fn create_new_does_not_clobber_a_file_created_between_staging_and_commit() {
			let d = dir();
			let target = d.path().join("out.bin");
			let staged =
				copy_staged(&mut Cursor::new(NEW.to_vec()), d.path(), 1024).expect("stage");
			let ops = TestOps {
				race: RefCell::new(Some(target.clone())),
				..TestOps::default()
			};
			let err = commit_staged_with(&ops, staged, &target, CommitMode::CreateNew)
				.expect_err("raced");
			assert_eq!(err.code(), Some("RF-SAVE-002"));
			assert_eq!(fs::read(&target).expect("read"), b"the racing file");
			assert_eq!(
				ops.create_new_calls.get(),
				0,
				"AlreadyExists never falls back"
			);
			assert_eq!(listing(d.path()), ["out.bin"]);
		}

		#[test]
		fn a_refused_hard_link_falls_back_to_a_copy_through_the_created_handle() {
			for kind in [
				io::ErrorKind::Unsupported,
				io::ErrorKind::InvalidInput,
				io::ErrorKind::PermissionDenied,
			] {
				let d = dir();
				let target = d.path().join("out.bin");
				let staged =
					copy_staged(&mut Cursor::new(NEW.to_vec()), d.path(), 1024).expect("stage");
				let ops = TestOps {
					link_error: Some(kind),
					..TestOps::default()
				};
				commit_staged_with(&ops, staged, &target, CommitMode::CreateNew)
					.unwrap_or_else(|e| panic!("{kind:?}: {e}"));
				assert_eq!(ops.create_new_calls.get(), 1, "{kind:?}");
				assert_eq!(fs::read(&target).expect("read"), NEW, "{kind:?}");
				assert_eq!(listing(d.path()), ["out.bin"], "{kind:?}: no temp left");
			}
		}

		#[test]
		fn the_fallback_refuses_a_destination_that_appeared_and_leaves_it_alone() {
			let d = dir();
			let target = d.path().join("out.bin");
			fs::write(&target, b"already here").expect("seed");
			let staged =
				copy_staged(&mut Cursor::new(NEW.to_vec()), d.path(), 1024).expect("stage");
			let ops = TestOps {
				link_error: Some(io::ErrorKind::Unsupported),
				..TestOps::default()
			};
			let err = commit_staged_with(&ops, staged, &target, CommitMode::CreateNew)
				.expect_err("exists");
			assert_eq!(err.code(), Some("RF-SAVE-002"));
			assert_eq!(fs::read(&target).expect("read"), b"already here");
			assert_eq!(listing(d.path()), ["out.bin"]);
		}

		#[test]
		fn a_fallback_copy_that_fails_removes_the_file_it_created() {
			let d = dir();
			let target = d.path().join("out.bin");
			let staged =
				copy_staged(&mut Cursor::new(NEW.to_vec()), d.path(), 1024).expect("stage");
			// The staged source vanishes, so the copy into the new handle fails.
			fs::remove_file(staged.temp_path()).expect("remove the staged file");
			let ops = TestOps {
				link_error: Some(io::ErrorKind::PermissionDenied),
				..TestOps::default()
			};
			let err = commit_staged_with(&ops, staged, &target, CommitMode::CreateNew)
				.expect_err("copy fails");
			assert!(err.code().is_some());
			assert!(!target.exists(), "the created destination is removed");
			assert_eq!(listing(d.path()), Vec::<String>::new());
		}

		#[test]
		fn another_link_failure_is_rf_io_005_without_a_fallback() {
			let d = dir();
			let target = d.path().join("out.bin");
			let staged =
				copy_staged(&mut Cursor::new(NEW.to_vec()), d.path(), 1024).expect("stage");
			let ops = TestOps {
				link_error: Some(io::ErrorKind::Other),
				..TestOps::default()
			};
			let err = commit_staged_with(&ops, staged, &target, CommitMode::CreateNew)
				.expect_err("link fails");
			assert_eq!(err.code(), Some("RF-IO-005"));
			assert_eq!(ops.create_new_calls.get(), 0);
			assert_eq!(listing(d.path()), Vec::<String>::new());
		}

		#[test]
		fn the_staged_name_is_a_temporary_name_that_cleanup_recognises() {
			let d = dir();
			let staged =
				copy_staged(&mut Cursor::new(b"abc".to_vec()), d.path(), 1024).expect("stage");
			let name = staged.temp_path().file_name().expect("name").to_owned();
			assert!(is_temp_name(&name));
			std::thread::sleep(Duration::from_millis(30));
			let found = scan_stale_temps(d.path(), Duration::ZERO).expect("scan");
			assert_eq!(found, [staged.temp_path().to_path_buf()]);
			assert_eq!(
				cleanup_stale_temps_older_than(d.path(), Duration::ZERO).expect("cleanup"),
				1
			);
			assert!(!staged.temp_path().exists());
		}

		#[test]
		fn copy_with_a_source_of_exactly_one_chunk_and_an_empty_source() {
			let d = dir();
			let target = d.path().join("a.bin");
			let (size, _) = copy_atomic(&mut Cursor::new(vec![3_u8; COPY_CHUNK]), &target, 1 << 20)
				.expect("one chunk");
			assert_eq!(size, COPY_CHUNK as u64);
			let (size, _) = copy_atomic(&mut Cursor::new(Vec::new()), &target, 10).expect("empty");
			assert_eq!(size, 0);
			assert_eq!(fs::metadata(&target).expect("meta").len(), 0);
		}

		#[test]
		fn copy_staged_with_real_ops_matches_copy_staged() {
			let d = dir();
			let a = copy_staged(&mut Cursor::new(b"abc".to_vec()), d.path(), 9).expect("a");
			let b = copy_staged_with(&RealCopyOps, &mut Cursor::new(b"abc".to_vec()), d.path(), 9)
				.expect("b");
			assert_eq!(a.sha256(), b.sha256());
			assert_ne!(a.temp_path(), b.temp_path());
		}
	}
}
