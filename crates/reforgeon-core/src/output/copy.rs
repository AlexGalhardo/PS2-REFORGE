//! The staged copy of a selection into the chosen folder (EPIC-025 `TASK-474`, plan 6.3).
//!
//! The copy goes to `<folder>/reforgeon-part-<job id>/`, made with `create_dir` on the
//! resolved folder, and its first file is a marker that names the job. When everything is
//! written and checked again, one `rename` puts the staging folder under its final name. The
//! checks run again before every try of the rename.
//!
//! Nothing is removed recursively. The job remembers each file and folder it made, and a
//! cleanup removes exactly those, one by one: a file only while it is the one that was written,
//! a folder only while it is empty, and nothing through a link. Whatever anyone else put there
//! stays, with the staging folder, the marker and the name in the result. No error, field or
//! debug text holds a path.
//!
//! What this cannot prevent without `unsafe` or a new dependency (the standard library has no
//! handle-based directory API):
//! - A program running as the same user can swap a folder or a file between a check and the one
//!   call that follows it. The checks make that window small and do not close it. It crosses
//!   no privilege boundary.
//! - `rename` replaces some entries that take the final name after the last look at it: an
//!   **empty** folder on Linux and macOS, and an empty folder or **any file** on Windows (NTFS).
//!   The plan expects a failure on Windows, so this is an open decision.
//! - On Windows the standard library gives no file identity: a file replaced by another with the
//!   same size and the same modification time is not told apart. A source cannot be changed or
//!   replaced there while it is open.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use reforgeon_disc::GameId;

use crate::error::{CoreError, ErrorCode};
use crate::ids::JobId;
use crate::output::select::{EntryKind, FileFacts, Selection, Unsafe, is_link_like};
use crate::output::space::{SpaceEstimate, SpaceProbe, check_space};
use crate::output::target::{
	OutputTarget, Reason, check_path_length, choose_name, entry_exists, recheck_folder,
};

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
	/// What the open file is right now.
	///
	/// # Errors
	/// Any I/O error.
	fn facts(&self) -> io::Result<FileFacts>;
}

impl Sink for fs::File {
	fn finish(&mut self) -> io::Result<()> {
		self.flush()?;
		self.sync_all()
	}

	fn facts(&self) -> io::Result<FileFacts> {
		self.metadata().map(|meta| FileFacts::of(&meta))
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
	/// Removes one empty folder; fails when it holds anything.
	fn remove_dir(&self, path: &Path) -> io::Result<()>;
	/// Waits between two tries of the rename.
	fn pause(&self, how_long: Duration);
}

/// While a file is open, others may read it, and nobody can change, replace or remove it.
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 1;

/// Std has no constant for it. The open of a FIFO that was swapped in returns at once.
#[cfg(all(
	target_os = "linux",
	any(target_arch = "x86_64", target_arch = "aarch64")
))]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x4;

/// Opens a file for reading: on Windows a link is opened as itself, and on Linux and macOS a
/// FIFO does not block. The caller compares the facts of the open file with what it expects.
fn open_plain(path: &Path) -> io::Result<fs::File> {
	let mut options = fs::OpenOptions::new();
	options.read(true);
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
		options
			.share_mode(FILE_SHARE_READ)
			.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
	}
	#[cfg(any(
		target_os = "macos",
		all(
			target_os = "linux",
			any(target_arch = "x86_64", target_arch = "aarch64")
		)
	))]
	{
		use std::os::unix::fs::OpenOptionsExt;
		options.custom_flags(O_NONBLOCK);
	}
	options.open(path)
}

/// The real file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealOps;

impl ExportOps for RealOps {
	fn create_dir(&self, path: &Path) -> io::Result<()> {
		fs::create_dir(path)
	}

	fn create_file(&self, path: &Path) -> io::Result<Box<dyn Sink>> {
		let mut options = fs::OpenOptions::new();
		options.write(true).create_new(true);
		#[cfg(windows)]
		{
			use std::os::windows::fs::OpenOptionsExt;
			options.share_mode(FILE_SHARE_READ);
		}
		Ok(Box::new(options.open(path)?))
	}

	fn open_source(&self, path: &Path) -> io::Result<Box<dyn Source>> {
		Ok(Box::new(open_plain(path)?))
	}

	fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
		fs::rename(from, to)
	}

	fn remove_file(&self, path: &Path) -> io::Result<()> {
		fs::remove_file(path)
	}

	fn remove_dir(&self, path: &Path) -> io::Result<()> {
		fs::remove_dir(path)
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
	/// The name (not the path) of a staging folder that was not removed, or not completely.
	/// Nothing else was left. It can hold entries that this job did not make.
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
/// entry, before every 64 KiB chunk and before every try of the rename.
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
	// From here on the staging folder is this job's, and every failure cleans it up.
	let mut work = Staging {
		ops,
		job: input.job,
		folder: &target.folder,
		identity: fs::symlink_metadata(&staging).map_or(None, |m| FileFacts::of(&m).identity),
		name: staging_name,
		dir: staging,
		made: Vec::new(),
		marked: false,
	};
	fill_and_commit(input, &mut work, cancel).map_err(|error| {
		let left_behind = work.clean().err().map(|()| work.name);
		ExportFailure { error, left_behind }
	})
}

/// A file or folder that this job made, with its path inside the staging folder.
struct Made {
	rel: PathBuf,
	/// What the file was when it was closed; `None` for a folder.
	file: Option<FileFacts>,
	/// Device and inode, where the system gives them.
	identity: Option<(u64, u64)>,
}

/// The staging folder and everything this job made in it, parents first. The marker comes
/// first of all.
struct Staging<'a> {
	ops: &'a dyn ExportOps,
	job: &'a JobId,
	/// The chosen folder.
	folder: &'a Path,
	name: String,
	/// `folder` plus `name`.
	dir: PathBuf,
	/// Device and inode of the staging folder, where the system gives them.
	identity: Option<(u64, u64)>,
	made: Vec<Made>,
	/// The marker is complete: from now on a folder without it is not this job's.
	marked: bool,
}

impl Staging<'_> {
	/// Every folder above `rel` is a plain folder, so that the next call reaches no other place.
	fn inside(&self, rel: &Path) -> Result<(), CoreError> {
		plain_above(self.folder, &Path::new(&self.name).join(rel))
			.map_err(|()| Reason::Link.error())
	}

	fn make_folder(&mut self, rel: &Path) -> Result<(), CoreError> {
		self.inside(rel)?;
		let path = self.dir.join(rel);
		self.ops
			.create_dir(&path)
			.map_err(|e| map_write(&e, "create a folder of the export"))?;
		self.made.push(Made {
			rel: rel.to_path_buf(),
			file: None,
			identity: fs::symlink_metadata(&path).map_or(None, |m| FileFacts::of(&m).identity),
		});
		Ok(())
	}

	/// Creates a file, lets `fill` write it, and remembers what it was when it was closed, also
	/// when `fill` failed. A file that is not at its path any more is not remembered.
	fn make_file(
		&mut self,
		rel: &Path,
		fill: impl FnOnce(&mut dyn Sink) -> Result<(), CoreError>,
	) -> Result<(), CoreError> {
		self.inside(rel)?;
		let path = self.dir.join(rel);
		let mut sink = self
			.ops
			.create_file(&path)
			.map_err(|e| map_write(&e, "create a file of the export"))?;
		let filled = fill(&mut *sink);
		let open = sink.facts();
		drop(sink);
		let closed = fs::symlink_metadata(&path).map(|meta| FileFacts::of(&meta));
		match (open, closed) {
			(Ok(open), Ok(closed))
				if closed.plain && (open.identity, open.len) == (closed.identity, closed.len) =>
			{
				self.made.push(Made {
					rel: rel.to_path_buf(),
					file: Some(closed),
					identity: closed.identity,
				});
				filled
			}
			_ => filled.and(Err(Reason::Link.error())),
		}
	}

	/// The marker is the first file of the staging folder.
	fn write_marker(&mut self) -> Result<(), CoreError> {
		let id = self.job.as_str();
		self.make_file(Path::new(MARKER_NAME), |file| {
			file.write_all(id.as_bytes())
				.and_then(|()| file.finish())
				.map_err(|e| map_write(&e, "write the marker"))
		})?;
		self.marked = true;
		Ok(())
	}

	/// The chosen folder and the staging folder are still the same plain folders, and the marker
	/// names this job.
	fn check(&self) -> Result<(), CoreError> {
		recheck_folder(self.folder)?;
		let meta = fs::symlink_metadata(&self.dir).map_err(|e| match e.kind() {
			io::ErrorKind::NotFound => Reason::Missing.error(),
			_ => CoreError::from_io(&e, "look at the staging folder"),
		})?;
		if is_link_like(&meta) {
			return Err(Reason::Link.error());
		}
		if !meta.is_dir() {
			return Err(Reason::NotAFolder.error());
		}
		if FileFacts::of(&meta).identity != self.identity || !marker_is(&self.dir, self.job)? {
			return Err(Reason::Link.error());
		}
		Ok(())
	}

	/// Removes what this job made, newest first, and then the staging folder. `Err` means that
	/// something was left. The marker goes last, so that a folder that is left keeps it.
	fn clean(&self) -> Result<(), ()> {
		match fs::symlink_metadata(&self.dir) {
			Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
			Ok(meta) if FileFacts::of(&meta).identity == self.identity => {}
			_ => return Err(()),
		}
		recheck_folder(self.folder).map_err(|_| ())?;
		self.inside(Path::new(MARKER_NAME)).map_err(|_| ())?;
		if self.marked && !matches!(marker_is(&self.dir, self.job), Ok(true)) {
			return Err(());
		}
		if let Some((marker, rest)) = self.made.split_first() {
			let mut all = true;
			for made in rest.iter().rev() {
				all = self.remove(&self.name, made) && all;
			}
			if !all || !holds_only(&self.dir, &marker.rel) || !self.remove(&self.name, marker) {
				return Err(());
			}
		}
		self.inside(Path::new(MARKER_NAME)).map_err(|_| ())?;
		self.ops.remove_dir(&self.dir).map_err(|_| ())
	}

	/// Removes one entry that this job made from the folder `root` of the chosen folder. True
	/// when it is gone. A file that is not what was written, and a folder that holds anything,
	/// stay.
	fn remove(&self, root: &str, made: &Made) -> bool {
		let below = Path::new(root).join(&made.rel);
		let path = self.folder.join(&below);
		if plain_above(self.folder, &below).is_err() {
			return false;
		}
		let meta = match fs::symlink_metadata(&path) {
			Ok(meta) => meta,
			Err(e) => return e.kind() == io::ErrorKind::NotFound,
		};
		let seen = FileFacts::of(&meta);
		match made.file {
			Some(facts) => facts == seen && self.ops.remove_file(&path).is_ok(),
			None => {
				meta.is_dir()
					&& !is_link_like(&meta)
					&& seen.identity == made.identity
					&& self.ops.remove_dir(&path).is_ok()
			}
		}
	}
}

