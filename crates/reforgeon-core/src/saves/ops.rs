//! The saves operations: the game lock, the backup itself, retention and the guarded removal
//! of a backup directory. Every function here that changes `saves/` takes a [`LockGuard`] as
//! proof that the game lock is held; none of them takes the lock a second time.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use reforgeon_disc::GameId;

use super::manifest::{
	BackupFile, BackupManifest, DirMismatch, MANIFEST_FILE, MANIFEST_VERSION, compare_dir,
};
use super::names::{BackupId, fold, plain_save_name};
use super::paths::{bounded, invalid_file, is_inside, open_regular, require_local_disk, user_path};
use super::scan::{ScannedFile, scan_saves};
use super::{
	BackupReason, BackupSummary, CARD_FILE, DeleteSummary, ExportSummary, ImportSummary,
	MAX_BACKUP_BYTES, MAX_BACKUP_FILES, MAX_MANIFEST_BYTES, MAX_SAVE_FILE_BYTES, RestoreSummary,
};
use crate::atomic::STALE_TEMP_AGE;
use crate::atomic::copy::{
	CommitMode, CopyOps, RealCopyOps, commit_staged_with, copy_atomic_with, copy_staged_with,
};
use crate::core::Services;
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::layout::create_private_dir;
use crate::locks::{LockGuard, LockManager, LockName};
use crate::scan::is_link;
use crate::time::utc_now;
use crate::user_path::PathUse;
use sha2::{Digest, Sha256};

/// Entries of one backup directory that `remove_backup_dir` is willing to look at.
const MAX_REMOVE_ENTRIES: usize = MAX_BACKUP_FILES + 16;

#[cfg_attr(
	not(feature = "test-support"),
	allow(clippy::unused_self, reason = "only the test seam reads self")
)]
impl Services {
	/// The file operations of the saves code: the real ones, or the test seam.
	pub(crate) fn saves_ops(&self) -> &dyn CopyOps {
		#[cfg(feature = "test-support")]
		if let Some(hooked) = &self.saves_faults {
			return hooked;
		}
		&RealCopyOps
	}

	/// The current time, RFC 3339 UTC.
	pub(crate) fn saves_now(&self) -> String {
		#[cfg(feature = "test-support")]
		if let Some(t) = self.saves_faults.as_ref().and_then(|f| f.0.clock()) {
			return t;
		}
		utc_now()
	}

	fn saves_stale_age(&self) -> Duration {
		#[cfg(feature = "test-support")]
		if let Some(age) = self.saves_faults.as_ref().and_then(|f| f.0.stale_age()) {
			return age;
		}
		STALE_TEMP_AGE
	}

	fn saves_dir_created(&self, dir: &Path) {
		#[cfg(feature = "test-support")]
		if let Some(f) = &self.saves_faults {
			f.0.after_dir_created(dir);
		}
		#[cfg(not(feature = "test-support"))]
		let _ = dir;
	}

	/// Opens a source file through [`open_regular`] and returns a reader cut off at `cap + 1`.
	pub(crate) fn saves_open(
		&self,
		path: &Path,
		name: &str,
		cap: u64,
	) -> Result<(Box<dyn Read>, u64), CoreError> {
		#[cfg(feature = "test-support")]
		if let Some(f) = &self.saves_faults {
			f.0.before_open(name)
				.map_err(|e| CoreError::from_io(&e, "open the file"))?;
		}
		let (file, len) = open_regular(path, cap)?;
		let reader: Box<dyn Read> = Box::new(bounded(file, cap));
		#[cfg(feature = "test-support")]
		let reader = match &self.saves_faults {
			Some(f) => f.0.wrap_reader(name, reader),
			None => reader,
		};
		#[cfg(not(feature = "test-support"))]
		let _ = name;
		Ok((reader, len))
	}
}

/// `RF-LIB-006` with the detail every refusal while a job holds the game uses.
pub(crate) fn job_active() -> CoreError {
	CoreError::library(ErrorCode::LIB_CONFLICT, "a job is active for this game")
		.with_detail("job active")
}

/// Takes the game lock with a zero timeout (D-2). The game must be in the library.
///
/// # Errors
/// `RF-LIB-001` for an unknown game; `RF-LIB-006` (detail `job active`) while another job or
/// process holds the lock; an `RF-IO-*` code when the lock file cannot be opened.
pub(crate) fn lock_game(svc: &Services, game: &GameId) -> Result<LockGuard, CoreError> {
	svc.library.get(game)?;
	LockManager::new(&svc.layout)
		.with_timeout(Duration::ZERO)
		.acquire(&LockName::Game(game.clone()))
		.map_err(|e| {
			let busy = e.code() == Some(ErrorCode::LIB_CONFLICT.as_str())
				&& e.detail().is_some_and(|d| d.starts_with("timed out"));
			if busy { job_active() } else { e }
		})
}

