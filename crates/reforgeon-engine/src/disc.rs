//! Protection of the user's disc image.
//!
//! The adapter never hands the original image to a child. A child only sees a
//! private, read-only copy under the cache directory, wrapped in [`PrivateDisc`].

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use reforgeon_disc::GameId;

use crate::contract::is_lower_hex;
use crate::error::EngineError;
use crate::folder_safety::{ensure_plain_chain, remove_disc_name};
use crate::hash::sha256_file;
use crate::types::PrivateDisc;

fn staging(msg: impl Into<String>) -> EngineError {
	EngineError::DiscStaging(msg.into())
}

/// Marks a file read-only (attribute on Windows, mode bits on Unix).
///
/// # Errors
///
/// Returns [`EngineError::Io`] when the permissions cannot be changed.
pub fn seal_read_only(path: &Path) -> Result<(), EngineError> {
	let mut perms = fs::metadata(path)
		.map_err(|e| EngineError::io("reading disc copy metadata", &e))?
		.permissions();
	perms.set_readonly(true);
	fs::set_permissions(path, perms).map_err(|e| EngineError::io("sealing disc copy", &e))
}

impl PrivateDisc {
	/// Accepts an already created private copy.
	///
	/// The copy must lie under `cache_disc_dir`, be a regular read-only file, and is
	/// recorded with its current size and modification time. `sha256` is the hash of the
	/// image known from import; it is trusted here and re-checked by
	/// [`PrivateDisc::verify_hash`].
	///
	/// # Errors
	///
	/// Returns [`EngineError::DiscStaging`] when the copy is missing, outside the cache
	/// directory, writable, not a regular file, or the hash is malformed.
	pub fn adopt(cache_disc_dir: &Path, path: &Path, sha256: &str) -> Result<Self, EngineError> {
		if !is_lower_hex(sha256, 64) {
			return Err(staging("image hash must be 64 lowercase hex digits"));
		}
		let root = fs::canonicalize(cache_disc_dir)
			.map_err(|e| staging(format!("cache disc directory: {e}")))?;
		let real = fs::canonicalize(path).map_err(|e| staging(format!("private copy: {e}")))?;
		if !real.starts_with(&root) {
			return Err(staging("private copy is outside the cache directory"));
		}
		let meta = fs::metadata(&real).map_err(|e| staging(format!("private copy: {e}")))?;
		if !meta.is_file() {
			return Err(staging("private copy is not a regular file"));
		}
		if !meta.permissions().readonly() {
			return Err(staging("private copy is not read-only"));
		}
		Ok(Self {
			path: real,
			size_bytes: meta.len(),
			sha256: sha256.to_owned(),
			modified: meta.modified().ok(),
		})
	}

	/// Cheap check before a build or run: exists, same size, same modification time,
	/// still read-only.
	///
	/// # Errors
	///
	/// Returns [`EngineError::DiscStaging`] when anything changed.
	pub fn validate(&self) -> Result<(), EngineError> {
		let meta = fs::metadata(&self.path).map_err(|e| staging(format!("private copy: {e}")))?;
		if !meta.is_file() || meta.len() != self.size_bytes {
			return Err(staging("private copy has a different size"));
		}
		if meta.modified().ok() != self.modified {
			return Err(staging("private copy was modified"));
		}
		if !meta.permissions().readonly() {
			return Err(staging("private copy is no longer read-only"));
		}
		Ok(())
	}

	/// Full re-hash of the copy against the recorded hash.
	///
	/// # Errors
	///
	/// Returns [`EngineError::DiscStaging`] when the content differs or cannot be read.
	pub fn verify_hash(&self) -> Result<(), EngineError> {
		let found = sha256_file(&self.path)
			.map_err(|e| staging(format!("private copy unreadable: {e}")))?;
		if found == self.sha256 {
			Ok(())
		} else {
			Err(staging(
				"private copy content differs from the recorded hash",
			))
		}
	}
}

pub(crate) fn link_with_mode(
	disc: &PrivateDisc,
	engine_root: &Path,
	game_id: &GameId,
	force_copy: bool,
) -> Result<PathBuf, EngineError> {
	let rel = Path::new("games").join(game_id.as_str());
	// A link on the way would send the folder, the removal and the link into another folder.
	ensure_plain_chain(engine_root, &[&rel])?;
	let dir = engine_root.join(&rel);
	fs::create_dir_all(&dir).map_err(|e| EngineError::io("creating game directory", &e))?;
	let target = dir.join("disc.iso");
	if fs::symlink_metadata(&target).is_ok() {
		// Removes the name only; a hard link or copy target is never written through.
		remove_disc_name(engine_root, &rel)?;
	}
	let linked = !force_copy && fs::hard_link(&disc.path, &target).is_ok();
	if !linked {
		fs::copy(&disc.path, &target).map_err(|e| EngineError::io("copying private disc", &e))?;
		seal_read_only(&target)?;
	}
	Ok(target)
}

/// Places the private copy at `games/<GameId>/disc.iso` inside the engine root so that
/// the engine's disc stage finds the image already in place.
///
/// Removes an existing name first, then hard-links, falling back to copying the private
/// file. Returns the path of the placed file.
///
/// # Errors
///
/// Returns [`EngineError::Io`] when the name cannot be replaced or the copy fails.
pub fn link_into_engine_root(
	disc: &PrivateDisc,
	engine_root: &Path,
	game_id: &GameId,
) -> Result<PathBuf, EngineError> {
	link_with_mode(disc, engine_root, game_id, false)
}

