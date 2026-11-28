//! The authenticated event channel of the in-game menu (EPIC-021, D-3, D-16, D-17 and D-18).
//!
//! The runtime reports on its standard output, one line per event: `@@reforge-overlay` at
//! column 0, one space and one JSON object that repeats the per-run token of the settings
//! snapshot. Everything else on the output is guest and engine text and changes nothing. This
//! module parses and validates a line; the byte, rate and log caps are the tap's
//! (`reforge_engine::OverlayTap`), and applying the changes is the coalescer's.

use std::collections::BTreeMap;

use reforge_engine::LogStream;
use serde_json::{Map, Value};

use crate::runtime_settings::OverlayToken;

/// The reserved prefix of an event line. It is followed by one space and the JSON object.
pub const LINE_PREFIX: &str = reforge_engine::OVERLAY_PREFIX;
/// Most bytes of one event line, prefix included; a longer line is counted and not parsed.
pub const MAX_LINE_BYTES: usize = reforge_engine::OVERLAY_MAX_LINE_BYTES;
/// Most distinct keys the coalescer holds pending in one run.
pub const MAX_DISTINCT_KEYS: usize = 64;
/// Most prefixed lines parsed per second.
pub const MAX_LINES_PER_SECOND: u32 = reforge_engine::OVERLAY_MAX_LINES_PER_SECOND;
/// Time between two flushes of the coalescer, in milliseconds.
pub const FLUSH_INTERVAL_MS: u64 = 250;

/// Longest key, string value and list entry accepted from the runtime.
const MAX_TEXT: usize = 256;
/// Most entries of the capability lists.
const MAX_ENTRIES: usize = 64;

/// What the runtime reports it cannot do and what it can change live.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Capabilities {
	/// Keys the renderer cannot honour, with the values it refuses (a list) or `true`.
	pub unsupported: BTreeMap<String, Value>,
	/// Keys that take effect without a restart.
	pub live: Vec<String>,
}

/// A validated event line.
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayEvent {
	/// A setting was changed in the menu; always for the game's own scope.
	SettingChanged {
		/// A registry key, not yet checked against the registry.
		key: String,
		/// A scalar JSON value, not yet checked against the key's type.
		value: Value,
	},
	/// What the renderer supports.
	Capabilities(Capabilities),
	/// The menu opened.
	Opened,
	/// The menu closed after the game was paused for `paused_ms`.
	Closed {
		/// Milliseconds the game stood still.
		paused_ms: u64,
	},
}

/// Why a line is not an event. None of these ever stops the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OverlayLineError {
	/// The line did not come from standard output.
	WrongStream,
	/// No prefix at column 0 followed by one space.
	NoPrefix,
	/// Longer than [`MAX_LINE_BYTES`].
	TooLong,
	/// The line held bytes that are not UTF-8.
	NotUtf8,
	/// Not one JSON object.
	InvalidJson,
	/// The object has no token, or not a text one.
	MissingToken,
	/// The token is not the one of this run.
	WrongToken,
	/// An `event` this version does not know.
	UnknownEvent,
	/// A field is missing, has the wrong type, or is out of bounds.
	BadField,
	/// The scope is not `game` (D-17).
	BadScope,
}

impl OverlayLineError {
	/// A short stable name, used in the end-of-run report.
	#[must_use]
	pub fn reason(self) -> &'static str {
		match self {
			Self::WrongStream => "wrong-stream",
			Self::NoPrefix => "no-prefix",
			Self::TooLong => "too-long",
			Self::NotUtf8 => "not-utf8",
			Self::InvalidJson => "invalid-json",
			Self::MissingToken => "missing-token",
			Self::WrongToken => "wrong-token",
			Self::UnknownEvent => "unknown-event",
			Self::BadField => "bad-field",
			Self::BadScope => "bad-scope",
		}
	}
}

impl std::fmt::Display for OverlayLineError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(self.reason())
	}
}

impl std::error::Error for OverlayLineError {}

