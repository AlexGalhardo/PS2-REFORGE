//! Saves: the memory-card files of a game, their backups and the operations on them
//! (EPIC-010). Plain files under `games/<GameId>/saves/`; the project never reads inside a
//! card. Every operation that changes the card holds the per-game lock and backs the card
//! up first.

pub(crate) mod card;
#[cfg(feature = "test-support")]
mod faults;
mod manifest;
mod names;
pub(crate) mod ops;
mod paths;
mod scan;

use reforgeon_disc::GameId;
use serde::{Deserialize, Serialize};

use crate::core::{Core, Services};
use crate::error::CoreError;
use manifest::{BackupManifest, compare_dir};
use scan::{ScannedFile, modified_of, scan_saves};

pub use card::{CardCheck, CardPolicy};
#[cfg(feature = "test-support")]
pub(crate) use faults::HookedOps;
#[cfg(feature = "test-support")]
pub use faults::SavesFaults;
pub use manifest::BackupFile;
pub use names::BackupId;

/// File name of the memory card the engine uses, inside `games/<GameId>/saves/`.
pub const CARD_FILE: &str = "card.ps2";
/// Largest save file that is listed, backed up, imported or restored.
pub const MAX_SAVE_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Most files in one backup.
pub const MAX_BACKUP_FILES: usize = 64;
/// Most bytes in one backup.
pub const MAX_BACKUP_BYTES: u64 = 256 * 1024 * 1024;
/// Most directory entries a scan looks at.
pub const MAX_SCANNED_ENTRIES: usize = 4096;
/// Largest `backup-manifest.json` that is read.
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// Why a backup was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BackupReason {
	/// Asked for with `saves backup`.
	Manual,
	/// Before an import replaced the card.
	PreImport,
	/// Before a restore overlaid the files.
	PreRestore,
	/// Before a save file was deleted.
	PreDelete,
	/// Before the first launch of a build.
	PreRun,
}

/// What a listed entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SaveKind {
	/// The memory card, `card.ps2`.
	Card,
	/// Any other regular file in `saves/`.
	Other,
	/// A backup directory.
	Backup,
}

/// One line of a listing: a save file or a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SaveEntry {
	/// What the entry is.
	pub kind: SaveKind,
	/// The top-level file name, or `backups/<BackupId>`.
	pub name: String,
	/// Size in bytes; for a backup, the sum of its files.
	pub size: u64,
	/// RFC 3339 UTC; `None` when the platform gives no modification time.
	pub modified_at: Option<String>,
	/// Set only for a backup.
	pub backup: Option<BackupInfo>,
	/// A backup whose manifest is missing, unreadable or does not match its directory.
	pub damaged: bool,
}

/// What the manifest says about a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupInfo {
	/// The identifier (the directory name).
	pub id: BackupId,
	/// Why it was made; `None` for a damaged backup.
	pub reason: Option<BackupReason>,
	/// When it was made, from the manifest.
	pub created_at: Option<String>,
	/// The build id of a `pre-run` backup.
	pub build_id: Option<String>,
	/// Number of files in the manifest; 0 for a damaged backup.
	pub files: u32,
}

/// The result of [`SavesApi::list`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SavesListing {
	/// The game.
	pub game_id: String,
	/// Always `"unavailable"`: quick saves are not supported yet (B-S3).
	pub quick_saves: &'static str,
	/// Cards first, then other files by name, then backups newest first.
	pub entries: Vec<SaveEntry>,
	/// Entries that were left out: links, special files, other directories, temporary files
	/// and reserved names.
	pub skipped: u32,
	/// The scan stopped at [`MAX_SCANNED_ENTRIES`].
	pub truncated: bool,
}

/// The result of [`SavesApi::export`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportSummary {
	/// The save file that was copied.
	pub name: String,
	/// Size in bytes.
	pub size: u64,
	/// Lower-case hexadecimal SHA-256 of the copy.
	pub sha256: String,
}

/// The result of [`SavesApi::import`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportSummary {
	/// The file written, always the card name.
	pub name: String,
	/// Size in bytes.
	pub size: u64,
	/// Lower-case hexadecimal SHA-256 of the new card.
	pub sha256: String,
	/// The `pre-import` backup of the previous files; `None` when there was no card.
	pub previous_backup: Option<BackupId>,
	/// Older backups removed by the retention step that followed.
	pub pruned: Vec<BackupId>,
}

/// The result of [`SavesApi::restore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestoreSummary {
	/// The backup that was restored.
	pub backup_id: BackupId,
	/// The files written, in manifest order.
	pub restored: Vec<String>,
	/// Current files that are not in the backup and were left in place.
	pub kept: Vec<String>,
	/// The `pre-restore` backup of the files before the restore; `None` when `saves/` held
	/// no file.
	pub previous_backup: Option<BackupId>,
	/// Older backups removed by the retention step that followed.
	pub pruned: Vec<BackupId>,
}