/// Fails when any argument is, or resolves to, the original image path.
///
/// # Errors
///
/// Returns [`EngineError::DiscStaging`] naming the offending argument position.
pub fn ensure_args_exclude_original(args: &[OsString], original: &Path) -> Result<(), EngineError> {
	let resolved = fs::canonicalize(original).ok();
	for (i, a) in args.iter().enumerate() {
		let p = Path::new(a);
		let same = p == original
			|| match (&resolved, fs::canonicalize(p).ok()) {
				(Some(r), Some(c)) => *r == c,
				_ => false,
			};
		if same {
			return Err(staging(format!("argument {i} is the original image")));
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::hash::sha256_hex;

	struct Setup {
		_dir: tempfile::TempDir,
		cache: PathBuf,
		copy: PathBuf,
		sha: String,
		root: PathBuf,
	}

	fn setup() -> Setup {
		let dir = tempfile::tempdir().unwrap();
		let cache = dir.path().join("cache").join("disc");
		fs::create_dir_all(&cache).unwrap();
		let content = b"synthetic disc image";
		let sha = sha256_hex(content);
		let copy = cache.join(format!("{sha}.iso"));
		fs::write(&copy, content).unwrap();
		seal_read_only(&copy).unwrap();
		let root = dir.path().join("engine").join("abc");
		fs::create_dir_all(&root).unwrap();
		Setup {
			cache,
			copy,
			sha,
			root,
			_dir: dir,
		}
	}

	fn game() -> GameId {
		GameId::new("SCUS-97481").unwrap()
	}

	#[test]
	fn adopt_accepts_a_sealed_copy_in_the_cache() {
		let s = setup();
		let d = PrivateDisc::adopt(&s.cache, &s.copy, &s.sha).unwrap();
		assert_eq!(d.size_bytes(), 20);
		assert_eq!(d.sha256(), s.sha);
		d.validate().unwrap();
		d.verify_hash().unwrap();
	}

	#[test]
	fn adopt_refuses_bad_input() {
		let s = setup();
		assert!(PrivateDisc::adopt(&s.cache, &s.copy, "xyz").is_err());
		assert!(PrivateDisc::adopt(&s.cache, &s.cache.join("none.iso"), &s.sha).is_err());
		assert!(PrivateDisc::adopt(&s.cache, &s.cache, &s.sha).is_err());
		// Sibling directory whose name starts like the cache directory.
		let sibling = s.cache.parent().unwrap().join("disc2");
		fs::create_dir_all(&sibling).unwrap();
		let other = sibling.join("x.iso");
		fs::write(&other, b"x").unwrap();
		seal_read_only(&other).unwrap();
		let e = PrivateDisc::adopt(&s.cache, &other, &s.sha).unwrap_err();
		assert_eq!(e.code(), Some("RF-ENGINE-009"));
	}

	#[test]
	fn a_link_for_the_games_folder_stops_the_placing_before_anything_is_made() {
		let s = setup();
		let d = PrivateDisc::adopt(&s.cache, &s.copy, &s.sha).unwrap();
		let outside = s.root.parent().unwrap().join("outside");
		fs::create_dir_all(&outside).unwrap();
		if !crate::folder_safety::tests::dir_link(&outside, &s.root.join("games")) {
			eprintln!("skipped: cannot create a link here");
			assert!(std::env::var_os("CI").is_none());
			return;
		}
		let err = link_with_mode(&d, &s.root, &game(), true).unwrap_err();
		assert_eq!(err.code(), Some("RF-IO-001"), "{err}");
		assert_eq!(
			fs::read_dir(&outside).unwrap().count(),
			0,
			"a folder was made behind the link"
		);
	}

	#[test]
	fn forced_copy_fallback_places_a_sealed_file() {
		let s = setup();
		let d = PrivateDisc::adopt(&s.cache, &s.copy, &s.sha).unwrap();
		let placed = link_with_mode(&d, &s.root, &game(), true).unwrap();
		assert_eq!(fs::read(&placed).unwrap(), fs::read(&s.copy).unwrap());
		assert!(fs::metadata(&placed).unwrap().permissions().readonly());
		// Replacing an existing copy works and leaves the private file alone.
		link_with_mode(&d, &s.root, &game(), false).unwrap();
		d.validate().unwrap();
		d.verify_hash().unwrap();
	}

	#[test]
	fn args_helper_detects_the_original_by_name_and_by_resolution() {
		let s = setup();
		let original = s.root.join("original.iso");
		fs::write(&original, b"o").unwrap();
		let args = [OsString::from("x"), original.clone().into_os_string()];
		assert!(ensure_args_exclude_original(&args, &original).is_err());
		let dotted = s.root.join(".").join("original.iso");
		assert!(ensure_args_exclude_original(&[dotted.into_os_string()], &original).is_err());
		let fine = [OsString::from("x"), s.copy.clone().into_os_string()];
		ensure_args_exclude_original(&fine, &original).unwrap();
	}
}