/// The files a backup holds: the regular, plainly named files of `saves/` (D-6), or only
/// `only` for a `pre-delete` backup (D-19, where the caps on the other files do not matter).
///
/// # Errors
/// `RF-SAVE-001` when there is nothing to back up; `RF-IO-007` when a cap is exceeded, two
/// names are equal after the case-fold, or `backups` is not a directory.
fn collect_files(
	svc: &Services,
	game: &GameId,
	only: Option<&str>,
) -> Result<Vec<ScannedFile>, CoreError> {
	let scan = scan_saves(&svc.layout.saves_dir(game))?;
	if scan.backups_not_a_directory {
		return Err(invalid_file("backups is not a directory"));
	}
	let mut files = scan.files;
	if let Some(name) = only {
		files.retain(|f| f.name == name);
		if files.is_empty() {
			return Err(CoreError::library(
				ErrorCode::SAVE_NOT_FOUND,
				"no such save file to back up",
			));
		}
		return Ok(files);
	}
	if scan.truncated {
		return Err(invalid_file("too many entries in the saves folder"));
	}
	if files.is_empty() {
		return Err(CoreError::library(
			ErrorCode::SAVE_NOT_FOUND,
			"there is no save file to back up",
		));
	}
	if files.len() > MAX_BACKUP_FILES {
		return Err(invalid_file(
			"more than 64 files; export the files to keep, then delete the large ones",
		));
	}
	let mut total: u64 = 0;
	for f in &files {
		if f.size > MAX_SAVE_FILE_BYTES {
			return Err(invalid_file(
				"a file is over the size cap; export the files to keep, then delete the large ones",
			));
		}
		total = total.saturating_add(f.size);
	}
	if total > MAX_BACKUP_BYTES {
		return Err(invalid_file(
			"the files are over the total size cap; export the files to keep, then delete the large ones",
		));
	}
	let mut folded: Vec<String> = files.iter().map(|f| fold(&f.name)).collect();
	folded.sort();
	if folded.windows(2).any(|w| w[0] == w[1]) {
		return Err(invalid_file("names differ only by case"));
	}
	files.sort_by(|a, b| a.name.cmp(&b.name));
	Ok(files)
}

/// The identifier of the next backup (D-5): the clock's second, or the next suffix when that
/// second is not later than the newest id, so a new backup always sorts last.
fn next_backup_id(backups: &Path, now: &str) -> Result<BackupId, CoreError> {
	let mut newest: Option<BackupId> = None;
	for entry in fs::read_dir(backups).map_err(|e| CoreError::from_io(&e, "read the backups"))? {
		let entry = entry.map_err(|e| CoreError::from_io(&e, "read the backups"))?;
		if let Some(id) = entry
			.file_name()
			.to_str()
			.and_then(|n| BackupId::parse(n).ok())
			&& newest.as_ref().is_none_or(|n| id > *n)
		{
			newest = Some(id);
		}
	}
	let candidate = BackupId::from_utc(now, 1)?;
	match newest {
		Some(n) if candidate.stamp() <= n.stamp() => n
			.next_in_second()
			.ok_or_else(|| invalid_file("backup id space exhausted")),
		_ => Ok(candidate),
	}
}

fn create_new_private_dir(path: &Path) -> std::io::Result<()> {
	#[cfg(unix)]
	{
		use std::os::unix::fs::DirBuilderExt;
		fs::DirBuilder::new().mode(0o700).create(path)
	}
	#[cfg(not(unix))]
	{
		fs::DirBuilder::new().create(path)
	}
}

/// Backs up the files of `saves/` into a new `backups/<BackupId>/` and writes the manifest
/// last. Never prunes (D-10). A failure removes the directory it began.
///
/// # Errors
/// `RF-SAVE-001` when there is no file; `RF-IO-007` for a cap, a name collision or an
/// exhausted id space; the `RF-IO-*` codes of the copy.
pub(crate) fn backup_locked(
	svc: &Services,
	game: &GameId,
	lock: &LockGuard,
	reason: BackupReason,
	build_id: Option<&str>,
	only: Option<&str>,
) -> Result<BackupSummary, CoreError> {
	let files = collect_files(svc, game, only)?;
	let saves = svc.layout.saves_dir(game);
	let backups = svc.layout.backups_dir(game);
	create_private_dir(&backups)
		.map_err(|e| CoreError::from_io(&e, "create the backups folder"))?;
	let now = svc.saves_now();
	let id = next_backup_id(&backups, &now)?;
	let dir = backups.join(id.to_string());
	create_new_private_dir(&dir).map_err(|e| CoreError::from_io(&e, "create the backup folder"))?;
	svc.saves_dir_created(&dir);
	let made = fill_backup(svc, game, &saves, &dir, &id, &now, reason, build_id, &files);
	if made.is_err() {
		// Best effort: a crash leaves the directory for the stale-backup step of `prune`.
		let _ = remove_backup_dir(lock, &dir);
	}
	made
}

