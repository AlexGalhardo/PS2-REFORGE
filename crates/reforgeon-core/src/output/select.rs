//! What a build exports, chosen from the build directory (EPIC-025 `TASK-474`, plan 6.3).
//!
//! The choice is an exact list, never a folder copied wholesale: from `native/` the runner,
//! `SDL2.dll`, and `dxcompiler.dll` and `dxil.dll` when present (the files `TASK-470` found
//! the copied runner needs, `docs/engine/export-smoke.md` section 3), and all of `game/`.
//! `saves/`, `generated/`, the build tree, test programs and the logs are never listed.
//!
//! The build output comes from a process, so nothing in it is trusted: a link, a junction, a
//! device or any other entry that is not a plain file or folder refuses the export with
//! `RF-OUT-003`, and nothing is followed. The files, folders, depth and bytes are counted
//! here, before the first write. No message repeats a path.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use reforgeon_engine::runner_relative_path;

use crate::error::{CoreError, ErrorCode};

/// Most files of one export: ten times the 8 files of the synthetic build of `TASK-470`.
pub const MAX_FILES: u64 = 80;
/// Most folders of one export (the empty ones count). `TASK-470` recorded 7; the cap is the
/// number of the file cap, which is an assumption and not a measured value.
pub const MAX_FOLDERS: u64 = 80;
/// Largest file: ten times `dxcompiler.dll`, 22,274,872 bytes.
pub const MAX_FILE_BYTES: u64 = 222_748_720;
/// Most bytes in all: ten times 47,197,462 bytes.
pub const MAX_TOTAL_BYTES: u64 = 471_974_620;
/// Deepest file: ten times the 4 folders of `game/vu1-live/include/ps2/`.
pub const MAX_DEPTH: usize = 40;

/// Files of `native/` beyond the runner, and whether the export can do without them.
const NATIVE_FILES: [(&str, bool); 3] = [
	("native/SDL2.dll", false),
	("native/dxcompiler.dll", true),
	("native/dxil.dll", true),
];

/// The caps of a selection. [`Caps::default`] is the one the export uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
	pub max_files: u64,
	pub max_folders: u64,
	pub max_file_bytes: u64,
	pub max_total_bytes: u64,
	pub max_depth: usize,
}

impl Default for Caps {
	fn default() -> Self {
		Self {
			max_files: MAX_FILES,
			max_folders: MAX_FOLDERS,
			max_file_bytes: MAX_FILE_BYTES,
			max_total_bytes: MAX_TOTAL_BYTES,
			max_depth: MAX_DEPTH,
		}
	}
}

/// A file the export lists by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedFile {
	/// The path inside the build directory, with `/`.
	pub path: String,
	/// The export goes on without it.
	pub optional: bool,
}

/// The one list of named files. The runner's name comes from the engine adapter, so the export
/// follows it.
#[must_use]
pub fn listed_files() -> Vec<ListedFile> {
	let mut list = vec![ListedFile {
		path: runner_relative_path(),
		optional: false,
	}];
	list.extend(NATIVE_FILES.iter().map(|(path, optional)| ListedFile {
		path: (*path).to_owned(),
		optional: *optional,
	}));
	list
}

/// What was seen of a file when it was chosen, and what it must still be when it is opened and
/// when it has been read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileFacts {
	pub len: u64,
	pub modified: Option<SystemTime>,
	/// Device and inode where the system gives them (not on Windows, where the standard library
	/// offers no stable file index).
	pub identity: Option<(u64, u64)>,
	/// When the file last changed in any way, where the system gives it (not on Windows). A
	/// program can put the modification time back, but not this one.
	pub changed: Option<(i64, i64)>,
	/// A regular file that is not a link.
	pub plain: bool,
}

impl FileFacts {
	#[must_use]
	pub fn of(meta: &fs::Metadata) -> Self {
		#[cfg(unix)]
		let (identity, changed) = {
			use std::os::unix::fs::MetadataExt;
			(
				Some((meta.dev(), meta.ino())),
				Some((meta.ctime(), meta.ctime_nsec())),
			)
		};
		#[cfg(not(unix))]
		let (identity, changed) = (None, None);
		Self {
			len: meta.len(),
			modified: meta.modified().ok(),
			identity,
			changed,
			plain: meta.is_file() && !is_link_like(meta),
		}
	}
}

