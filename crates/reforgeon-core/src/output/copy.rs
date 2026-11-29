//! The staged copy of a selection into the chosen folder (EPIC-025 `TASK-474`, plan 6.3).
//!
//! The copy goes to `<folder>/reforgeon-part-<job id>/`, made with `create_dir` on the
//! resolved folder, and its first file is a marker that names the job. When everything is
//! written and checked again, one `rename` puts the staging folder under its final name. Nothing
//! that existed in the chosen folder is opened for writing, renamed, replaced or removed; the
//! only thing removed is the staging folder this job made, and only after it is proven to be
//! that folder. No error, field or debug text holds a path.
//!
//! What this cannot prevent without `unsafe` or a new dependency (the standard library has no
//! handle-based directory API):
//! - A program running as the same user can swap the chosen folder, the staging folder or a
//!   source file for a link between a check and the call that follows it. The checks before the
//!   rename shrink that window and the source files are compared with what was chosen, but they
//!   do not close it. It crosses no privilege boundary.
//! - On Linux and macOS `rename` replaces an existing **empty** folder of the final name that
//!   appeared after the last exact-path check. On Windows it fails instead.
//! - A source file replaced by another with the same size and the same modification time (and,
//!   on Windows, any identity) is not noticed; nor is an in-place rewrite that keeps both.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reforgeon_disc::GameId;

use crate::error::{CoreError, ErrorCode};
use crate::ids::JobId;
use crate::output::select::{EntryKind, FileFacts, Selection, Unsafe, is_link_like};
use crate::output::space::{SpaceEstimate, SpaceProbe, check_space};
use crate::output::target::{OutputTarget, Reason, check_path_length, choose_name, recheck_folder};

/// The first file of a staging folder; it holds the job id.
pub const MARKER_NAME: &str = ".reforgeon-part";
/// The staging folder is this prefix and the job id.
pub const STAGING_PREFIX: &str = "reforgeon-part-";
/// Bytes read and written at a time, and between two checks of the cancel flag.
pub const COPY_CHUNK: usize = 64 * 1024;
/// How often a failed rename is tried again.
pub const RENAME_RETRIES: u32 = 5;
/// How long to wait before each new try.
pub const RENAME_WAIT: Duration = Duration::from_millis(400);

/// Most bytes the marker can hold when it is read back.
const MARKER_READ_MAX: u64 = 128;
/// The fixed sentence for a marker that could not be removed from the finished folder.
const MARKER_LEFT: &str = "the marker file could not be removed from the new folder";

/// A file that is being written.
#[doc(hidden)]
pub trait Sink: Write {
	/// Flushes and syncs the file to disk.
	///
	/// # Errors
	/// Any I/O error.
	fn finish(&mut self) -> io::Result<()>;
}

impl Sink for fs::File {
	fn finish(&mut self) -> io::Result<()> {
		self.flush()?;
		self.sync_all()
	}
}

/// A file that is being read.
#[doc(hidden)]
pub trait Source: Read {
	/// What the open file is right now.
	///
	/// # Errors
	/// Any I/O error.
	fn facts(&self) -> io::Result<FileFacts>;
}

impl Source for fs::File {
	fn facts(&self) -> io::Result<FileFacts> {
		self.metadata().map(|meta| FileFacts::of(&meta))
	}
}

/// The file system calls of an export, so that tests can fail or change any one of them.
#[doc(hidden)]
pub trait ExportOps {
	/// Creates a folder; fails when it exists.
	fn create_dir(&self, path: &Path) -> io::Result<()>;
	/// Creates a file exclusively (`create_new`).
	fn create_file(&self, path: &Path) -> io::Result<Box<dyn Sink>>;
	/// Opens a source file for reading.
	fn open_source(&self, path: &Path) -> io::Result<Box<dyn Source>>;
	/// Renames a folder.
	fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
	/// Removes one file.
	fn remove_file(&self, path: &Path) -> io::Result<()>;
	/// Removes a folder and everything in it, without following links.
	fn remove_tree(&self, path: &Path) -> io::Result<()>;
	/// Waits between two tries of the rename.
	fn pause(&self, how_long: Duration);
}