/// `root` and every folder between it and `rel` are plain folders.
fn plain_above(root: &Path, rel: &Path) -> Result<(), ()> {
	for above in rel.ancestors().skip(1) {
		match fs::symlink_metadata(root.join(above)) {
			Ok(meta) if meta.is_dir() && !is_link_like(&meta) => {}
			_ => return Err(()),
		}
	}
	Ok(())
}

/// The folder can be listed and holds at most the one entry `name`.
fn holds_only(folder: &Path, name: &Path) -> bool {
	fs::read_dir(folder)
		.is_ok_and(|mut list| list.all(|e| e.is_ok_and(|e| e.file_name() == name.as_os_str())))
}

fn fill_and_commit(
	input: &ExportInput<'_>,
	work: &mut Staging<'_>,
	cancel: &dyn Fn() -> bool,
) -> Result<Exported, CoreError> {
	work.write_marker()?;
	let ops = work.ops;
	let mut buffer = vec![0_u8; COPY_CHUNK];
	for entry in &input.selection.entries {
		if cancel() {
			return Err(CoreError::Cancelled);
		}
		match &entry.kind {
			EntryKind::Folder => work.make_folder(&entry.rel)?,
			EntryKind::File(chosen) => {
				let mut source = open_chosen(ops, input.selection, &entry.rel, chosen)?;
				work.make_file(&entry.rel, |sink| {
					copy_file(&mut *source, sink, chosen, cancel, &mut buffer)
				})?;
			}
		}
	}
	commit(input, work, cancel)
}

/// Opens a chosen file. It must be the one that was chosen, below plain folders.
fn open_chosen(
	ops: &dyn ExportOps,
	selection: &Selection,
	rel: &Path,
	chosen: &crate::output::select::SourceFile,
) -> Result<Box<dyn Source>, CoreError> {
	let changed = || Unsafe::Changed.error();
	let source = ops
		.open_source(&selection.build_dir.join(rel))
		.map_err(|e| match e.kind() {
			io::ErrorKind::NotFound => changed(),
			_ => CoreError::from_io(&e, "open a file of the build"),
		})?;
	let opened = source
		.facts()
		.map_err(|e| CoreError::from_io(&e, "measure a file of the build"))?;
	// After the open: a folder that was a link during it has to be back already to pass.
	if opened != chosen.facts || plain_above(&selection.build_dir, rel).is_err() {
		return Err(changed());
	}
	Ok(source)
}