/// A chosen file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceFile {
	pub size: u64,
	pub facts: FileFacts,
}

/// A chosen entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
	Folder,
	File(SourceFile),
}

/// One entry of the selection: a path inside the exported folder and what it is. Parents come
/// before their children. Its debug text has no name.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
	pub rel: PathBuf,
	pub kind: EntryKind,
}

impl std::fmt::Debug for Entry {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Entry")
			.field("kind", &self.kind)
			.finish_non_exhaustive()
	}
}

/// The chosen files and folders with their counts. Its debug text has no path.
#[derive(Clone, PartialEq, Eq)]
pub struct Selection {
	pub build_dir: PathBuf,
	pub entries: Vec<Entry>,
	pub files: u64,
	pub folders: u64,
	pub bytes: u64,
	/// Folders above the deepest entry, counted from the exported folder.
	pub depth: usize,
	/// The longest relative path in UTF-16 units, as Windows counts a path.
	pub longest_relative: usize,
}

impl std::fmt::Debug for Selection {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Selection")
			.field("files", &self.files)
			.field("folders", &self.folders)
			.field("bytes", &self.bytes)
			.field("depth", &self.depth)
			.finish_non_exhaustive()
	}
}

/// Why `RF-OUT-003` was raised; the `detail` of the error (fixed text, never a path).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Unsafe {
	/// A listed file or a required folder is missing.
	Missing,
	/// A link, junction or other reparse point.
	Link,
	/// A device, pipe, socket or any entry that is not a plain file or folder, or a folder where
	/// a file is listed.
	Special,
	/// More files or folders than the caps allow.
	TooMany,
	/// A folder tree deeper than the cap.
	TooDeep,
	/// A file or the whole selection larger than the caps allow.
	TooLarge,
	/// A file that grew, shrank or was replaced between its choice and its copy.
	Changed,
}

impl Unsafe {
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Missing => "missing file",
			Self::Link => "link",
			Self::Special => "special entry",
			Self::TooMany => "too many files",
			Self::TooDeep => "too deep",
			Self::TooLarge => "too large",
			Self::Changed => "changed while copied",
		}
	}

	/// The `RF-OUT-003` error for this reason.
	#[must_use]
	pub fn error(self) -> CoreError {
		CoreError::storage(
			ErrorCode::OUT_UNSAFE_OUTPUT,
			"the build output cannot be saved safely",
		)
		.with_detail(self.as_str())
	}
}

/// [`select_with`] and the default caps.
///
/// # Errors
/// See [`select_with`].
pub fn select(build_dir: &Path) -> Result<Selection, CoreError> {
	select_with(build_dir, &Caps::default())
}

/// Chooses the files to export from `build_dir` and counts them against `caps`. Nothing is
/// opened, only listed and measured, and no link is followed.
///
/// # Errors
/// `RF-OUT-003` ([`Unsafe`]) for a missing required file, a link or special entry, or a count,
/// depth or size over the caps; `RF-IO-*` when the file system refuses a listing.
pub fn select_with(build_dir: &Path, caps: &Caps) -> Result<Selection, CoreError> {
	let mut acc = Acc {
		caps: *caps,
		build_dir: build_dir.to_path_buf(),
		entries: Vec::new(),
		files: 0,
		folders: 0,
		bytes: 0,
		depth: 0,
		longest: 0,
	};
	plain_folder(build_dir)?;
	acc.add_folder(Path::new("native"))?;
	for listed in listed_files() {
		let rel = PathBuf::from(&listed.path);
		match fs::symlink_metadata(build_dir.join(&rel)) {
			Ok(meta) => acc.add_file(rel, &meta)?,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound && listed.optional => {}
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
				return Err(Unsafe::Missing.error());
			}
			Err(e) => return Err(CoreError::from_io(&e, "measure a file of the build")),
		}
	}
	acc.add_folder(Path::new("game"))?;
	acc.walk(Path::new("game"))?;
	Ok(Selection {
		build_dir: acc.build_dir,
		entries: acc.entries,
		files: acc.files,
		folders: acc.folders,
		bytes: acc.bytes,
		depth: acc.depth,
		longest_relative: acc.longest,
	})
}