/// The real file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealOps;

impl ExportOps for RealOps {
	fn create_dir(&self, path: &Path) -> io::Result<()> {
		fs::create_dir(path)
	}

	fn create_file(&self, path: &Path) -> io::Result<Box<dyn Sink>> {
		let file = fs::OpenOptions::new()
			.write(true)
			.create_new(true)
			.open(path)?;
		Ok(Box::new(file))
	}

	fn open_source(&self, path: &Path) -> io::Result<Box<dyn Source>> {
		Ok(Box::new(fs::File::open(path)?))
	}

	fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
		fs::rename(from, to)
	}

	fn remove_file(&self, path: &Path) -> io::Result<()> {
		fs::remove_file(path)
	}

	fn remove_tree(&self, path: &Path) -> io::Result<()> {
		// `remove_dir_all` removes a link inside the tree as a link and never follows it.
		fs::remove_dir_all(path)
	}

	fn pause(&self, how_long: Duration) {
		std::thread::sleep(how_long);
	}
}

/// What an export needs to know. None of it is changed.
#[derive(Clone, Copy)]
pub struct ExportInput<'a> {
	/// Where the new folder goes, from [`crate::output::plan_output`].
	pub target: &'a OutputTarget,
	/// What to copy, from [`crate::output::select`].
	pub selection: &'a Selection,
	/// The game, to pick another number when the name is taken at the last moment.
	pub id: &'a GameId,
	/// The job; it names the staging folder and the marker.
	pub job: &'a JobId,
}

/// A finished export. Its debug text has no path.
#[derive(Clone, PartialEq, Eq)]
pub struct Exported {
	/// The final name, which may be a later number than the planned one.
	pub name: String,
	/// The new folder.
	pub final_dir: PathBuf,
	pub files: u64,
	pub bytes: u64,
	/// Names (never paths) of marked staging folders of earlier jobs found in the chosen folder.
	/// They are only reported; they are safe to delete.
	pub leftovers: Vec<String>,
	/// Fixed sentences about things that went wrong after the folder was complete.
	pub warnings: Vec<&'static str>,
}

impl std::fmt::Debug for Exported {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Exported")
			.field("name", &self.name)
			.field("files", &self.files)
			.field("bytes", &self.bytes)
			.field("leftovers", &self.leftovers.len())
			.finish_non_exhaustive()
	}
}

/// A failed or cancelled export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFailure {
	/// Why; [`CoreError::Cancelled`] for a cancel.
	pub error: CoreError,
	/// The name (not the path) of a staging folder that could not be removed. Nothing else was
	/// left. The plain text tells the user that it is safe to delete.
	pub left_behind: Option<String>,
}

/// [`export_tree_with`] on the real file system.
///
/// # Errors
/// See [`export_tree_with`].
pub fn export_tree(
	input: &ExportInput<'_>,
	probe: &dyn SpaceProbe,
	cancel: &dyn Fn() -> bool,
) -> Result<Exported, ExportFailure> {
	export_tree_with(&RealOps, input, probe, cancel)
}