#[expect(
	clippy::too_many_arguments,
	reason = "one step of the backup with its fixed inputs"
)]
fn fill_backup(
	svc: &Services,
	game: &GameId,
	saves: &Path,
	dir: &Path,
	id: &BackupId,
	now: &str,
	reason: BackupReason,
	build_id: Option<&str>,
	files: &[ScannedFile],
) -> Result<BackupSummary, CoreError> {
	let ops = svc.saves_ops();
	let mut copied = Vec::with_capacity(files.len());
	let mut total: u64 = 0;
	for file in files {
		let (mut reader, _len) =
			svc.saves_open(&saves.join(&file.name), &file.name, MAX_SAVE_FILE_BYTES)?;
		let (size, sha256) =
			copy_atomic_with(ops, &mut reader, &dir.join(&file.name), MAX_SAVE_FILE_BYTES)?;
		total = total.saturating_add(size);
		if total > MAX_BACKUP_BYTES {
			return Err(invalid_file("the files grew over the total size cap"));
		}
		copied.push(BackupFile {
			name: file.name.clone(),
			size,
			sha256,
		});
	}
	let manifest = BackupManifest {
		schema_version: MANIFEST_VERSION,
		backup_id: id.clone(),
		created_at: now.to_owned(),
		reason,
		game_id: game.to_string(),
		build_id: build_id.map(str::to_owned),
		files: copied.clone(),
		extra: crate::schema::Extra::new(),
	};
	let mut bytes = serde_json::to_vec_pretty(&manifest).map_err(|_| {
		CoreError::storage(
			ErrorCode::IO_ATOMIC_WRITE,
			"the manifest could not be written",
		)
	})?;
	bytes.push(b'\n');
	// Staged and committed create-new: never `write_versioned`, which would keep a `.bak`.
	let staged = copy_staged_with(ops, &mut Cursor::new(bytes), dir, MAX_MANIFEST_BYTES)?;
	commit_staged_with(ops, staged, &dir.join(MANIFEST_FILE), CommitMode::CreateNew)?;
	Ok(BackupSummary {
		backup_id: id.clone(),
		reason,
		created_at: now.to_owned(),
		files: copied,
		pruned: Vec::new(),
	})
}

fn escape(why: &'static str) -> CoreError {
	CoreError::storage(ErrorCode::IO_ESCAPE, why)
}

/// Copies one save file to a path the user chose (D-9, D-17, D-22, D-23).
///
/// # Errors
/// `RF-IO-004` for a refused path, a name that fails the plain-name rule, or a destination
/// inside the data directory; `RF-LIB-001`, `RF-LIB-006`; `RF-SAVE-001` for an unknown name;
/// `RF-SAVE-002` when the destination exists and `overwrite` is not set (or appeared meanwhile);
/// `RF-IO-007` when the destination is not a regular file; `RF-IO-003` on a full disk.
pub(crate) fn export(
	svc: &Services,
	game: &GameId,
	name: &str,
	destination: &Path,
	overwrite: bool,
) -> Result<ExportSummary, CoreError> {
	let dest = user_path(destination, PathUse::Create)?;
	plain_save_name(name)?;
	let _lock = lock_game(svc, game)?;
	let scan = scan_saves(&svc.layout.saves_dir(game))?;
	if !scan.files.iter().any(|f| f.name == name) {
		return Err(CoreError::library(
			ErrorCode::SAVE_NOT_FOUND,
			"no such save file",
		));
	}

	let file_name = dest
		.file_name()
		.ok_or_else(|| escape("the destination has no file name"))?
		.to_owned();
	let parent = dest
		.parent()
		.ok_or_else(|| escape("the destination has no folder"))?;
	let canonical_parent = fs::canonicalize(parent)
		.map_err(|e| CoreError::from_io(&e, "resolve the destination folder"))?;
	require_local_disk(&canonical_parent)?;
	let data = fs::canonicalize(svc.layout.root())
		.map_err(|e| CoreError::from_io(&e, "resolve the data folder"))?;
	if is_inside(&canonical_parent, &data) {
		return Err(escape("the destination is inside the data folder"));
	}
	let target = canonical_parent.join(&file_name);
	let mode = match fs::symlink_metadata(&target) {
		Ok(m) if is_link(&m) || !m.is_file() => {
			return Err(invalid_file("the destination is not a regular file"));
		}
		Ok(_) if !overwrite => {
			return Err(CoreError::library(
				ErrorCode::SAVE_EXISTS,
				"the destination already exists",
			));
		}
		Ok(_) => CommitMode::Replace,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
			if overwrite {
				CommitMode::Replace
			} else {
				CommitMode::CreateNew
			}
		}
		Err(e) => return Err(CoreError::from_io(&e, "inspect the destination")),
	};

	let ops = svc.saves_ops();
	let (mut reader, _len) = svc.saves_open(
		&svc.layout.saves_dir(game).join(name),
		name,
		MAX_SAVE_FILE_BYTES,
	)?;
	let staged = copy_staged_with(ops, &mut reader, &canonical_parent, MAX_SAVE_FILE_BYTES)?;
	// A component swapped after the first check moves the temporary file elsewhere.
	let staged_parent = staged.temp_path().parent().map(fs::canonicalize);
	if !matches!(&staged_parent, Some(Ok(p)) if *p == canonical_parent) {
		return Err(escape("the destination folder changed during the copy"));
	}
	let temp_name = staged
		.temp_path()
		.file_name()
		.map_or_default(|n| n.to_string_lossy().into_owned());
	let (size, sha256) = (staged.size(), staged.sha256().to_owned());
	commit_staged_with(ops, staged, &target, mode).map_err(|e| {
		if e.detail().is_none() {
			e.with_detail(format!(
				"a temporary file named {temp_name} may remain; delete it"
			))
		} else {
			e
		}
	})?;
	Ok(ExportSummary {
		name: name.to_owned(),
		size,
		sha256,
	})
}