/// True for a symbolic link, a junction or any other reparse point.
#[must_use]
pub fn is_link_like(meta: &fs::Metadata) -> bool {
	let symlink = meta.file_type().is_symlink();
	#[cfg(windows)]
	{
		use std::os::windows::fs::MetadataExt;
		const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
		symlink || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
	}
	#[cfg(not(windows))]
	{
		symlink
	}
}

/// `path` is a plain folder: it exists, is a folder, and is not a link.
fn plain_folder(path: &Path) -> Result<(), CoreError> {
	let meta = fs::symlink_metadata(path).map_err(|e| match e.kind() {
		std::io::ErrorKind::NotFound => Unsafe::Missing.error(),
		_ => CoreError::from_io(&e, "measure a folder of the build"),
	})?;
	if is_link_like(&meta) {
		return Err(Unsafe::Link.error());
	}
	if !meta.is_dir() {
		return Err(Unsafe::Special.error());
	}
	Ok(())
}

struct Acc {
	caps: Caps,
	build_dir: PathBuf,
	entries: Vec<Entry>,
	files: u64,
	folders: u64,
	bytes: u64,
	depth: usize,
	longest: usize,
}

impl Acc {
	fn note(&mut self, rel: &Path, folders_above: usize) -> Result<(), CoreError> {
		self.depth = self.depth.max(folders_above);
		if folders_above > self.caps.max_depth {
			return Err(Unsafe::TooDeep.error());
		}
		let units = rel.to_string_lossy().encode_utf16().count();
		self.longest = self.longest.max(units);
		Ok(())
	}

	fn add_folder(&mut self, rel: &Path) -> Result<(), CoreError> {
		plain_folder(&self.build_dir.join(rel))?;
		self.folders += 1;
		if self.folders > self.caps.max_folders {
			return Err(Unsafe::TooMany.error());
		}
		self.note(rel, rel.components().count())?;
		self.entries.push(Entry {
			rel: rel.to_path_buf(),
			kind: EntryKind::Folder,
		});
		Ok(())
	}

	fn add_file(&mut self, rel: PathBuf, meta: &fs::Metadata) -> Result<(), CoreError> {
		if is_link_like(meta) {
			return Err(Unsafe::Link.error());
		}
		if !meta.is_file() {
			return Err(Unsafe::Special.error());
		}
		let size = meta.len();
		if size > self.caps.max_file_bytes {
			return Err(Unsafe::TooLarge.error());
		}
		self.files += 1;
		if self.files > self.caps.max_files {
			return Err(Unsafe::TooMany.error());
		}
		self.bytes = self
			.bytes
			.checked_add(size)
			.filter(|total| *total <= self.caps.max_total_bytes)
			.ok_or_else(|| Unsafe::TooLarge.error())?;
		self.note(&rel, rel.components().count().saturating_sub(1))?;
		self.entries.push(Entry {
			rel,
			kind: EntryKind::File(SourceFile {
				size,
				facts: FileFacts::of(meta),
			}),
		});
		Ok(())
	}

	fn walk(&mut self, rel: &Path) -> Result<(), CoreError> {
		let listing = fs::read_dir(self.build_dir.join(rel))
			.map_err(|e| CoreError::from_io(&e, "list a folder of the build"))?;
		let mut names = Vec::new();
		for entry in listing {
			let entry = entry.map_err(|e| CoreError::from_io(&e, "list a folder of the build"))?;
			names.push(entry.file_name());
			// The caps bound the listing too: a folder of millions of entries stops here.
			let seen = u64::try_from(names.len()).unwrap_or(u64::MAX);
			if seen > self.caps.max_files.saturating_add(self.caps.max_folders) {
				return Err(Unsafe::TooMany.error());
			}
		}
		names.sort();
		for name in names {
			let child = rel.join(&name);
			let meta = fs::symlink_metadata(self.build_dir.join(&child))
				.map_err(|e| CoreError::from_io(&e, "measure an entry of the build"))?;
			if is_link_like(&meta) {
				return Err(Unsafe::Link.error());
			}
			if meta.is_dir() {
				self.add_folder(&child)?;
				self.walk(&child)?;
			} else {
				self.add_file(child, &meta)?;
			}
		}
		Ok(())
	}
}
