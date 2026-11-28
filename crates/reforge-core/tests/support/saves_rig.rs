//! A game with a `saves/` folder, and builders for synthetic save files and backups.
//!
//! Everything here is synthetic: repeating patterns and a sentinel text, never a real memory
//! card. Needs the `bounded`, `fake_engine` and `games` support modules in the including test.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use reforge_core::{Core, CoreDeps, GameId};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::games::Games;

pub const GAME: &str = "SLUS-21672";

pub struct Rig {
	pub games: Games,
	pub id: GameId,
}

impl Rig {
	pub fn new() -> Self {
		Self::with_deps(|deps| deps)
	}

	pub fn with_deps(adjust: impl FnOnce(CoreDeps) -> CoreDeps) -> Self {
		let games = Games::with_deps(adjust);
		let id = games.add("SLUS_216.72", GAME);
		fs::create_dir_all(games.core.layout().saves_dir(&id)).expect("saves dir");
		Self { games, id }
	}

	pub fn core(&self) -> &Core {
		&self.games.core
	}

	pub fn saves(&self) -> PathBuf {
		self.core().layout().saves_dir(&self.id)
	}

	pub fn backups(&self) -> PathBuf {
		self.core().layout().backups_dir(&self.id)
	}

	pub fn write(&self, name: &str, bytes: &[u8]) {
		fs::write(self.saves().join(name), bytes).expect("write a save file");
	}

	pub fn read(&self, name: &str) -> Vec<u8> {
		fs::read(self.saves().join(name)).expect("read a save file")
	}

	/// Names of the entries of `saves/`, sorted.
	pub fn names(&self) -> Vec<String> {
		dir_names(&self.saves())
	}

	/// A backup written the way the core writes one, for tests of the readers.
	pub fn make_backup(&self, id: &str, reason: &str, files: &[(&str, &[u8])]) -> PathBuf {
		self.make_backup_for(id, reason, None, files)
	}

	pub fn make_backup_for(
		&self,
		id: &str,
		reason: &str,
		build_id: Option<&str>,
		files: &[(&str, &[u8])],
	) -> PathBuf {
		let dir = self.backups().join(id);
		fs::create_dir_all(&dir).expect("backup dir");
		let mut listed = Vec::new();
		for (name, bytes) in files {
			fs::write(dir.join(name), bytes).expect("backup file");
			listed.push(json!({
				"name": name, "size": bytes.len(), "sha256": sha256_hex(bytes),
			}));
		}
		let manifest = json!({
			"schema_version": 1,
			"backup_id": id,
			"created_at": format!(
				"{}-{}-{}T{}:{}:{}Z",
				&id[0..4], &id[4..6], &id[6..8], &id[9..11], &id[11..13], &id[13..15]
			),
			"reason": reason,
			"game_id": GAME,
			"build_id": build_id,
			"files": listed,
		});
		fs::write(
			dir.join("backup-manifest.json"),
			serde_json::to_vec_pretty(&manifest).expect("json"),
		)
		.expect("manifest");
		dir
	}
}

pub fn sha256_hex(bytes: &[u8]) -> String {
	Sha256::digest(bytes)
		.iter()
		.fold(String::new(), |mut out, b| {
			let _ = write!(out, "{b:02x}");
			out
		})
}

pub fn dir_names(dir: &Path) -> Vec<String> {
	let mut names: Vec<String> = fs::read_dir(dir)
		.expect("read dir")
		.map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
		.collect();
	names.sort();
	names
}

/// A repeating pattern with a sentinel, `len` bytes long.
pub fn pattern(len: usize, seed: u8) -> Vec<u8> {
	let mut bytes: Vec<u8> = (0..len)
		.map(|i| u8::try_from(i % 251).unwrap_or(0).wrapping_add(seed))
		.collect();
	let sentinel = b"SYNTHETIC-SAVE";
	let n = sentinel.len().min(bytes.len());
	bytes[..n].copy_from_slice(&sentinel[..n]);
	bytes
}
