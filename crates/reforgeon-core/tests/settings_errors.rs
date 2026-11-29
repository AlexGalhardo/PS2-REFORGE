//! A bad settings file is `RF-CFG-003` and the error names the file, never a host path.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;

use reforgeon_core::{DataDirLayout, GameId, HasErrorCode, SettingsStore};
use tempfile::TempDir;

fn rig() -> (TempDir, DataDirLayout, GameId) {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = DataDirLayout::new(dir.path());
	layout.ensure_dirs().expect("layout");
	let game = GameId::new("SLUS-21672").expect("id");
	fs::create_dir_all(layout.game_dir(&game)).expect("game dir");
	(dir, layout, game)
}

fn store(layout: &DataDirLayout) -> SettingsStore {
	SettingsStore::with_env(layout, false, None).expect("store")
}

/// Everything the error can show: code, message and detail, as text.
fn shown(err: &reforgeon_core::CoreError) -> String {
	format!("{err} {}", err.detail().unwrap_or_default())
}

fn assert_no_host_path(text: &str, dir: &TempDir) {
	let root = dir.path().to_string_lossy().into_owned();
	assert!(!text.contains(&root), "host path in: {text}");
	let tmp = std::env::temp_dir().to_string_lossy().into_owned();
	assert!(!text.contains(&tmp), "temporary directory in: {text}");
}

#[test]
fn a_bad_global_file_is_named_without_a_path() {
	let (dir, layout, _game) = rig();
	fs::write(layout.config_path(), "this is = = not toml").expect("write");
	let err = store(&layout).get("ui.theme", None).expect_err("bad file");
	assert_eq!(err.code(), Some("RF-CFG-003"));
	let text = shown(&err);
	assert!(text.contains("config.toml"), "{text}");
	assert!(!text.contains(".bak"), "{text}");
	assert_no_host_path(&text, &dir);
	// The write path reports the same.
	let err = store(&layout)
		.set("ui.theme", "dark", None)
		.expect_err("bad file");
	assert!(shown(&err).contains("config.toml"));
}

#[test]
fn a_bad_game_file_names_the_game_file() {
	let (dir, layout, game) = rig();
	fs::write(layout.settings_path(&game), [0xff, 0xfe, 0x00]).expect("write");
	let err = store(&layout)
		.get("run.scale", Some(&game))
		.expect_err("bad file");
	assert_eq!(err.code(), Some("RF-CFG-003"));
	let text = shown(&err);
	assert!(text.contains("games/SLUS-21672/settings.toml"), "{text}");
	assert_no_host_path(&text, &dir);
	let err = store(&layout)
		.unset("run.scale", Some(&game))
		.expect_err("bad file");
	assert!(shown(&err).contains("games/SLUS-21672/settings.toml"));
}

#[test]
fn a_valid_backup_is_mentioned_but_never_used() {
	let (dir, layout, _game) = rig();
	let s = store(&layout);
	s.set("ui.theme", "dark", None).expect("set");
	s.set("ui.theme", "light", None)
		.expect("set again makes a backup");
	let backup = layout.config_path().with_extension("toml.bak");
	assert!(backup.exists(), "premise: a backup exists");
	fs::write(layout.config_path(), "broken = = =").expect("write");
	for _ in 0..2 {
		let err = store(&layout).get("ui.theme", None).expect_err("still bad");
		assert_eq!(err.code(), Some("RF-CFG-003"));
		let text = shown(&err);
		assert!(
			text.contains("backup") && text.contains("config.toml.bak"),
			"{text}"
		);
		assert_no_host_path(&text, &dir);
	}
}

#[test]
fn an_unparsable_backup_is_not_mentioned() {
	let (_dir, layout, _game) = rig();
	fs::write(layout.config_path(), "broken = = =").expect("write");
	fs::write(
		layout.config_path().with_extension("toml.bak"),
		"also = = =",
	)
	.expect("bak");
	let err = store(&layout).get("ui.theme", None).expect_err("bad");
	assert!(!shown(&err).contains("backup"));
}