/// Parses one output line of the runtime.
///
/// Only a standard-output line that starts with [`LINE_PREFIX`] and a space, is at most
/// [`MAX_LINE_BYTES`] long, holds one JSON object and carries `token` equal to the run's token
/// (constant-time comparison) is an event. The token is checked before anything else of the
/// object is read. The line is text that the output reader already decoded, so a byte that was
/// not UTF-8 appears as U+FFFD and is refused. The function never panics.
///
/// # Errors
/// An [`OverlayLineError`] naming the first rule the line breaks.
pub fn parse_overlay_line(
	stream: LogStream,
	line: &str,
	token: &OverlayToken,
) -> Result<OverlayEvent, OverlayLineError> {
	if stream != LogStream::Stdout {
		return Err(OverlayLineError::WrongStream);
	}
	let body = line
		.strip_prefix(LINE_PREFIX)
		.and_then(|rest| rest.strip_prefix(' '))
		.ok_or(OverlayLineError::NoPrefix)?;
	if line.len() > MAX_LINE_BYTES {
		return Err(OverlayLineError::TooLong);
	}
	if line.contains('\u{fffd}') {
		return Err(OverlayLineError::NotUtf8);
	}
	let Ok(Value::Object(object)) = serde_json::from_str::<Value>(body) else {
		return Err(OverlayLineError::InvalidJson);
	};
	let supplied = object
		.get("token")
		.and_then(Value::as_str)
		.ok_or(OverlayLineError::MissingToken)?;
	if !token.matches(supplied) {
		return Err(OverlayLineError::WrongToken);
	}
	let name = object
		.get("event")
		.and_then(Value::as_str)
		.ok_or(OverlayLineError::BadField)?;
	match name {
		"overlay.setting_changed" => setting_changed(&object),
		"overlay.capabilities" => capabilities(&object),
		"overlay.opened" => Ok(OverlayEvent::Opened),
		"overlay.closed" => {
			let paused_ms = object
				.get("paused_ms")
				.and_then(Value::as_u64)
				.ok_or(OverlayLineError::BadField)?;
			Ok(OverlayEvent::Closed { paused_ms })
		}
		_ => Err(OverlayLineError::UnknownEvent),
	}
}

fn short_text(value: &Value) -> Option<&str> {
	value.as_str().filter(|s| s.len() <= MAX_TEXT)
}

fn setting_changed(object: &Map<String, Value>) -> Result<OverlayEvent, OverlayLineError> {
	if object.get("scope").and_then(Value::as_str) != Some("game") {
		return Err(OverlayLineError::BadScope);
	}
	let key = object
		.get("key")
		.and_then(short_text)
		.filter(|k| !k.is_empty())
		.ok_or(OverlayLineError::BadField)?;
	let value = object.get("value").ok_or(OverlayLineError::BadField)?;
	let scalar = match value {
		Value::Bool(_) | Value::Number(_) => true,
		Value::String(s) => s.len() <= MAX_TEXT,
		Value::Null | Value::Array(_) | Value::Object(_) => false,
	};
	if !scalar {
		return Err(OverlayLineError::BadField);
	}
	Ok(OverlayEvent::SettingChanged {
		key: key.to_owned(),
		value: value.clone(),
	})
}

fn capabilities(object: &Map<String, Value>) -> Result<OverlayEvent, OverlayLineError> {
	let mut caps = Capabilities::default();
	if let Some(unsupported) = object.get("unsupported") {
		let map = unsupported.as_object().ok_or(OverlayLineError::BadField)?;
		if map.len() > MAX_ENTRIES {
			return Err(OverlayLineError::BadField);
		}
		for (key, value) in map {
			let fine = match value {
				Value::Bool(_) => true,
				Value::Array(items) => {
					items.len() <= MAX_ENTRIES && items.iter().all(|i| short_text(i).is_some())
				}
				_ => false,
			};
			if key.len() > MAX_TEXT || !fine {
				return Err(OverlayLineError::BadField);
			}
			caps.unsupported.insert(key.clone(), value.clone());
		}
	}
	if let Some(live) = object.get("live") {
		let items = live.as_array().ok_or(OverlayLineError::BadField)?;
		if items.len() > MAX_ENTRIES {
			return Err(OverlayLineError::BadField);
		}
		for item in items {
			caps.live.push(
				short_text(item)
					.ok_or(OverlayLineError::BadField)?
					.to_owned(),
			);
		}
	}
	Ok(OverlayEvent::Capabilities(caps))
}
