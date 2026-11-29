//! Removal inside the engine folder that never goes through a link (BUG-018).
//!
//! The per-game cleanup removes folders by full path, and a path is resolved through every
//! link on the way. If `generated`, `games/<game>` or the engine folder itself is a link, a
//! removal would reach a folder outside the engine folder. Before any removal every folder
//! from the engine root (its own final name included) down to the target must be a plain
//! folder, or not exist; on Windows any reparse point counts as a link.
//!
//! What this does not cover: a swap of one of those folders for a link between the check and
//! the removal or move. Closing it would need work relative to an open folder handle, which the
//! standard library does not offer without `unsafe`. The window is short for a removal before
//! the build. After the build there is one check for all the moves, so when a move has to copy
//! (another drive) the window lasts as long as the copies do, and the removal of each copied
//! source comes at its end. The swap needs a program that can already write in the engine
//! folder, but it is real, it is not closed, and no decision accepts it (BUG-018).

use std::fs;
use std::path::{Component, Path};

use crate::error::EngineError;

fn refused(what: &str) -> EngineError {
	EngineError::Io {
		detail: format!("{what} is a link or not a plain folder, so it was not used"),
		out_of_space: false,
	}
}

/// True for a symbolic link, a junction or any other reparse point.
pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
	#[cfg(windows)]
	{
		use std::os::windows::fs::MetadataExt;
		const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
		meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
	}
	#[cfg(not(windows))]
	{
		meta.file_type().is_symlink()
	}
}

/// Checks one folder: `Ok(true)` when it is a plain folder, `Ok(false)` when it does not
/// exist, an error when it is a link or not a folder.
fn check_one(path: &Path, what: &str) -> Result<bool, EngineError> {
	match fs::symlink_metadata(path) {
		Ok(meta) if meta.is_dir() && !is_link(&meta) => Ok(true),
		Ok(_) => Err(refused(what)),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
		Err(e) => Err(EngineError::io("checking the engine folder", &e)),
	}
}

/// Requires the engine root and every folder on the way to each target (the target
/// included) to be a plain folder or absent. Targets are relative to `root`. Nothing is
/// changed, and the message holds no path.
///
/// # Errors
///
/// Returns [`EngineError::Io`] when one of them is a link or not a folder, or cannot be read.
pub(crate) fn ensure_plain_chain<P: AsRef<Path>>(
	root: &Path,
	targets: &[P],
) -> Result<(), EngineError> {
	for target in targets {
		if !target
			.as_ref()
			.components()
			.all(|c| matches!(c, Component::Normal(_)))
		{
			return Err(refused("a folder name inside the engine folder"));
		}
	}
	if !check_one(root, "the engine folder")? {
		return Ok(());
	}
	for target in targets {
		let mut at = root.to_path_buf();
		for part in target.as_ref().components() {
			at.push(part);
			if !check_one(&at, "a folder inside the engine folder")? {
				break;
			}
		}
	}
	Ok(())
}

/// Removes `root/rel/disc.iso` (the name only; a hard link or a link is never followed) after
/// checking the chain again. A missing name is not an error.
///
/// # Errors
///
/// Returns [`EngineError::Io`] when the chain is not plain or the removal fails.
pub(crate) fn remove_disc_name(root: &Path, game_dir: &Path) -> Result<(), EngineError> {
	ensure_plain_chain(root, &[game_dir])?;
	match fs::remove_file(root.join(game_dir).join("disc.iso")) {
		Ok(()) => Ok(()),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
		Err(e) => Err(EngineError::io("removing the old disc link", &e)),
	}
}

/// Removes the folder `root/rel` after checking the chain again. A missing folder is not an
/// error.
///
/// # Errors
///
/// Returns [`EngineError::Io`] when the chain is not plain or the removal fails.
pub(crate) fn remove_game_dir(root: &Path, rel: &Path) -> Result<(), EngineError> {
	ensure_plain_chain(root, &[rel])?;
	match fs::remove_dir_all(root.join(rel)) {
		Ok(()) => Ok(()),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
		Err(e) => Err(EngineError::io("cleaning a per-game folder", &e)),
	}
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;
	use std::path::PathBuf;

	/// A junction on Windows, a symlink elsewhere; false when it cannot be made.
	pub(crate) fn dir_link(target: &Path, link: &Path) -> bool {
		#[cfg(windows)]
		{
			let cmd = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default())
				.join("System32")
				.join("cmd.exe");
			std::process::Command::new(cmd)
				.args(["/C", "mklink", "/J"])
				.arg(link)
				.arg(target)
				.stdout(std::process::Stdio::null())
				.stderr(std::process::Stdio::null())
				.status()
				.is_ok_and(|s| s.success())
		}
		#[cfg(unix)]
		{
			std::os::unix::fs::symlink(target, link).is_ok()
		}
		#[cfg(not(any(windows, unix)))]
		{
			let _ = (target, link);
			false
		}
	}

	#[test]
	fn plain_and_absent_folders_pass() {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path().join("engine");
		fs::create_dir_all(root.join("games").join("g")).unwrap();
		let targets = [
			PathBuf::from("games").join("g"),
			PathBuf::from("generated").join("g"),
			PathBuf::from("build").join("native-g"),
		];
		ensure_plain_chain(&root, &targets).unwrap();
		ensure_plain_chain(&dir.path().join("missing"), &targets).unwrap();
	}

	#[test]
	fn a_file_in_place_of_a_folder_is_refused() {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path().join("engine");
		fs::create_dir_all(&root).unwrap();
		fs::write(root.join("generated"), b"x").unwrap();
		let err = ensure_plain_chain(&root, &[Path::new("generated").join("g")]).unwrap_err();
		assert_eq!(err.code(), Some("RF-IO-001"));
	}

	#[test]
	fn a_name_that_leaves_the_folder_is_refused() {
		let dir = tempfile::tempdir().unwrap();
		fs::create_dir_all(dir.path().join("engine")).unwrap();
		for bad in ["../x", "/x", "a/../b"] {
			let result = ensure_plain_chain(&dir.path().join("engine"), &[Path::new(bad)]);
			assert!(result.is_err(), "{bad}");
		}
	}

	#[test]
	fn a_swap_after_the_first_check_is_caught_by_the_check_before_the_removal() {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path().join("engine");
		let outside = dir.path().join("outside");
		fs::create_dir_all(root.join("generated").join("g")).unwrap();
		fs::create_dir_all(outside.join("g")).unwrap();
		fs::write(outside.join("g").join("marker.txt"), b"x").unwrap();
		let rel = Path::new("generated").join("g");
		ensure_plain_chain(&root, std::slice::from_ref(&rel)).unwrap();
		// The swap: the folder is replaced by a link after the first check.
		fs::remove_dir_all(root.join("generated")).unwrap();
		if !dir_link(&outside, &root.join("generated")) {
			eprintln!("skipped: cannot create a link here");
			assert!(std::env::var_os("CI").is_none());
			return;
		}
		assert!(remove_game_dir(&root, &rel).is_err());
		assert!(outside.join("g").join("marker.txt").is_file());
		assert!(remove_disc_name(&root, &rel).is_err());
	}
}
