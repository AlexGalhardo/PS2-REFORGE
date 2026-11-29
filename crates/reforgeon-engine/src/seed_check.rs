//! The seeded archives are checked right before a script that could use them starts.
//!
//! The engine's set-up scripts download an archive themselves when the copy they look for in
//! `<engine>/downloads/` is missing or has the wrong SHA-256, and neither offline mode nor the
//! user's download permission covers that. So a script is only started when every archive it
//! can use is there as a plain file, with the pinned size and SHA-256. Nothing here downloads
//! or repairs anything: a failed check is an error and the script is not started.
//!
//! Each file is opened once without following a link, and the kind, the size and the hash are
//! read from that same handle. What can still change after the check: a program that can write
//! in the engine folder can replace or change the file before the script reads it (the handle
//! is closed, so nothing denies writers), and the tools the script starts are not examined.
//! Passing the check does not prove that a script uses no network: it can also download when
//! it cannot hash or copy a right file, or when its own copy is wrong (SDD-030 section 7.1).

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::error::EngineError;
use crate::folder_safety::{ensure_plain_chain, is_link};
use crate::hash::hex;
use crate::prepared::SEED_DIR;

/// What a seeded archive must be.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SeedSpec<'a> {
	pub(crate) name: &'a str,
	pub(crate) file: &'a str,
	pub(crate) sha256: &'a str,
	/// Zero means that no size is pinned.
	pub(crate) size_bytes: u64,
}

/// Opens a plain file for reading without following a link at its last name.
fn open_plain(path: &Path) -> Result<Option<File>, EngineError> {
	let mut options = fs::OpenOptions::new();
	options.read(true);
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
		options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
	}
	let file = options
		.open(path)
		.map_err(|e| EngineError::io("opening a seeded archive", &e))?;
	let meta = file
		.metadata()
		.map_err(|e| EngineError::io("reading a seeded archive", &e))?;
	Ok((meta.is_file() && !is_link(&meta)).then_some(file))
}

fn hash_handle(file: &mut File, cancel: &AtomicBool) -> Result<(String, u64), EngineError> {
	let mut hasher = Sha256::new();
	let mut buf = vec![0_u8; 1 << 20];
	let mut total = 0_u64;
	loop {
		if cancel.load(Ordering::SeqCst) {
			return Err(EngineError::Cancelled);
		}
		let n = file
			.read(&mut buf)
			.map_err(|e| EngineError::io("reading a seeded archive", &e))?;
		if n == 0 {
			break;
		}
		if let Some(chunk) = buf.get(..n) {
			hasher.update(chunk);
		}
		total += n as u64;
	}
	Ok((hex(&hasher.finalize()), total))
}

/// The path still names the file that was opened (Unix: same device and inode). On Windows
/// the open without following a link is the check.
#[cfg(unix)]
fn same_file(file: &File, path: &Path) -> bool {
	use std::os::unix::fs::MetadataExt;
	match (file.metadata(), fs::symlink_metadata(path)) {
		(Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
		_ => false,
	}
}

#[cfg(not(unix))]
fn same_file(_file: &File, _path: &Path) -> bool {
	true
}

fn not_plain(spec: &SeedSpec<'_>, what: &str) -> EngineError {
	EngineError::NotPrepared(format!("the seeded archive {} {what}", spec.name))
}

/// Checks one seeded archive of `engine_root`.
///
/// # Errors
///
/// `NotPrepared` when the file is missing or is not a plain file, `HashMismatch` when the size
/// or the SHA-256 differs from the pin, `Io` when it cannot be read, `Cancelled` on cancel.
pub(crate) fn check_seed(
	engine_root: &Path,
	spec: &SeedSpec<'_>,
	cancel: &AtomicBool,
) -> Result<(), EngineError> {
	let path = engine_root.join(SEED_DIR).join(spec.file);
	match fs::symlink_metadata(&path) {
		Ok(meta) if meta.is_file() && !is_link(&meta) => {}
		Ok(_) => return Err(not_plain(spec, "is not a plain file")),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
			return Err(not_plain(spec, "is missing"));
		}
		Err(e) => return Err(EngineError::io("checking a seeded archive", &e)),
	}
	let Some(mut file) = open_plain(&path)? else {
		return Err(not_plain(spec, "is not a plain file"));
	};
	// The size is read from the open handle first: a file of another size is refused without
	// reading it, as the cheap status does. It is measured again below, on what was read.
	let on_disk = file
		.metadata()
		.map_err(|e| EngineError::io("reading a seeded archive", &e))?
		.len();
	if spec.size_bytes != 0 && on_disk != spec.size_bytes {
		return Err(EngineError::HashMismatch {
			item: spec.name.to_owned(),
			expected: format!("{} bytes", spec.size_bytes),
			found: format!("{on_disk} bytes"),
		});
	}
	let (found, size) = hash_handle(&mut file, cancel)?;
	if !same_file(&file, &path) {
		return Err(not_plain(spec, "changed while it was checked"));
	}
	if spec.size_bytes != 0 && size != spec.size_bytes {
		return Err(EngineError::HashMismatch {
			item: spec.name.to_owned(),
			expected: format!("{} bytes", spec.size_bytes),
			found: format!("{size} bytes"),
		});
	}
	if found != spec.sha256 {
		return Err(EngineError::HashMismatch {
			item: spec.name.to_owned(),
			expected: spec.sha256.to_owned(),
			found,
		});
	}
	Ok(())
}

