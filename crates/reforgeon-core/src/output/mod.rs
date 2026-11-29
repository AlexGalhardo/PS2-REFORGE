//! The folder a finished build is saved in (EPIC-025, plan section 6.3).
//!
//! `target` decides where the new game folder may be made: it screens and resolves the folder
//! the user chose, refuses what the runner cannot live in, and picks a name that is not taken.
//! `select` chooses the files to export and `copy` writes them through a staging folder.
//! `target` and `space` create nothing; `copy` creates and renames its own staging folder and
//! removes only what it made there. What it cannot prevent is listed in `copy`.

pub mod copy;
pub mod select;
pub mod space;
pub mod target;

pub use copy::{
	COPY_CHUNK, ExportFailure, ExportInput, ExportOps, Exported, MARKER_NAME, RENAME_RETRIES,
	RENAME_WAIT, RealOps, STAGING_PREFIX, Sink, Source, export_tree, export_tree_with,
	find_leftovers,
};
pub use select::{
	Caps, Entry, EntryKind, FileFacts, ListedFile, MAX_DEPTH, MAX_FILE_BYTES, MAX_FILES,
	MAX_FOLDERS, MAX_TOTAL_BYTES, Selection, SourceFile, Unsafe, listed_files, select, select_with,
};

pub use space::{
	DOWNLOAD_CACHE_ESTIMATE_BYTES, ENGINE_FOLDER_ESTIMATE_BYTES, FsSpaceProbe, SpaceEstimate,
	SpaceProbe, SpaceReport, check_space, drive_label,
};

pub use target::{
	OutputFolder, OutputTarget, Reason, WINDOWS_PATH_LIMIT, check_path_length, choose_name,
	plan_output, resolve_output_folder,
};
