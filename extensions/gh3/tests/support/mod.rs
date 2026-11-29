//! Synthetic fixtures shared by the integration tests. Nothing here is real game data.
#![allow(dead_code, reason = "each test file uses a subset")]

use std::fs;
use std::path::Path;

use reforgeon_core::{
	CompatLevel, DataDirLayout, GameId, GameState, LibraryEntry, LibraryFile, SchemaPolicy,
	write_versioned,
};
use serde_json::json;

pub const GAME: &str = "SLUS-21672";

pub fn game() -> GameId {
	GameId::new(GAME).expect("valid game id")
}

pub fn layout(root: &Path) -> DataDirLayout {
	let layout = DataDirLayout::new(root);
	layout.ensure_dirs().expect("data dir");
	layout
}

pub fn entry(game: &str, latest: Option<&str>) -> LibraryEntry {
	LibraryEntry {
		game_id: game.to_owned(),
		title: None,
		image_path: "synthetic.iso".to_owned(),
		image_sha256: "0".repeat(64),
		image_format: "iso".to_owned(),
		added_at: "2026-01-01T00:00:00Z".to_owned(),
		state: GameState::Imported,
		base_state: None,
		last_error: None,
		latest_build_id: latest.map(str::to_owned),
		compat_level: CompatLevel::new(1).expect("level"),
		last_played_at: None,
		extra: reforgeon_core::Extra::new(),
	}
}

pub fn write_library(layout: &DataDirLayout, entries: Vec<LibraryEntry>) {
	let file = LibraryFile {
		schema_version: 1,
		updated_at: "2026-01-01T00:00:00Z".to_owned(),
		games: entries,
		extra: reforgeon_core::Extra::new(),
	};
	write_versioned(&layout.library_path(), &file, &SchemaPolicy::new(1)).expect("library");
}

pub fn report_json(game: &str, build: &str, level: &str) -> String {
	json!({
		"schema_version": 1,
		"game_id": game,
		"build_id": build,
		"level": level,
		"unknown_future_key": {"a": [1, 2, 3]},
	})
	.to_string()
}

pub fn write_report(layout: &DataDirLayout, game: &GameId, build: &str, body: &[u8]) {
	let dir = layout.reports_dir(game);
	fs::create_dir_all(&dir).expect("reports dir");
	fs::write(dir.join(format!("{build}.json")), body).expect("report");
}

/// Makes a file symlink; `Err` carries the reason it could not be made.
pub fn symlink_file(target: &Path, link: &Path) -> Result<(), String> {
	#[cfg(windows)]
	let result = std::os::windows::fs::symlink_file(target, link);
	#[cfg(unix)]
	let result = std::os::unix::fs::symlink(target, link);
	result.map_err(|e| e.to_string())
}

/// True when a link was made; otherwise prints why the test is skipped and, under `CI`,
/// fails (a silent skip would hide a regression).
pub fn link_made_or_skip(result: Result<(), String>) -> bool {
	match result {
		Ok(()) => true,
		Err(why) => {
			eprintln!("skipped: cannot create a link here: {why}");
			assert!(
				std::env::var_os("CI").is_none(),
				"link test cannot run under CI: {why}"
			);
			false
		}
	}
}