/// Replaces the card with a file the user chose, after backing up the current one (D-7,
/// D-23, D-24).
///
/// # Errors
/// `RF-IO-004` for a refused path; `RF-IO-001` family when the source is missing;
/// `RF-IO-007` for a source that is not a regular file, a link, empty, over the cap, or a
/// size the card policy does not accept (nothing changes); `RF-LIB-001`, `RF-LIB-006`; the
/// errors of the pre-import backup, which abort the import; `RF-IO-*` when the copy fails
/// (the old card stays).
pub(crate) fn import(
	svc: &Services,
	game: &GameId,
	source: &Path,
) -> Result<ImportSummary, CoreError> {
	let src = user_path(source, PathUse::Read)?;
	let policy = &svc.card_policy;
	let (mut reader, len) = svc.saves_open(&src, CARD_FILE, policy.max_bytes)?;
	check_card_size(policy, len, true)?;
	let lock = lock_game(svc, game)?;

	let saves = svc.layout.saves_dir(game);
	let card = saves.join(CARD_FILE);
	let backup = match fs::symlink_metadata(&card) {
		Ok(m) if is_link(&m) || !m.is_file() => {
			return Err(invalid_file("the current card is not a regular file"));
		}
		Ok(_) => Some(backup_locked(
			svc,
			game,
			&lock,
			BackupReason::PreImport,
			None,
			None,
		)?),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
		Err(e) => return Err(CoreError::from_io(&e, "inspect the current card")),
	};
	create_private_dir(&saves).map_err(|e| CoreError::from_io(&e, "create the saves folder"))?;
	let ops = svc.saves_ops();
	let staged = copy_staged_with(ops, &mut reader, &saves, policy.max_bytes)?;
	// The file may have changed since it was opened: the policy applies to what was copied.
	check_card_size(policy, staged.size(), true)?;
	let (size, sha256) = (staged.size(), staged.sha256().to_owned());
	commit_staged_with(ops, staged, &card, CommitMode::Replace)?;

	let previous_backup = backup.as_ref().map(|b| b.backup_id.clone());
	let pruned = previous_backup.as_ref().map_or_else(Vec::new, |id| {
		prune(svc, game, &lock, std::slice::from_ref(id)).removed
	});
	Ok(ImportSummary {
		name: CARD_FILE.to_owned(),
		size,
		sha256,
		previous_backup,
		pruned,
	})
}

/// The card policy applied to a size (D-7): not empty when `nonempty` is set, and one of the
/// accepted sizes when the policy lists any.
///
/// # Errors
/// `RF-IO-007`.
pub(crate) fn check_card_size(
	policy: &super::CardPolicy,
	size: u64,
	nonempty: bool,
) -> Result<(), CoreError> {
	if size > policy.max_bytes {
		return Err(invalid_file("the file is over the size cap"));
	}
	if nonempty && size == 0 {
		return Err(invalid_file("the file is empty"));
	}
	if let Some(accepted) = &policy.accepted_sizes
		&& !accepted.contains(&size)
	{
		return Err(invalid_file("the size is not one the card policy accepts"));
	}
	Ok(())
}

fn damaged(why: &str) -> CoreError {
	CoreError::library(
		ErrorCode::LIB_STORED_FILE,
		"the backup is damaged and is not restored from",
	)
	.with_detail(why)
}

fn mismatch(why: &str) -> CoreError {
	CoreError::library(
		ErrorCode::SAVE_BACKUP_MISMATCH,
		"the backup does not match its manifest",
	)
	.with_detail(why)
}

/// Size and SHA-256 of a file, read through the bounded open.
fn hash_file(svc: &Services, path: &Path, name: &str) -> Result<(u64, String), CoreError> {
	let (mut reader, _len) = svc.saves_open(path, name, MAX_SAVE_FILE_BYTES)?;
	let mut hasher = Sha256::new();
	let mut buffer = vec![0_u8; crate::atomic::copy::COPY_CHUNK];
	let mut total: u64 = 0;
	loop {
		let n = match reader.read(&mut buffer) {
			Ok(0) => break,
			Ok(n) => n,
			Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
			Err(e) => return Err(CoreError::from_io(&e, "read the backup")),
		};
		total = total.saturating_add(n as u64);
		if total > MAX_SAVE_FILE_BYTES {
			return Err(invalid_file("the file is over the size cap"));
		}
		hasher.update(&buffer[..n]);
	}
	Ok((total, crate::patches::hex_lower(&hasher.finalize())))
}

/// The D-15 pre-checks on the current `saves/`: a manifest name that exists as anything but
/// a regular file, or that differs from an existing name only by case, refuses the restore.
fn check_restore_targets(saves: &Path, manifest: &BackupManifest) -> Result<(), CoreError> {
	let entries = match fs::read_dir(saves) {
		Ok(e) => e,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
		Err(e) => return Err(CoreError::from_io(&e, "read the saves folder")),
	};
	let wanted: Vec<(&str, String)> = manifest
		.files
		.iter()
		.map(|f| (f.name.as_str(), fold(&f.name)))
		.collect();
	for (count, entry) in entries.enumerate() {
		if count >= crate::saves::MAX_SCANNED_ENTRIES {
			return Err(invalid_file("too many entries in the saves folder"));
		}
		let entry = entry.map_err(|e| CoreError::from_io(&e, "read the saves folder"))?;
		let existing = entry.file_name().to_string_lossy().into_owned();
		let folded = fold(&existing);
		for (name, wanted_fold) in &wanted {
			if *wanted_fold != folded {
				continue;
			}
			if existing != *name {
				return Err(invalid_file(
					"a name differs from an existing one only by case",
				));
			}
			let regular =
				fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_file() && !is_link(&m));
			if !regular {
				return Err(invalid_file(
					"a name exists in the saves folder as a directory, a link or a special file",
				));
			}
		}
	}
	Ok(())
}