/// Copies the selection into a staging folder and renames it to its final name.
///
/// The order is: the cancel flag; the resolved folder again; the longest path of the staging
/// folder and of the final folder; the space of the volume for the bytes to copy; then the first
/// write (`create_dir`, the proof that the folder can be written). `cancel` is asked before every
/// entry, before every 64 KiB chunk and before the rename.
///
/// # Errors
/// - [`CoreError::Cancelled`] when `cancel` answers true.
/// - `RF-OUT-002` for a path over the limit; `RF-IO-003` for too little space or a full disk;
///   `RF-IO-002` for a folder that cannot be written or a rename that stays refused.
/// - `RF-OUT-001` with "name taken" after a second collision, "drive cannot hold the files" for
///   a file the drive refuses, "link" for a folder replaced by a link.
/// - `RF-OUT-003` for a source that changed.
pub fn export_tree_with(
	ops: &dyn ExportOps,
	input: &ExportInput<'_>,
	probe: &dyn SpaceProbe,
	cancel: &dyn Fn() -> bool,
) -> Result<Exported, ExportFailure> {
	let plain = |error: CoreError| ExportFailure {
		error,
		left_behind: None,
	};
	if cancel() {
		return Err(plain(CoreError::Cancelled));
	}
	let target = input.target;
	let selection = input.selection;
	recheck_folder(&target.folder).map_err(plain)?;
	let staging_name = format!("{STAGING_PREFIX}{}", input.job);
	let staging = target.folder.join(&staging_name);
	check_path_length(&staging, selection.longest_relative).map_err(plain)?;
	check_path_length(&target.final_dir, selection.longest_relative).map_err(plain)?;
	let estimate = SpaceEstimate {
		first_run: false,
		image_bytes: 0,
		copy_bytes: Some(selection.bytes),
	};
	check_space(probe, &target.folder, &estimate).map_err(plain)?;

	ops.create_dir(&staging).map_err(|e| {
		plain(if e.kind() == io::ErrorKind::AlreadyExists {
			Reason::NameTaken.error()
		} else {
			map_write(&e, "create the staging folder")
		})
	})?;
	// From here on the staging folder is this job's, and every failure removes it.
	let result = fill_and_commit(ops, input, &staging, cancel);
	match result {
		Ok(done) => Ok(done),
		Err((error, committed)) => {
			let left_behind = if committed {
				None
			} else {
				remove_staging(ops, &staging, input.job)
					.err()
					.map(|()| staging_name)
			};
			Err(ExportFailure { error, left_behind })
		}
	}
}

/// The error and whether the rename already happened (then nothing is to be removed).
type Failed = (CoreError, bool);

fn fill_and_commit(
	ops: &dyn ExportOps,
	input: &ExportInput<'_>,
	staging: &Path,
	cancel: &dyn Fn() -> bool,
) -> Result<Exported, Failed> {
	let not_committed = |e: CoreError| (e, false);
	write_marker(ops, staging, input.job).map_err(not_committed)?;
	let mut buffer = vec![0_u8; COPY_CHUNK];
	for entry in &input.selection.entries {
		if cancel() {
			return Err(not_committed(CoreError::Cancelled));
		}
		let destination = staging.join(&entry.rel);
		match &entry.kind {
			EntryKind::Folder => ops
				.create_dir(&destination)
				.map_err(|e| not_committed(map_write(&e, "create a folder of the export")))?,
			EntryKind::File(source) => {
				let from = input.selection.build_dir.join(&entry.rel);
				copy_file(ops, &from, &destination, source, cancel, &mut buffer)
					.map_err(not_committed)?;
			}
		}
	}
	if cancel() {
		return Err(not_committed(CoreError::Cancelled));
	}
	// The checks again, just before the rename (plan 6.3, "Same-user race").
	recheck_folder(&input.target.folder).map_err(not_committed)?;
	check_staging(staging, input.job).map_err(not_committed)?;
	commit(ops, input, staging)
}

/// The marker is the first file of the staging folder.
fn write_marker(ops: &dyn ExportOps, staging: &Path, job: &JobId) -> Result<(), CoreError> {
	let mut file = ops
		.create_file(&staging.join(MARKER_NAME))
		.map_err(|e| map_write(&e, "create the marker"))?;
	file.write_all(job.as_str().as_bytes())
		.and_then(|()| file.finish())
		.map_err(|e| map_write(&e, "write the marker"))
}

