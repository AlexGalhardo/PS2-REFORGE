//! The ten `overlay.*` keys of SDD-000 section 9.1: bounds, rejection and scope.

mod support {
	pub mod key_matrix;
}

use serde_json::json;
use support::key_matrix::{Spec, bools, check, choices, ints};

#[test]
fn settings_overlay_keys_enabled() {
	bools("overlay.enabled", true, true);
}

#[test]
fn settings_overlay_keys_hotkey() {
	let all = [
		"F1",
		"F2",
		"F3",
		"F4",
		"F5",
		"F6",
		"F7",
		"F8",
		"F9",
		"F10",
		"F11",
		"F12",
		"Tab",
		"Backquote",
	];
	choices(
		"overlay.hotkey",
		false,
		"F1",
		&all,
		&["F13", "f1", "Esc", "", "F0", "Ctrl+F1"],
	);
}

#[test]
fn settings_overlay_keys_gamepad_chord() {
	check(&Spec {
		key: "overlay.gamepad_chord",
		per_game: false,
		default: json!("select+start"),
		valid: &[
			("select+start", json!("select+start")),
			("", json!("")),
			("l1", json!("l1")),
			("l1+r1+triangle", json!("l1+r1+triangle")),
		],
		invalid: &[
			"select+start+l1+r1",
			"select+select",
			"Select+Start",
			"select +start",
			"select+",
			"+start",
			"home",
			"select start",
		],
	});
}

#[test]
fn settings_overlay_keys_pause_on_open() {
	bools("overlay.pause_on_open", true, true);
}

#[test]
fn settings_overlay_keys_hud() {
	choices(
		"overlay.hud",
		true,
		"off",
		&["off", "fps", "compact", "full"],
		&["on", "FPS", "", "graph"],
	);
}

#[test]
fn settings_overlay_keys_hud_position() {
	choices(
		"overlay.hud_position",
		false,
		"top-left",
		&["top-left", "top-right", "bottom-left", "bottom-right"],
		&["center", "left", "Top-Left", ""],
	);
}

#[test]
fn settings_overlay_keys_scale() {
	ints("overlay.scale", false, 100, 50, 300);
}

#[test]
fn settings_overlay_keys_opacity() {
	ints("overlay.opacity", false, 80, 30, 100);
}

#[test]
fn settings_overlay_keys_reduced_motion() {
	bools("overlay.reduced_motion", false, false);
}

#[test]
fn settings_overlay_keys_high_contrast() {
	bools("overlay.high_contrast", false, false);
}