/// Restores a backup over the current files (D-15): every file of the manifest replaces the
/// current one of the same name, files not in the backup stay, and the current files are
/// backed up first with reason `pre-restore`.
///
/// # Errors
/// `RF-LIB-001`, `RF-LIB-006`; `RF-SAVE-001` for an unknown id; `RF-LIB-003` for a damaged
/// backup; `RF-IO-004` for a manifest name that is not plain; `RF-SAVE-003` when a file is
/// missing or does not match; `RF-IO-007` for the D-15 pre-checks and over-cap files; the
/// `RF-IO-005` of a failing rename carries `previous_backup` and the count already renamed.
pub(crate) fn restore(
	svc: &Services,
	game: &GameId,
	id: &BackupId,
) -> Result<RestoreSummary, CoreError> {
	let lock = lock_game(svc, game)?;
	require_real_backups(&svc.layout.backups_dir(game))?;
	let dir = svc.layout.backup_dir(game, id);
	match fs::symlink_metadata(&dir) {
		Ok(m) if m.is_dir() && !is_link(&m) => {}
		Ok(_) => return Err(damaged("the backup is not a real directory")),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
			return Err(CoreError::library(
				ErrorCode::SAVE_NOT_FOUND,
				"no such backup",
			));
		}
		Err(e) => return Err(CoreError::from_io(&e, "inspect the backup")),
	}
	if has_no_manifest(&dir) {
		return Err(damaged("the backup has no manifest"));
	}
	let manifest = BackupManifest::read(&dir, id, game.as_str())?;
	match compare_dir(&dir, &manifest) {
		Ok(_) => {}
		Err(DirMismatch::Altered) => {
			return Err(mismatch("a listed file is missing or has another size"));
		}
		Err(DirMismatch::Extra) => return Err(damaged("the backup holds an unlisted entry")),
	}
	for file in &manifest.files {
		let (size, sha256) = hash_file(svc, &dir.join(&file.name), &file.name)?;
		if size != file.size || sha256 != file.sha256 {
			return Err(mismatch("a listed file does not match its size or SHA-256"));
		}
	}

	let saves = svc.layout.saves_dir(game);
	check_restore_targets(&saves, &manifest)?;
	let scan = scan_saves(&saves)?;
	let current: Vec<String> = scan.files.iter().map(|f| f.name.clone()).collect();
	let previous = if current.is_empty() {
		None
	} else {
		Some(backup_locked(
			svc,
			game,
			&lock,
			BackupReason::PreRestore,
			None,
			None,
		)?)
	};
	let previous_id = previous.as_ref().map(|b| b.backup_id.clone());
	create_private_dir(&saves).map_err(|e| CoreError::from_io(&e, "create the saves folder"))?;

	let ops = svc.saves_ops();
	let mut staged = Vec::with_capacity(manifest.files.len());
	for file in &manifest.files {
		let (mut reader, _len) =
			svc.saves_open(&dir.join(&file.name), &file.name, MAX_SAVE_FILE_BYTES)?;
		let copy = copy_staged_with(ops, &mut reader, &saves, MAX_SAVE_FILE_BYTES)?;
		if copy.size() != file.size || copy.sha256() != file.sha256 {
			return Err(mismatch("a staged file does not match the manifest"));
		}
		staged.push((file.name.clone(), copy));
	}
	let total = staged.len();
	for (done, (name, copy)) in staged.into_iter().enumerate() {
		if let Err(e) = commit_staged_with(ops, copy, &saves.join(&name), CommitMode::Replace) {
			let how = previous_id.as_ref().map_or_else(
				|| "no previous backup was needed".to_owned(),
				|p| format!("previous_backup {p}"),
			);
			return Err(e.with_detail(format!("{how}; {done} of {total} files already restored")));
		}
	}

	let restored: Vec<String> = manifest.files.iter().map(|f| f.name.clone()).collect();
	let mut kept: Vec<String> = current
		.into_iter()
		.filter(|n| !restored.contains(n))
		.collect();
	kept.sort();
	let mut protected = vec![id.clone()];
	protected.extend(previous_id.clone());
	let pruned = prune(svc, game, &lock, &protected).removed;
	Ok(RestoreSummary {
		backup_id: id.clone(),
		restored,
		kept,
		previous_backup: previous_id,
		pruned,
	})
}

