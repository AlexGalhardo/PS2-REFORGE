//! The folder a finished build is saved in (EPIC-025, plan section 6.3).
//!
//! `target` decides where the new game folder may be made: it screens and resolves the folder
//! the user chose, refuses what the runner cannot live in, and picks a name that is not taken.
//! Nothing here creates, writes, renames or removes anything.

pub mod space;
pub mod target;

pub use space::{
	DOWNLOAD_CACHE_ESTIMATE_BYTES, ENGINE_FOLDER_ESTIMATE_BYTES, FsSpaceProbe, SpaceEstimate,
	SpaceProbe, SpaceReport, check_space, drive_label,
};

pub use target::{
	OutputFolder, OutputTarget, Reason, WINDOWS_PATH_LIMIT, check_path_length, choose_name,
	plan_output, resolve_output_folder,
};