fn copy_file(
	ops: &dyn ExportOps,
	from: &Path,
	to: &Path,
	chosen: &crate::output::select::SourceFile,
	cancel: &dyn Fn() -> bool,
	buffer: &mut [u8],
) -> Result<(), CoreError> {
	let changed = || Unsafe::Changed.error();
	let mut source = ops.open_source(from).map_err(|e| match e.kind() {
		io::ErrorKind::NotFound => changed(),
		_ => CoreError::from_io(&e, "open a file of the build"),
	})?;
	let opened = source
		.facts()
		.map_err(|e| CoreError::from_io(&e, "measure a file of the build"))?;
	if opened != chosen.facts {
		return Err(changed());
	}
	let mut sink = ops
		.create_file(to)
		.map_err(|e| map_write(&e, "create a file of the export"))?;
	let size = chosen.size;
	let mut done: u64 = 0;
	loop {
		if cancel() {
			return Err(CoreError::Cancelled);
		}
		// One byte more than expected is asked for, so a file that grew is seen.
		let room = size.saturating_sub(done).saturating_add(1);
		let ask = usize::try_from(room).map_or(buffer.len(), |r| r.min(buffer.len()));
		let read = match source.read(&mut buffer[..ask]) {
			Ok(n) => n,
			Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
			Err(e) => return Err(CoreError::from_io(&e, "read a file of the build")),
		};
		if read == 0 {
			break;
		}
		let read_u64 = u64::try_from(read).unwrap_or(u64::MAX);
		done = done.saturating_add(read_u64);
		if done > size {
			return Err(changed());
		}
		sink.write_all(&buffer[..read])
			.map_err(|e| map_write(&e, "write a file of the export"))?;
	}
	if done != size {
		return Err(changed());
	}
	sink.finish()
		.map_err(|e| map_write(&e, "sync a file of the export"))?;
	let after = source
		.facts()
		.map_err(|e| CoreError::from_io(&e, "measure a file of the build"))?;
	if after != chosen.facts {
		return Err(changed());
	}
	Ok(())
}

/// The staging folder is still a plain folder with this job's marker.
fn check_staging(staging: &Path, job: &JobId) -> Result<(), CoreError> {
	let meta = fs::symlink_metadata(staging).map_err(|e| match e.kind() {
		io::ErrorKind::NotFound => Reason::Missing.error(),
		_ => CoreError::from_io(&e, "look at the staging folder"),
	})?;
	if is_link_like(&meta) {
		return Err(Reason::Link.error());
	}
	if !meta.is_dir() {
		return Err(Reason::NotAFolder.error());
	}
	if !marker_is(staging, job)? {
		return Err(Reason::Link.error());
	}
	Ok(())
}

/// The marker is a plain file that holds exactly the job id.
fn marker_is(staging: &Path, job: &JobId) -> Result<bool, CoreError> {
	let marker = staging.join(MARKER_NAME);
	let meta = match fs::symlink_metadata(&marker) {
		Ok(meta) => meta,
		Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
		Err(e) => return Err(CoreError::from_io(&e, "look at the marker")),
	};
	if is_link_like(&meta) || !meta.is_file() || meta.len() > MARKER_READ_MAX {
		return Ok(false);
	}
	let mut text = Vec::new();
	fs::File::open(&marker)
		.and_then(|f| f.take(MARKER_READ_MAX).read_to_end(&mut text))
		.map_err(|e| CoreError::from_io(&e, "read the marker"))?;
	Ok(text == job.as_str().as_bytes())
}

/// The rename, with the one extra try for a name taken at the last moment and the retries for
/// a file that a scanner or a sync client holds open.
fn commit(
	ops: &dyn ExportOps,
	input: &ExportInput<'_>,
	staging: &Path,
) -> Result<Exported, Failed> {
	let not_committed = |e: CoreError| (e, false);
	let folder = &input.target.folder;
	let mut name = input.target.name.clone();
	let mut collisions = 0_u32;
	let mut waits = 0_u32;
	loop {
		let final_dir = folder.join(&name);
		// The exact final path, whatever kind of entry is there. This also catches two names the
		// file system treats as one (for example two Unicode spellings on macOS).
		let mut taken = entry_exists(&final_dir).map_err(not_committed)?;
		if !taken {
			match ops.rename(staging, &final_dir) {
				Ok(()) => return Ok(finished(ops, input, &name, final_dir)),
				Err(e) => {
					// A name that appeared meanwhile is a collision, whatever the error says.
					taken = entry_exists(&final_dir).map_err(not_committed)?;
					if !taken {
						if is_busy(&e) && waits < RENAME_RETRIES {
							waits += 1;
							ops.pause(RENAME_WAIT);
							continue;
						}
						let error = if is_busy(&e) {
							CoreError::storage(
								ErrorCode::IO_PERMISSION,
								"rename the staging folder",
							)
						} else {
							map_write(&e, "rename the staging folder")
						};
						return Err(not_committed(error));
					}
				}
			}
		}
		collisions += 1;
		if collisions > 1 {
			return Err(not_committed(Reason::NameTaken.error()));
		}
		name = choose_name(folder, input.id).map_err(not_committed)?;
		check_path_length(&folder.join(&name), input.selection.longest_relative)
			.map_err(not_committed)?;
	}
}