/// Deletes one save file or one backup (D-9, D-13, D-16, D-19): the confirmation must repeat
/// the name, a save file is backed up first with reason `pre-delete` (only that file, and
/// skipped only when the file itself is over the size cap), and a backup directory goes
/// through the guarded removal.
///
/// # Errors
/// `RF-CFG-004` when the confirmation differs or a backup id is malformed; `RF-IO-004` for a
/// name that fails the plain-name rule; `RF-LIB-001`, `RF-LIB-006`; `RF-SAVE-001` for an
/// unknown name or backup; `RF-IO-007` for a backup directory that is a link or holds a real
/// subdirectory; the errors of the pre-delete backup, which abort the deletion.
pub(crate) fn delete(
	svc: &Services,
	game: &GameId,
	name: &str,
	confirmed_name: &str,
) -> Result<DeleteSummary, CoreError> {
	if name != confirmed_name {
		return Err(CoreError::config(
			ErrorCode::CFG_USAGE,
			"the confirmation does not repeat the name to delete",
		));
	}
	if let Some(rest) = name.strip_prefix("backups/") {
		let id = BackupId::parse(rest)?;
		let lock = lock_game(svc, game)?;
		return delete_backup(svc, game, &lock, &id, name);
	}
	plain_save_name(name)?;
	let lock = lock_game(svc, game)?;
	delete_file(svc, game, &lock, name)
}

fn delete_backup(
	svc: &Services,
	game: &GameId,
	lock: &LockGuard,
	id: &BackupId,
	name: &str,
) -> Result<DeleteSummary, CoreError> {
	let dir = svc.layout.backup_dir(game, id);
	match fs::symlink_metadata(&dir) {
		Ok(_) => {}
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
			return Err(CoreError::library(
				ErrorCode::SAVE_NOT_FOUND,
				"no such backup",
			));
		}
		Err(e) => return Err(CoreError::from_io(&e, "inspect the backup")),
	}
	remove_backup_dir(lock, &dir)?;
	Ok(DeleteSummary {
		deleted: name.to_owned(),
		backup: None,
	})
}

fn delete_file(
	svc: &Services,
	game: &GameId,
	lock: &LockGuard,
	name: &str,
) -> Result<DeleteSummary, CoreError> {
	let scan = scan_saves(&svc.layout.saves_dir(game))?;
	let Some(file) = scan.files.iter().find(|f| f.name == name) else {
		return Err(CoreError::library(
			ErrorCode::SAVE_NOT_FOUND,
			"no such save file",
		));
	};
	let backup = if file.size > MAX_SAVE_FILE_BYTES {
		None
	} else {
		Some(backup_locked(
			svc,
			game,
			lock,
			BackupReason::PreDelete,
			None,
			Some(name),
		)?)
	};
	fs::remove_file(svc.layout.saves_dir(game).join(name))
		.map_err(|e| CoreError::from_io(&e, "delete the save file"))?;
	let backup_id = backup.map(|b| b.backup_id);
	if let Some(id) = &backup_id {
		prune(svc, game, lock, std::slice::from_ref(id));
	}
	Ok(DeleteSummary {
		deleted: name.to_owned(),
		backup: backup_id,
	})
}

/// The newest backup that `list` would show as not damaged, for the hint of a refused run.
pub(crate) fn newest_valid_backup(svc: &Services, game: &GameId) -> Option<BackupId> {
	let scan = scan_saves(&svc.layout.saves_dir(game)).ok()?;
	let mut backups = scan.backups;
	backups.sort_by(|a, b| b.0.cmp(&a.0));
	backups.into_iter().find_map(|(id, dir)| {
		let manifest = BackupManifest::read(&dir, &id, game.as_str()).ok()?;
		compare_dir(&dir, &manifest).ok().map(|_| id)
	})
}

/// True when a readable `pre-run` backup already names `build_id` (D-11).
pub(crate) fn has_pre_run_backup(svc: &Services, game: &GameId, build_id: &str) -> bool {
	let Ok(scan) = scan_saves(&svc.layout.saves_dir(game)) else {
		return false;
	};
	scan.backups.iter().any(|(id, dir)| {
		BackupManifest::read(dir, id, game.as_str()).is_ok_and(|m| {
			m.reason == BackupReason::PreRun && m.build_id.as_deref() == Some(build_id)
		})
	})
}

/// What a prune step did.
#[derive(Debug, Default)]
pub(crate) struct PruneReport {
	/// Backups removed, oldest first.
	pub(crate) removed: Vec<BackupId>,
	/// Backups that could not be removed; the operation that called still succeeded.
	pub(crate) failed: Vec<(BackupId, CoreError)>,
}

/// How many backups to keep. `None` when the settings cannot be read: the user may have chosen
/// more than the default, so nothing is deleted for the limit then (BUG-016).
fn retention(svc: &Services, game: &GameId) -> Option<usize> {
	svc.settings
		.get("saves.backup_retention", Some(game))
		.ok()
		.and_then(|v| v.value.as_u64())
		.and_then(|n| usize::try_from(n).ok())
		.map(|n| n.clamp(1, 100))
}

fn has_no_manifest(dir: &Path) -> bool {
	matches!(
		fs::symlink_metadata(dir.join(MANIFEST_FILE)),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound
	)
}

fn is_older_than(dir: &Path, age: Duration) -> bool {
	fs::symlink_metadata(dir)
		.and_then(|m| m.modified())
		.ok()
		.and_then(|m| SystemTime::now().duration_since(m).ok())
		.is_some_and(|d| d > age)
}

