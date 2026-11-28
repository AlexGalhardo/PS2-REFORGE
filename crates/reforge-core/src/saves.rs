//! Saves: the memory-card files of a game, their backups and the operations on them
//! (EPIC-010). Plain files under `games/<GameId>/saves/`; the project never reads inside a
//! card. Every operation that changes the card holds the per-game lock and backs the card
//! up first.

mod card;
mod names;

use serde::{Deserialize, Serialize};

use crate::core::{Core, Services};

pub use card::CardPolicy;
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

/// The saves operations of one [`Core`], obtained with [`Core::saves`].
pub struct SavesApi<'a> {
	#[expect(dead_code, reason = "used by the operations added in the next tasks")]
	svc: &'a Services,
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