/// A failure that can pass: access denied or a sharing violation.
fn is_busy(e: &io::Error) -> bool {
	let sharing = cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33));
	sharing
		|| matches!(
			e.kind(),
			io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy
		)
}

fn entry_exists(path: &Path) -> Result<bool, CoreError> {
	match fs::symlink_metadata(path) {
		Ok(_) => Ok(true),
		Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
		Err(e) => Err(CoreError::from_io(&e, "look at the final name")),
	}
}

fn finished(
	ops: &dyn ExportOps,
	input: &ExportInput<'_>,
	name: &str,
	final_dir: PathBuf,
) -> Exported {
	let mut warnings = Vec::new();
	if ops.remove_file(&final_dir.join(MARKER_NAME)).is_err() {
		warnings.push(MARKER_LEFT);
	}
	Exported {
		name: name.to_owned(),
		final_dir,
		files: input.selection.files,
		bytes: input.selection.bytes,
		leftovers: find_leftovers(&input.target.folder, input.job),
		warnings,
	}
}

/// Removes the staging folder of this job, and only if it is proven to be that folder: a plain
/// folder (not a link) with the marker of this job. A folder whose marker was never written is
/// removed only when it is empty or holds nothing but a marker file. `Err` means it was left.
fn remove_staging(ops: &dyn ExportOps, staging: &Path, job: &JobId) -> Result<(), ()> {
	let meta = match fs::symlink_metadata(staging) {
		Ok(meta) => meta,
		Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
		Err(_) => return Err(()),
	};
	if is_link_like(&meta) || !meta.is_dir() {
		return Err(());
	}
	let ours = match marker_is(staging, job) {
		Ok(true) => true,
		Ok(false) => only_marker_or_empty(staging),
		Err(_) => false,
	};
	if !ours {
		return Err(());
	}
	ops.remove_tree(staging).map_err(|_| ())
}

fn only_marker_or_empty(staging: &Path) -> bool {
	let Ok(listing) = fs::read_dir(staging) else {
		return false;
	};
	let mut count = 0_u32;
	for entry in listing {
		let Ok(entry) = entry else {
			return false;
		};
		count += 1;
		let plain_marker = entry.file_name() == MARKER_NAME
			&& fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_file() && !is_link_like(&m));
		if count > 1 || !plain_marker {
			return false;
		}
	}
	true
}

/// Marked staging folders of other jobs: a plain folder named like one, with a marker file.
/// They are reported by name and never touched. A folder with that name and no marker is not
/// ours and is not reported.
#[must_use]
pub fn find_leftovers(folder: &Path, own: &JobId) -> Vec<String> {
	let own_name = format!("{STAGING_PREFIX}{own}");
	let Ok(listing) = fs::read_dir(folder) else {
		return Vec::new();
	};
	let mut found = Vec::new();
	for entry in listing.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		if !name.starts_with(STAGING_PREFIX) || name == own_name {
			continue;
		}
		let path = entry.path();
		let plain_folder =
			fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !is_link_like(&m));
		let marked = fs::symlink_metadata(path.join(MARKER_NAME))
			.is_ok_and(|m| m.is_file() && !is_link_like(&m));
		if plain_folder && marked {
			found.push(name);
		}
	}
	found.sort();
	found
}

/// The error of a failed write, create, sync or rename: `FileTooLarge` means that the drive
/// cannot hold the files (FAT32); the rest map as every I/O error does.
fn map_write(e: &io::Error, context: &str) -> CoreError {
	if e.kind() == io::ErrorKind::FileTooLarge {
		Reason::DriveCannotHold.error()
	} else {
		CoreError::from_io(e, context)
	}
}
