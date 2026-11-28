//! The first six `video.*` keys of SDD-000 section 9.1: bounds, rejection and scope.

mod support {
	pub mod key_matrix;
}

use serde_json::json;
use support::key_matrix::{Spec, bools, check, choices};

#[test]
fn settings_video_keys_basic_window_mode() {
	choices(
		"video.window_mode",
		true,
		"windowed",
		&["windowed", "borderless", "fullscreen"],
		&["maximised", "Windowed", "", "true"],
	);
}

#[test]
fn settings_video_keys_basic_resolution() {
	check(&Spec {
		key: "video.resolution",
		per_game: true,
		default: json!("1280x720"),
		valid: &[
			("640x480", json!("640x480")),
			("7680x4320", json!("7680x4320")),
			("1920x1080", json!("1920x1080")),
		],
		invalid: &[
			"639x480",
			"640x479",
			"7681x4320",
			"7680x4321",
			"1280X720",
			"1280 x 720",
			"1280x",
			"x720",
			"1280",
			"01280x720",
			"+1280x720",
			"1280x720x2",
			"-1280x720",
			"1e3x720",
			"99999999999999999999x720",
			"",
		],
	});
}

#[test]
fn settings_video_keys_basic_aspect() {
	choices(
		"video.aspect",
		true,
		"auto",
		&["auto", "4:3", "16:9", "stretch"],
		&["21:9", "16/9", "AUTO", ""],
	);
}

#[test]
fn settings_video_keys_basic_vsync() {
	bools("video.vsync", true, true);
}

#[test]
fn settings_video_keys_basic_fps_limit() {
	check(&Spec {
		key: "video.fps_limit",
		per_game: true,
		default: json!(0),
		valid: &[
			("0", json!(0)),
			("20", json!(20)),
			("60", json!(60)),
			("360", json!(360)),
		],
		invalid: &["1", "19", "361", "-1", "-20", "60.5", "fast", ""],
	});
}

#[test]
fn settings_video_keys_basic_frame_pacing() {
	choices(
		"video.frame_pacing",
		true,
		"auto",
		&["auto", "late", "early"],
		&["on", "Late", ""],
	);
}
