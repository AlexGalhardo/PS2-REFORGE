//! The nine quality `video.*` keys of SDD-000 section 9.1: bounds, rejection and scope.

mod support {
	pub mod key_matrix;
}

use serde_json::json;
use support::key_matrix::{Spec, bools, check, check_with, choices, ints};

#[test]
fn settings_video_keys_quality_fps_floor() {
	check(&Spec {
		key: "video.fps_floor",
		per_game: true,
		default: json!(0),
		valid: &[
			("0", json!(0)),
			("15", json!(15)),
			("30", json!(30)),
			("120", json!(120)),
		],
		invalid: &["1", "14", "121", "-15", "30.5", "low", ""],
	});
}

#[test]
fn settings_video_keys_quality_dynamic_resolution() {
	// The key needs a non-zero floor (TASK-375), so the matrix runs with one stored.
	check_with(
		&Spec {
			key: "video.dynamic_resolution",
			per_game: true,
			default: json!(false),
			valid: &[("true", json!(true)), ("false", json!(false))],
			invalid: &["yes", "1", "True", "", "on"],
		},
		&[("video.fps_floor", "30")],
	);
}

#[test]
fn settings_video_keys_quality_min_scale() {
	ints("video.min_scale", true, 50, 50, 100);
}

#[test]
fn settings_video_keys_quality_upscale() {
	choices(
		"video.upscale",
		true,
		"none",
		&["none", "bilinear", "fsr1"],
		&["fsr2", "dlss", "FSR1", ""],
	);
}

#[test]
fn settings_video_keys_quality_sharpness() {
	ints("video.sharpness", true, 50, 0, 100);
}

#[test]
fn settings_video_keys_quality_texture_filter() {
	choices(
		"video.texture_filter",
		true,
		"native",
		&["native", "bilinear"],
		&["trilinear", "Native", ""],
	);
}

#[test]
fn settings_video_keys_quality_anisotropy() {
	choices(
		"video.anisotropy",
		true,
		"1",
		&["1", "2", "4", "8", "16"],
		&["0", "3", "32", "off", "2x", ""],
	);
}

#[test]
fn settings_video_keys_quality_msaa() {
	choices(
		"video.msaa",
		true,
		"off",
		&["off", "2", "4", "8"],
		&["1", "16", "on", "OFF", "4x", ""],
	);
}

#[test]
fn settings_video_keys_quality_fxaa() {
	bools("video.fxaa", true, false);
}
