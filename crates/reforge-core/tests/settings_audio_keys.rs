//! The four `audio.*` keys of SDD-000 section 9.1: bounds, rejection and scope.

mod support {
	pub mod key_matrix;
}

use serde_json::json;
use support::key_matrix::{Spec, bools, check, ints};

#[test]
fn settings_audio_keys_volume() {
	ints("audio.volume", true, 100, 0, 100);
}

#[test]
fn settings_audio_keys_mute_when_unfocused() {
	bools("audio.mute_when_unfocused", false, true);
}

#[test]
fn settings_audio_keys_latency_ms() {
	ints("audio.latency_ms", true, 0, 0, 500);
}

#[test]
fn settings_audio_keys_output_device() {
	let longest = "d".repeat(128);
	let too_long = "d".repeat(129);
	let wide = "\u{e9}".repeat(128);
	let wide_too_long = "\u{e9}".repeat(129);
	check(&Spec {
		key: "audio.output_device",
		per_game: false,
		default: json!(""),
		valid: &[
			("", json!("")),
			("Speakers (USB Audio)", json!("Speakers (USB Audio)")),
			(longest.as_str(), json!(longest)),
			(wide.as_str(), json!(wide)),
		],
		invalid: &[
			too_long.as_str(),
			wide_too_long.as_str(),
			"line\nbreak",
			"tab\there",
			"nul\u{0}byte",
			"esc\u{1b}[0m",
			"del\u{7f}",
			"c1\u{85}control",
		],
	});
}