/// Removes incomplete backup directories (no manifest at all, older than the stale age) and
/// then the oldest backups beyond the retention limit (D-10, D-16). Protected ids are never
/// removed, and the newest `limit` backups stay as well. Only real directories whose name is a [`BackupId`]
/// are considered. A failure on one backup is reported and does not stop the others.
pub(crate) fn prune(
	svc: &Services,
	game: &GameId,
	lock: &LockGuard,
	protected: &[BackupId],
) -> PruneReport {
	let mut report = PruneReport::default();
	let backups = svc.layout.backups_dir(game);
	if require_real_backups(&backups).is_err() {
		return report;
	}
	let Ok(entries) = fs::read_dir(&backups) else {
		return report;
	};
	let mut live: Vec<(BackupId, PathBuf)> = Vec::new();
	let stale_age = svc.saves_stale_age();
	let mut incomplete: Vec<(BackupId, PathBuf)> = Vec::new();
	for entry in entries.flatten() {
		let Some(id) = entry
			.file_name()
			.to_str()
			.and_then(|n| BackupId::parse(n).ok())
		else {
			continue;
		};
		let dir = entry.path();
		let real_dir = fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !is_link(&m));
		if !real_dir {
			continue;
		}
		if !protected.contains(&id) && has_no_manifest(&dir) && is_older_than(&dir, stale_age) {
			incomplete.push((id, dir));
		} else {
			live.push((id, dir));
		}
	}
	incomplete.sort_by(|a, b| a.0.cmp(&b.0));
	for (id, dir) in incomplete {
		match remove_backup_dir(lock, &dir) {
			Ok(()) => report.removed.push(id),
			Err(e) => report.failed.push((id, e)),
		}
	}
	live.sort_by(|a, b| a.0.cmp(&b.0));
	// The newest `limit` backups stay, and so does every protected one, so the total can
	// exceed the limit (D-10).
	let Some(limit) = retention(svc, game) else {
		return report;
	};
	let excess = live.len().saturating_sub(limit);
	for (id, dir) in live.into_iter().take(excess) {
		if protected.contains(&id) {
			continue;
		}
		match remove_backup_dir(lock, &dir) {
			Ok(()) => report.removed.push(id),
			Err(e) => report.failed.push((id, e)),
		}
	}
	report
}

/// Refuses a `backups` folder that is a link or not a directory: what lies behind it is
/// outside the data directory. A missing folder passes; the caller reports what it misses.
fn require_real_backups(backups: &Path) -> Result<(), CoreError> {
	match fs::symlink_metadata(backups) {
		Ok(m) if m.is_dir() && !is_link(&m) => Ok(()),
		Ok(_) => Err(invalid_file("backups is not a directory")),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
		Err(e) => Err(CoreError::from_io(&e, "inspect the backups")),
	}
}