/// The result of [`SavesApi::delete`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeleteSummary {
	/// The name that was deleted (`backups/<BackupId>` for a backup).
	pub deleted: String,
	/// The `pre-delete` backup of a deleted save file; `None` for a backup, or when the
	/// file was over the size cap and no backup was made.
	pub backup: Option<BackupId>,
}

/// The result of [`SavesApi::backup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupSummary {
	/// The new backup.
	pub backup_id: BackupId,
	/// Why it was made.
	pub reason: BackupReason,
	/// When it was made, RFC 3339 UTC.
	pub created_at: String,
	/// The files it holds, with size and SHA-256.
	pub files: Vec<BackupFile>,
	/// Older backups removed by the retention step that followed.
	pub pruned: Vec<BackupId>,
}

/// The saves operations of one [`Core`], obtained with [`Core::saves`].
pub struct SavesApi<'a> {
	svc: &'a Services,
}

fn save_entry(file: ScannedFile) -> SaveEntry {
	let kind = if file.is_card() {
		SaveKind::Card
	} else {
		SaveKind::Other
	};
	SaveEntry {
		kind,
		name: file.name,
		size: file.size,
		modified_at: file.modified_at,
		backup: None,
		damaged: false,
	}
}

/// One backup directory as the listing shows it. Metadata only: no file is opened or hashed
/// (D-20), and any failure marks the backup damaged instead of failing the call.
fn backup_entry(game: &GameId, id: BackupId, dir: &std::path::Path) -> SaveEntry {
	let checked = BackupManifest::read(dir, &id, game.as_str())
		.ok()
		.and_then(|m| compare_dir(dir, &m).ok().map(|size| (m, size)));
	let modified_at = std::fs::symlink_metadata(dir)
		.ok()
		.and_then(|meta| modified_of(&meta));
	match checked {
		Some((manifest, size)) => SaveEntry {
			kind: SaveKind::Backup,
			name: format!("backups/{id}"),
			size,
			modified_at: Some(manifest.created_at.clone()).or(modified_at),
			backup: Some(BackupInfo {
				id,
				reason: Some(manifest.reason),
				created_at: Some(manifest.created_at),
				build_id: manifest.build_id,
				files: u32::try_from(manifest.files.len()).unwrap_or(u32::MAX),
			}),
			damaged: false,
		},
		None => SaveEntry {
			kind: SaveKind::Backup,
			name: format!("backups/{id}"),
			size: 0,
			modified_at,
			backup: Some(BackupInfo {
				id,
				reason: None,
				created_at: None,
				build_id: None,
				files: 0,
			}),
			damaged: true,
		},
	}
}