fn copy_file(
	source: &mut dyn Source,
	sink: &mut dyn Sink,
	chosen: &crate::output::select::SourceFile,
	cancel: &dyn Fn() -> bool,
	buffer: &mut [u8],
) -> Result<(), CoreError> {
	let changed = || Unsafe::Changed.error();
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

/// The marker is a plain file that holds exactly the job id.
fn marker_is(staging: &Path, job: &JobId) -> Result<bool, CoreError> {
	let marker = staging.join(MARKER_NAME);
	let meta = match fs::symlink_metadata(&marker) {
		Ok(meta) => meta,
		Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
		Err(e) => return Err(CoreError::from_io(&e, "look at the marker")),
	};
	let seen = FileFacts::of(&meta);
	if !seen.plain || meta.len() > MARKER_READ_MAX {
		return Ok(false);
	}
	let failed = |e: io::Error| CoreError::from_io(&e, "read the marker");
	let file = open_plain(&marker).map_err(failed)?;
	let opened = file.metadata().map_err(failed)?;
	let mut text = Vec::new();
	file.take(MARKER_READ_MAX)
		.read_to_end(&mut text)
		.map_err(failed)?;
	Ok(FileFacts::of(&opened) == seen && text == job.as_str().as_bytes())
}

/// The rename, with the one extra try for a name taken at the last moment and the retries for
/// a file that a scanner or a sync client holds open. Each try asks the cancel flag and makes
/// every check again, and looks at the final name last.
fn commit(
	input: &ExportInput<'_>,
	work: &Staging<'_>,
	cancel: &dyn Fn() -> bool,
) -> Result<Exported, CoreError> {
	let folder = &input.target.folder;
	let mut name = input.target.name.clone();
	let mut collisions = 0_u32;
	let mut waits = 0_u32;
	loop {
		if cancel() {
			return Err(CoreError::Cancelled);
		}
		work.check()?;
		let final_dir = folder.join(&name);
		// The exact final path, whatever kind of entry is there. This also catches two names the
		// file system treats as one (for example two Unicode spellings on macOS).
		let mut taken = entry_exists(&final_dir)?;
		if !taken {
			match work.ops.rename(&work.dir, &final_dir) {
				Ok(()) => return Ok(finished(input, work, &name, final_dir)),
				Err(e) => {
					// A name that appeared meanwhile is a collision, whatever the error says.
					taken = entry_exists(&final_dir)?;
					if !taken {
						if is_busy(&e) && waits < RENAME_RETRIES {
							waits += 1;
							work.ops.pause(RENAME_WAIT);
							continue;
						}
						return Err(if is_busy(&e) {
							CoreError::storage(
								ErrorCode::IO_PERMISSION,
								"rename the staging folder",
							)
						} else {
							map_write(&e, "rename the staging folder")
						});
					}
				}
			}
		}
		collisions += 1;
		if collisions > 1 {
			return Err(Reason::NameTaken.error());
		}
		name = choose_name(folder, input.id)?;
		check_path_length(&folder.join(&name), input.selection.longest_relative)?;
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

fn finished(
	input: &ExportInput<'_>,
	work: &Staging<'_>,
	name: &str,
	final_dir: PathBuf,
) -> Exported {
	let mut warnings = Vec::new();
	if !work
		.made
		.first()
		.is_some_and(|marker| work.remove(name, marker))
	{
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

/// Marked staging folders of other jobs: a plain folder whose name holds a job id, with a marker
/// that names the same job. They are reported by name and never touched. Any other folder is
/// not ours and is not reported, so a reported name holds nothing but the prefix and an id.
#[must_use]
pub fn find_leftovers(folder: &Path, own: &JobId) -> Vec<String> {
	let Ok(listing) = fs::read_dir(folder) else {
		return Vec::new();
	};
	let mut found = Vec::new();
	for entry in listing.flatten() {
		let name = entry.file_name().to_string_lossy().into_owned();
		let Some(job) = name
			.strip_prefix(STAGING_PREFIX)
			.and_then(|id| JobId::parse(id).ok())
			.filter(|job| job != own)
		else {
			continue;
		};
		let path = entry.path();
		let plain_folder =
			fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !is_link_like(&m));
		if plain_folder && matches!(marker_is(&path, &job), Ok(true)) {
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
