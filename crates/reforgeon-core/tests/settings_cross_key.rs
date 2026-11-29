//! Rules that tie two keys together, checked when a value is set, and the precedence of
//! `video.window_mode` over `run.fullscreen` as `config list` reports it.

mod support {
	pub mod key_matrix;
}

use std::fs;

use reforgeon_core::HasErrorCode;
use serde_json::json;
use support::key_matrix::rig;

#[test]
fn settings_cross_key_floor_against_limit() {
	let rig = rig();
	let s = rig.core.settings();
	s.set("video.fps_limit", "60", None).expect("limit");
	s.set("video.fps_floor", "60", None).expect("equal is fine");
	s.set("video.fps_floor", "30", None).expect("below");
	let file = rig.core.layout().config_path();
	let before = fs::read(&file).expect("file");
	let err = s.set("video.fps_floor", "90", None).expect_err("above");
	assert_eq!(err.code(), Some("RF-CFG-002"));
	assert!(err.detail().unwrap_or_default().contains("fps_limit"));
	assert_eq!(fs::read(&file).expect("file"), before);
	let err = s
		.set("video.fps_limit", "20", None)
		.expect_err("limit under the floor");
	assert_eq!(err.code(), Some("RF-CFG-002"));
	assert_eq!(fs::read(&file).expect("file"), before);
	// A limit of 0 means "match the title" and never conflicts.
	s.set("video.fps_limit", "0", None).expect("zero limit");
	s.set("video.fps_floor", "90", None)
		.expect("floor without a limit");
}

#[test]
fn settings_cross_key_per_game_sees_the_global_value() {
	let rig = rig();
	let s = rig.core.settings();
	s.set("video.fps_limit", "60", None).expect("global limit");
	let err = s
		.set("video.fps_floor", "90", Some(&rig.game))
		.expect_err("floor above the inherited limit");
	assert_eq!(err.code(), Some("RF-CFG-002"));
	assert!(!rig.core.layout().settings_path(&rig.game).exists());
	s.set("video.fps_limit", "120", Some(&rig.game))
		.expect("game limit");
	s.set("video.fps_floor", "90", Some(&rig.game))
		.expect("under the game limit");
}

#[test]
fn settings_cross_key_dynamic_resolution_needs_a_floor() {
	let rig = rig();
	let s = rig.core.settings();
	let err = s
		.set("video.dynamic_resolution", "true", None)
		.expect_err("no floor");
	assert_eq!(err.code(), Some("RF-CFG-002"));
	s.set("video.dynamic_resolution", "false", None)
		.expect("off needs nothing");
	s.set("video.fps_floor", "30", None).expect("floor");
	s.set("video.dynamic_resolution", "true", None)
		.expect("with a floor");
	let err = s
		.set("video.fps_floor", "0", None)
		.expect_err("floor removed");
	assert_eq!(err.code(), Some("RF-CFG-002"));
	assert_eq!(
		s.get("video.fps_floor", None).expect("get").value,
		json!(30)
	);
	s.set("video.dynamic_resolution", "false", None)
		.expect("off");
	s.set("video.fps_floor", "0", None)
		.expect("floor off once the feature is off");
}

#[test]
fn settings_cross_key_window_mode_wins_over_fullscreen() {
	let rig = rig();
	let s = rig.core.settings();
	let fullscreen = |game: bool| {
		let all = s.list(game.then_some(&rig.game)).expect("list");
		let row = all.iter().find(|r| r.key == "run.fullscreen").expect("row");
		(row.value.clone(), row.source.as_str())
	};
	assert_eq!(fullscreen(false), (json!(false), "default"));
	s.set("run.fullscreen", "true", None).expect("fullscreen");
	assert_eq!(fullscreen(false), (json!(true), "global"));
	// Once the window mode is stored it decides, and the row shows where it came from.
	s.set("video.window_mode", "borderless", None)
		.expect("mode");
	assert_eq!(fullscreen(false), (json!(false), "global"));
	assert_eq!(
		s.get("run.fullscreen", None).expect("get").value,
		json!(false)
	);
	s.set("video.window_mode", "fullscreen", Some(&rig.game))
		.expect("game mode");
	assert_eq!(fullscreen(true), (json!(true), "game"));
	assert_eq!(fullscreen(false), (json!(false), "global"));
	// Removing the window mode hands the decision back to the old key.
	s.unset("video.window_mode", None).expect("unset");
	s.unset("video.window_mode", Some(&rig.game))
		.expect("unset");
	assert_eq!(fullscreen(true), (json!(true), "global"));
	let options = rig.core.run_options(&rig.game).expect("options");
	assert!(options.fullscreen);
}