impl SavesApi<'_> {
	/// Copies the save file `name` out to `destination`, a path the user chose.
	///
	/// The destination is screened first (`RF-IO-004` for UNC, device and NT-namespace forms
	/// on Windows), must lie outside the data directory, and is created without replacing
	/// anything unless `overwrite` is set. Without `overwrite` the commit is create-new
	/// (a hard link, or an exclusive placeholder where links are refused); that fallback is
	/// not atomic, and a crash can leave a partial file at the destination, which is
	/// recognised as a short file and deleted by the user.
	///
	/// # Errors
	/// `RF-IO-004`, `RF-LIB-001`, `RF-LIB-006` (while the game is in use), `RF-SAVE-001`
	/// (unknown name), `RF-SAVE-002` (the destination exists), `RF-IO-007`, `RF-IO-003`.
	pub fn export(
		&self,
		game: &GameId,
		name: &str,
		destination: &std::path::Path,
		overwrite: bool,
	) -> Result<ExportSummary, CoreError> {
		ops::export(self.svc, game, name, destination, overwrite)
	}

	/// Replaces the card with the file at `source`, after backing up the current files.
	///
	/// The source is screened like an export destination, opened once through the bounded
	/// open and must be a non-empty regular file within the card policy; a backup that fails
	/// aborts the import. The source name is irrelevant: the card is always `card.ps2`.
	///
	/// # Errors
	/// `RF-IO-004`, `RF-IO-007`, `RF-LIB-001`, `RF-LIB-006` (while the game is in use), the
	/// `RF-IO-001` family for a missing source, `RF-IO-003` on a full disk.
	pub fn import(
		&self,
		game: &GameId,
		source: &std::path::Path,
	) -> Result<ImportSummary, CoreError> {
		ops::import(self.svc, game, source)
	}

	/// Restores `backup` over the current files, after backing the current files up.
	///
	/// Every file of the backup is verified (size and SHA-256) and staged before the first
	/// one is put in place; files not in the backup are kept and named in the result. A
	/// failure part way names the `pre-restore` backup and the number of files already
	/// restored in its detail, so restoring that backup returns to the earlier state.
	///
	/// # Errors
	/// `RF-LIB-001`, `RF-LIB-006` (while the game is in use), `RF-SAVE-001` (unknown id),
	/// `RF-LIB-003` (damaged backup), `RF-SAVE-003` (mismatch), `RF-IO-004`, `RF-IO-007`,
	/// `RF-IO-005`.
	pub fn restore(&self, game: &GameId, backup: &BackupId) -> Result<RestoreSummary, CoreError> {
		ops::restore(self.svc, game, backup)
	}

	/// Deletes the save file `name`, or the backup `backups/<BackupId>`.
	///
	/// `confirmed_name` must equal `name`, so a front end cannot delete without naming the
	/// entry. A save file is backed up first (only that file) with reason `pre-delete`; the
	/// backup is skipped only when the file itself is over [`MAX_SAVE_FILE_BYTES`], and the
	/// result then has no `backup`. A backup is removed without following links and without
	/// recursion; one that holds a real subdirectory is left in place.
	///
	/// # Errors
	/// `RF-CFG-004`, `RF-IO-004`, `RF-LIB-001`, `RF-LIB-006` (while the game is in use),
	/// `RF-SAVE-001`, `RF-IO-007`.
	pub fn delete(
		&self,
		game: &GameId,
		name: &str,
		confirmed_name: &str,
	) -> Result<DeleteSummary, CoreError> {
		ops::delete(self.svc, game, name, confirmed_name)
	}

	/// Checks the memory card: present, a regular file within the cap and the accepted sizes.
	/// Read-only and lock-free, so it also works while the game runs; no card is valid.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; an `RF-IO-*` code when the card cannot be inspected.
	pub fn check_card(&self, game: &GameId) -> Result<CardCheck, CoreError> {
		self.svc.library.get(game)?;
		card::check_card(self.svc, game)
	}

	/// Backs up every save file now, then applies the retention limit.
	///
	/// Takes the game lock with a zero timeout, so it is refused while any job holds it. The
	/// retention step runs only after the backup is committed and never fails the call.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-LIB-006` (detail `job active`) while the game is
	/// in use; `RF-SAVE-001` when there is no file to back up; `RF-IO-007` when a cap is
	/// exceeded, two names differ only by case or `backups` is not a directory; `RF-IO-*`
	/// when a copy fails.
	pub fn backup(&self, game: &GameId) -> Result<BackupSummary, CoreError> {
		let lock = ops::lock_game(self.svc, game)?;
		let mut summary =
			ops::backup_locked(self.svc, game, &lock, BackupReason::Manual, None, None)?;
		summary.pruned = ops::prune(
			self.svc,
			game,
			&lock,
			std::slice::from_ref(&summary.backup_id),
		)
		.removed;
		Ok(summary)
	}

	/// Lists the card, the other save files and the backups of `game` with size and
	/// modification time. Read-only metadata: it takes no lock and opens no save file, so it
	/// also works while the game runs; a backup that is being written may show as damaged
	/// until its manifest lands (D-20).
	///
	/// # Errors
	/// `RF-LIB-001` when the game is unknown; `RF-IO-*` when `saves/` cannot be read.
	pub fn list(&self, game: &GameId) -> Result<SavesListing, CoreError> {
		self.svc.library.get(game)?;
		let scan = scan_saves(&self.svc.layout.saves_dir(game))?;
		let mut files = scan.files;
		files.sort_by(|a, b| (!a.is_card(), &a.name).cmp(&(!b.is_card(), &b.name)));
		let mut entries: Vec<SaveEntry> = files.into_iter().map(save_entry).collect();
		let mut backups = scan.backups;
		backups.sort_by(|a, b| b.0.cmp(&a.0));
		entries.extend(
			backups
				.into_iter()
				.map(|(id, dir)| backup_entry(game, id, &dir)),
		);
		Ok(SavesListing {
			game_id: game.to_string(),
			quick_saves: "unavailable",
			entries,
			skipped: scan.skipped,
			truncated: scan.truncated,
		})
	}
}

impl Core {
	/// The saves operations of this data directory.
	#[must_use]
	pub fn saves(&self) -> SavesApi<'_> {
		SavesApi {
			svc: &self.services,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_enums_serialise_as_the_contract_says() {
		assert_eq!(
			serde_json::to_string(&BackupReason::PreImport).expect("json"),
			"\"pre-import\""
		);
		assert_eq!(
			serde_json::to_string(&BackupReason::PreRun).expect("json"),
			"\"pre-run\""
		);
		assert_eq!(
			serde_json::to_string(&SaveKind::Card).expect("json"),
			"\"card\""
		);
		assert_eq!(CARD_FILE, "card.ps2");
	}
}