/// Checks every archive in `specs`, after checking that the seed folder itself is plain.
/// `script` names the script that waits for this check, or is `None` after the scripts.
///
/// # Errors
///
/// The first failure of [`check_seed`]. A `NotPrepared` message also says that `script` was
/// not started.
pub(crate) fn check_seeds(
	engine_root: &Path,
	specs: &[SeedSpec<'_>],
	script: Option<&str>,
	cancel: &AtomicBool,
) -> Result<(), EngineError> {
	ensure_plain_chain(engine_root, &[SEED_DIR])?;
	for spec in specs {
		match (check_seed(engine_root, spec, cancel), script) {
			(Err(EngineError::NotPrepared(d)), Some(script)) => {
				return Err(EngineError::NotPrepared(format!(
					"{d}; {script} was not started so that it cannot download it"
				)));
			}
			(other, _) => other?,
		}
	}
	Ok(())
}

/// SHA-256 of a seeded archive, or `None` when it is missing, not a plain file or unreadable.
/// For the record check of `verify`, which reports the item instead of stopping.
///
/// # Errors
///
/// Only `Cancelled`: a cancel says nothing about the file, so it must not look like damage.
pub(crate) fn hash_if_plain(
	path: &Path,
	cancel: &AtomicBool,
) -> Result<Option<String>, EngineError> {
	match fs::symlink_metadata(path) {
		Ok(meta) if meta.is_file() && !is_link(&meta) => {}
		_ => return Ok(None),
	}
	let Ok(Some(mut file)) = open_plain(path) else {
		return Ok(None);
	};
	match hash_handle(&mut file, cancel) {
		Ok((found, _)) => Ok(same_file(&file, path).then_some(found)),
		Err(EngineError::Cancelled) => Err(EngineError::Cancelled),
		Err(_) => Ok(None),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::hash::sha256_hex;

	const BODY: &[u8] = b"synthetic archive body";

	fn world() -> (tempfile::TempDir, std::path::PathBuf) {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path().join("engine");
		fs::create_dir_all(root.join(SEED_DIR)).unwrap();
		fs::write(root.join(SEED_DIR).join("a.zip"), BODY).unwrap();
		(dir, root)
	}

	fn spec(sha: &str) -> SeedSpec<'_> {
		SeedSpec {
			name: "a",
			file: "a.zip",
			sha256: sha,
			size_bytes: BODY.len() as u64,
		}
	}

	fn code(root: &Path, sha: &str) -> Option<&'static str> {
		check_seed(root, &spec(sha), &AtomicBool::new(false))
			.err()
			.and_then(|e| e.code())
	}

	#[test]
	fn a_right_file_passes() {
		let (_d, root) = world();
		assert_eq!(code(&root, &sha256_hex(BODY)), None);
	}

	#[test]
	fn a_missing_file_is_not_prepared() {
		let (_d, root) = world();
		fs::remove_file(root.join(SEED_DIR).join("a.zip")).unwrap();
		assert_eq!(code(&root, &sha256_hex(BODY)), Some("RF-ENGINE-001"));
	}

	#[test]
	fn a_wrong_size_and_a_wrong_hash_are_hash_mismatches() {
		let (_d, root) = world();
		let file = root.join(SEED_DIR).join("a.zip");
		let sha = sha256_hex(BODY);
		fs::write(&file, b"shorter").unwrap();
		assert_eq!(code(&root, &sha), Some("RF-ENGINE-002"));
		let mut same_size = BODY.to_vec();
		same_size[0] ^= 1;
		fs::write(&file, same_size).unwrap();
		assert_eq!(code(&root, &sha), Some("RF-ENGINE-002"));
	}

	#[test]
	fn a_wrong_size_is_refused_before_the_file_is_hashed() {
		let (_d, root) = world();
		fs::write(root.join(SEED_DIR).join("a.zip"), b"shorter").unwrap();
		// A set cancel flag would stop the hashing at once: a refusal for the size must come first.
		let cancel = AtomicBool::new(true);
		let err = check_seed(&root, &spec(&sha256_hex(BODY)), &cancel).unwrap_err();
		assert_eq!(err.code(), Some("RF-ENGINE-002"), "{err}");
	}

	#[test]
	fn a_cancel_stops_the_hashing_of_a_file_of_the_right_size() {
		let (_d, root) = world();
		let cancel = AtomicBool::new(true);
		let err = check_seed(&root, &spec(&sha256_hex(BODY)), &cancel).unwrap_err();
		assert!(matches!(err, EngineError::Cancelled), "{err}");
	}

	#[test]
	fn a_folder_or_a_special_name_is_not_a_plain_file() {
		let (_d, root) = world();
		let file = root.join(SEED_DIR).join("a.zip");
		fs::remove_file(&file).unwrap();
		fs::create_dir(&file).unwrap();
		assert_eq!(code(&root, &sha256_hex(BODY)), Some("RF-ENGINE-001"));
	}

	#[test]
	fn a_file_link_is_not_a_plain_file() {
		let (dir, root) = world();
		let outside = dir.path().join("outside.zip");
		fs::write(&outside, BODY).unwrap();
		let file = root.join(SEED_DIR).join("a.zip");
		fs::remove_file(&file).unwrap();
		#[cfg(windows)]
		let made = std::os::windows::fs::symlink_file(&outside, &file);
		#[cfg(unix)]
		let made = std::os::unix::fs::symlink(&outside, &file);
		#[cfg(not(any(windows, unix)))]
		let made: std::io::Result<()> = Err(std::io::Error::other("no links"));
		if made.is_err() {
			eprintln!("skipped: cannot create a file link here");
			assert!(std::env::var_os("CI").is_none());
			return;
		}
		assert_eq!(code(&root, &sha256_hex(BODY)), Some("RF-ENGINE-001"));
	}

	#[test]
	fn a_hard_link_to_the_right_bytes_is_a_plain_file() {
		let (dir, root) = world();
		let outside = dir.path().join("outside.zip");
		fs::write(&outside, BODY).unwrap();
		let file = root.join(SEED_DIR).join("a.zip");
		fs::remove_file(&file).unwrap();
		fs::hard_link(&outside, &file).unwrap();
		assert_eq!(code(&root, &sha256_hex(BODY)), None);
	}

	#[test]
	fn the_message_names_the_step_and_holds_no_path() {
		let (dir, root) = world();
		fs::remove_file(root.join(SEED_DIR).join("a.zip")).unwrap();
		let sha = sha256_hex(BODY);
		let err = check_seeds(
			&root,
			&[spec(&sha)],
			Some("the setup script"),
			&AtomicBool::new(false),
		)
		.unwrap_err();
		let text = err.to_string();
		assert!(text.contains("the setup script was not started"), "{text}");
		assert!(
			!text.contains(&dir.path().to_string_lossy().into_owned()),
			"{text}"
		);
		assert!(!text.to_lowercase().contains("offline"), "{text}");
	}

	#[test]
	fn the_check_after_the_scripts_does_not_say_that_a_script_was_not_started() {
		let (_d, root) = world();
		fs::remove_file(root.join(SEED_DIR).join("a.zip")).unwrap();
		let sha = sha256_hex(BODY);
		let err = check_seeds(&root, &[spec(&sha)], None, &AtomicBool::new(false)).unwrap_err();
		let text = err.to_string();
		assert!(!text.contains("not started"), "{text}");
	}

	#[test]
	fn a_linked_seed_folder_is_refused() {
		let (dir, root) = world();
		let real = dir.path().join("real-downloads");
		fs::rename(root.join(SEED_DIR), &real).unwrap();
		#[cfg(windows)]
		let made = {
			let cmd = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default())
				.join("System32")
				.join("cmd.exe");
			std::process::Command::new(cmd)
				.args(["/C", "mklink", "/J"])
				.arg(root.join(SEED_DIR))
				.arg(&real)
				.stdout(std::process::Stdio::null())
				.stderr(std::process::Stdio::null())
				.status()
				.is_ok_and(|s| s.success())
		};
		#[cfg(unix)]
		let made = std::os::unix::fs::symlink(&real, root.join(SEED_DIR)).is_ok();
		#[cfg(not(any(windows, unix)))]
		let made = false;
		if !made {
			eprintln!("skipped: cannot create a folder link here");
			assert!(std::env::var_os("CI").is_none());
			return;
		}
		let sha = sha256_hex(BODY);
		let err = check_seeds(
			&root,
			&[spec(&sha)],
			Some("a script"),
			&AtomicBool::new(false),
		)
		.unwrap_err();
		assert_eq!(err.code(), Some("RF-IO-001"));
		// The text must be true for this caller too: nothing here is per game or a removal.
		let text = err.to_string();
		assert!(!text.contains("per-game"), "{text}");
		assert!(!text.contains("removed"), "{text}");
	}

	#[test]
	fn hash_if_plain_hides_nothing_it_cannot_hash() {
		let (_d, root) = world();
		let file = root.join(SEED_DIR).join("a.zip");
		let cancel = AtomicBool::new(false);
		assert_eq!(
			hash_if_plain(&file, &cancel).unwrap(),
			Some(sha256_hex(BODY))
		);
		fs::remove_file(&file).unwrap();
		assert_eq!(hash_if_plain(&file, &cancel).unwrap(), None);
	}
}