/// Removes one backup directory without following a link and without recursion (D-16): the
/// direct entries are listed with `symlink_metadata`; a real subdirectory stops the removal
/// before anything is touched; the manifest goes first (so a half-removed backup reads as
/// damaged), then files, then links (the link itself, never its target), the directory last.
///
/// The [`LockGuard`] is the proof that the game lock is held.
///
/// # Errors
/// `RF-IO-007` when `dir` or its parent is a link or not a directory, or `dir` holds a real subdirectory
/// (detail `unexpected directory in backup`); an `RF-IO-*` code when a removal fails.
pub(crate) fn remove_backup_dir(_lock: &LockGuard, dir: &Path) -> Result<(), CoreError> {
	if let Some(backups) = dir.parent() {
		require_real_backups(backups)?;
	}
	let meta =
		fs::symlink_metadata(dir).map_err(|e| CoreError::from_io(&e, "inspect the backup"))?;
	if is_link(&meta) || !meta.is_dir() {
		return Err(invalid_file("the backup is not a real directory"));
	}
	let mut entries: Vec<(PathBuf, bool)> = Vec::new();
	for (count, entry) in fs::read_dir(dir)
		.map_err(|e| CoreError::from_io(&e, "read the backup"))?
		.enumerate()
	{
		if count >= MAX_REMOVE_ENTRIES {
			return Err(invalid_file("unexpected content in backup"));
		}
		let entry = entry.map_err(|e| CoreError::from_io(&e, "read the backup"))?;
		let path = entry.path();
		let kind = fs::symlink_metadata(&path)
			.map_err(|e| CoreError::from_io(&e, "inspect the backup"))?;
		if kind.is_dir() && !is_link(&kind) {
			return Err(invalid_file("unexpected directory in backup"));
		}
		entries.push((path, is_link(&kind)));
	}
	entries.sort_by_key(|(p, _)| p.file_name().is_none_or(|n| n != MANIFEST_FILE));
	for (path, link) in entries {
		let removed = if link {
			// A file link goes with `remove_file`, a directory link or junction with
			// `remove_dir`; neither follows the link.
			fs::remove_file(&path).or_else(|_| fs::remove_dir(&path))
		} else {
			fs::remove_file(&path)
		};
		removed.map_err(|e| CoreError::from_io(&e, "remove a backup file"))?;
	}
	fs::remove_dir(dir).map_err(|e| CoreError::from_io(&e, "remove the backup folder"))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{Core, CoreOptions};

	struct Fixture {
		_dir: tempfile::TempDir,
		core: Core,
		game: GameId,
	}

	fn fixture() -> Fixture {
		let dir = tempfile::tempdir().expect("tempdir");
		let core = Core::open(CoreOptions {
			data_dir: dir.path().join("data"),
			offline: false,
		})
		.expect("open");
		let game = GameId::new("SLUS-21672").expect("id");
		fs::create_dir_all(core.layout().saves_dir(&game)).expect("saves");
		fs::write(core.layout().saves_dir(&game).join("card.ps2"), b"card").expect("card");
		core.settings()
			.set("saves.backup_retention", "3", Some(&game))
			.expect("retention");
		Fixture {
			_dir: dir,
			core,
			game,
		}
	}

	fn count_backups(f: &Fixture) -> usize {
		fs::read_dir(f.core.layout().backups_dir(&f.game))
			.expect("backups")
			.count()
	}

	#[test]
	fn the_internal_backup_never_prunes_and_prune_keeps_the_newest_plus_the_protected() {
		let f = fixture();
		let svc = &f.core.services;
		let lock = LockManager::new(&svc.layout)
			.acquire(&LockName::Game(f.game.clone()))
			.expect("lock");
		let mut ids = Vec::new();
		for _ in 0..10 {
			let s = backup_locked(
				svc,
				&f.game,
				&lock,
				BackupReason::PreRun,
				Some("bld-1"),
				None,
			)
			.expect("backup");
			ids.push(s.backup_id);
		}
		assert_eq!(count_backups(&f), 10, "backup_locked removed nothing");
		let oldest = ids[0].clone();
		let report = prune(svc, &f.game, &lock, std::slice::from_ref(&oldest));
		assert_eq!(report.failed.len(), 0);
		assert_eq!(report.removed.len(), 6);
		assert!(!report.removed.contains(&oldest));
		let left: Vec<String> = {
			let mut v: Vec<String> = fs::read_dir(f.core.layout().backups_dir(&f.game))
				.expect("backups")
				.flatten()
				.map(|e| e.file_name().to_string_lossy().into_owned())
				.collect();
			v.sort();
			v
		};
		let mut expected: Vec<String> = ids[7..].iter().map(ToString::to_string).collect();
		expected.insert(0, oldest.to_string());
		expected.sort();
		assert_eq!(left, expected, "three newest plus the protected id");
	}

	#[test]
	fn a_backup_of_one_file_holds_only_that_file() {
		let f = fixture();
		let svc = &f.core.services;
		fs::write(
			f.core.layout().saves_dir(&f.game).join("other.bin"),
			b"other",
		)
		.expect("other");
		let lock = LockManager::new(&svc.layout)
			.acquire(&LockName::Game(f.game.clone()))
			.expect("lock");
		let s = backup_locked(
			svc,
			&f.game,
			&lock,
			BackupReason::PreDelete,
			None,
			Some("other.bin"),
		)
		.expect("backup");
		assert_eq!(s.files.len(), 1);
		assert_eq!(s.files[0].name, "other.bin");
		let missing = backup_locked(
			svc,
			&f.game,
			&lock,
			BackupReason::PreDelete,
			None,
			Some("none"),
		)
		.expect_err("unknown");
		assert_eq!(missing.code(), Some("RF-SAVE-001"));
	}

	#[test]
	fn remove_backup_dir_refuses_a_subdirectory_and_touches_nothing() {
		let f = fixture();
		let svc = &f.core.services;
		let lock = LockManager::new(&svc.layout)
			.acquire(&LockName::Game(f.game.clone()))
			.expect("lock");
		let s =
			backup_locked(svc, &f.game, &lock, BackupReason::Manual, None, None).expect("backup");
		let dir = f.core.layout().backup_dir(&f.game, &s.backup_id);
		fs::create_dir(dir.join("nested")).expect("nested");
		fs::write(dir.join("nested").join("x"), b"x").expect("x");
		let err = remove_backup_dir(&lock, &dir).expect_err("refused");
		assert_eq!(err.code(), Some("RF-IO-007"));
		assert_eq!(err.detail(), Some("unexpected directory in backup"));
		assert!(
			dir.join(MANIFEST_FILE).exists(),
			"nothing was removed first"
		);
		assert!(dir.join("nested").join("x").exists());
	}

	/// A settings file that cannot be read says nothing about the limit: deleting down to the
	/// default would remove backups that the user chose to keep (BUG-016).
	#[test]
	fn no_backup_is_pruned_while_the_limit_is_not_known() {
		let f = fixture();
		let svc = &f.core.services;
		f.core
			.settings()
			.unset("saves.backup_retention", Some(&f.game))
			.expect("unset");
		f.core
			.settings()
			.set("saves.backup_retention", "20", None)
			.expect("retention");
		let lock = LockManager::new(&svc.layout)
			.acquire(&LockName::Game(f.game.clone()))
			.expect("lock");
		for _ in 0..8 {
			backup_locked(svc, &f.game, &lock, BackupReason::Manual, None, None).expect("backup");
		}
		let config = svc.layout.config_path();
		let good = fs::read_to_string(&config).expect("config");
		fs::write(&config, b"[saves\nbackup_retention = 20\n").expect("damage");
		assert_eq!(prune(svc, &f.game, &lock, &[]).removed, []);
		fs::write(&config, &good).expect("repair");
		if let Some(_held) = crate::schema::unreadable::Unreadable::new(&config) {
			assert_eq!(prune(svc, &f.game, &lock, &[]).removed, []);
		}
		assert_eq!(count_backups(&f), 8);
		fs::write(&config, good.replace("20", "7")).expect("a lower limit");
		assert_eq!(prune(svc, &f.game, &lock, &[]).removed.len(), 1);
	}
}
