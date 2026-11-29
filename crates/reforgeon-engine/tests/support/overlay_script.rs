//! What the fake runtime prints on its output for the overlay tests of EPIC-021.
//!
//! One source for three users: the `reforgeon-fake-engine` binary prints it through a real pipe,
//! and the in-process fakes of the core and CLI tests feed the same bytes through the same line
//! assembler and tap. Included with `#[path]`, so everything here is `pub` and may go unused in
//! one of the includers.

#![allow(dead_code, reason = "each includer uses a part")]

use serde_json::{Value, json};

/// The reserved prefix, spelled out so that a change in the engine crate shows in the tests.
pub const PREFIX: &str = "@@reforge-overlay";

/// One thing the fake writes: a line (without its terminator) on a stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emit {
	pub stderr: bool,
	pub bytes: Vec<u8>,
}

fn out(text: impl Into<Vec<u8>>) -> Emit {
	Emit {
		stderr: false,
		bytes: text.into(),
	}
}

fn err(text: impl Into<Vec<u8>>) -> Emit {
	Emit {
		stderr: true,
		bytes: text.into(),
	}
}

/// A prefixed standard-output line with `body` as its JSON object.
pub fn event(body: &Value) -> Emit {
	out(format!("{PREFIX} {body}"))
}

pub fn changed(token: &str, key: &str, value: &Value) -> Value {
	json!({"token": token, "event": "overlay.setting_changed", "key": key, "value": value,
		"scope": "game"})
}

/// A well-behaved runtime: capabilities, opening, one change, closing.
pub fn ok(token: &str) -> Vec<Emit> {
	vec![
		out("game running"),
		event(&json!({"token": token, "event": "overlay.capabilities",
			"unsupported": {"video.msaa": ["8"], "video.fxaa": true}, "live": ["video.fps_limit"]})),
		event(&json!({"token": token, "event": "overlay.opened"})),
		event(&changed(token, "video.fps_limit", &json!(60))),
		event(&json!({"token": token, "event": "overlay.closed", "paused_ms": 1200})),
	]
}

/// Every forgery and malformed line of TASK-383, with the runtime's token where a line needs
/// one to get past the tap. Not one of them may change a setting.
pub fn hostile(token: &str) -> Vec<Emit> {
	let valid = changed(token, "audio.volume", &json!(1)).to_string();
	let mut lines = vec![
		out("game running"),
		// A forged line on standard error.
		err(format!("{PREFIX} {valid}")),
		// Valid JSON on standard output, without the prefix.
		out(valid.clone()),
		out(format!(" {PREFIX} {valid}")),
		// Wrong, missing and non-text tokens.
		event(&changed(&"0".repeat(32), "audio.volume", &json!(2))),
		event(
			&json!({"event": "overlay.setting_changed", "key": "audio.volume", "value": 3,
			"scope": "game"}),
		),
		event(
			&json!({"token": 12345, "event": "overlay.setting_changed", "key": "audio.volume",
			"value": 4, "scope": "game"}),
		),
		// One byte short of the real token.
		event(&changed(
			&token[..token.len() - 1],
			"audio.volume",
			&json!(5),
		)),
		// Oversized, with the right token.
		event(
			&json!({"token": token, "event": "overlay.setting_changed", "key": "audio.volume",
			"value": 6, "scope": "game", "pad": "x".repeat(5000)}),
		),
		// Not JSON, JSON that is not an object, trailing text.
		out(format!("{PREFIX} not json")),
		out(format!("{PREFIX} [1,2,3]")),
		out(format!("{PREFIX} {valid} trailing")),
		// An event this version does not know.
		event(&json!({"token": token, "event": "overlay.format_disk"})),
		// Keys that are not settings of the game scope.
		event(&changed(token, "../config", &json!(1))),
		event(&changed(token, "paths.library_dirs", &json!(["/etc"]))),
		event(&changed(token, "engine.commit", &json!("0".repeat(40)))),
		event(&changed(token, "overlay.hotkey", &json!("F2"))),
		event(&changed(token, "audio.output_device", &json!("Evil"))),
		event(&changed(token, "no.such.key", &json!(1))),
		// Type confusion against the registry.
		event(&changed(token, "video.fps_limit", &json!("60"))),
		event(&changed(token, "video.msaa", &json!(4))),
		event(&changed(token, "video.texture_filter", &json!(true))),
		event(&changed(token, "overlay.hud", &json!(5))),
		event(&changed(token, "audio.volume", &json!(101))),
		event(&changed(token, "video.resolution", &json!("99999x1"))),
		// A global scope claim.
		event(
			&json!({"token": token, "event": "overlay.setting_changed", "key": "audio.volume",
			"value": 7, "scope": "global"}),
		),
	];
	// Bytes that are not UTF-8, inside an otherwise valid line.
	let mut raw =
		format!("{PREFIX} {{\"token\":\"{token}\",\"event\":\"overlay.setting_changed\",")
			.into_bytes();
	raw.extend_from_slice(b"\"key\":\"audio.volume\",\"value\":8,\"scope\":\"game\",\"pad\":\"");
	raw.extend_from_slice(&[0xff, 0xfe, 0xfd]);
	raw.extend_from_slice(b"\"}");
	lines.push(Emit {
		stderr: false,
		bytes: raw,
	});
	lines.push(out("game done"));
	lines
}

/// `plain` filler lines, then one valid change: the run log budget is gone before the event.
pub fn fill_then_event(token: &str, plain: usize) -> Vec<Emit> {
	let mut lines: Vec<Emit> = (0..plain)
		.map(|i| out(format!("filler line {i:08} {}", "f".repeat(100))))
		.collect();
	lines.push(event(&changed(token, "audio.volume", &json!(42))));
	lines
}

/// 300 changes of one key; the last one is 75.
pub fn flood_burst(token: &str) -> Vec<Emit> {
	let mut lines = vec![event(&json!({"token": token, "event": "overlay.opened"}))];
	for i in 0..299 {
		lines.push(event(&changed(
			token,
			"video.fps_limit",
			&json!(20 + i % 300),
		)));
	}
	lines.push(event(&changed(token, "video.fps_limit", &json!(75))));
	lines
}

/// 200 changes, each of a different key.
pub fn flood_distinct(token: &str) -> Vec<Emit> {
	(0..200)
		.map(|i| event(&changed(token, &format!("video.extra_{i:03}"), &json!(i))))
		.collect()
}

/// Lines of the long flood: 100,000 prefixed lines of about 200 bytes, all with the right token.
pub const LONG_FLOOD_LINES: usize = 100_000;

/// One line of the long flood, padded to 200 bytes.
pub fn long_flood_line(token: &str, i: usize) -> Emit {
	let mut text = format!(
		"{PREFIX} {{\"token\":\"{token}\",\"event\":\"overlay.setting_changed\",\"key\":\"video.fps_limit\",\"value\":{},\"scope\":\"game\",\"pad\":\"",
		20 + i % 300
	);
	let close = "\"}";
	while text.len() + close.len() < 200 {
		text.push('p');
	}
	text.push_str(close);
	out(text)
}
