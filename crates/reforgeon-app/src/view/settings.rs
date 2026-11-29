//! Rows of the generic settings editor, generated from the registry (EPIC-008 D-13).

use reforgeon_core::{KeyInfo, ResolvedValue, Source};
use serde_json::Value;

use super::text::{MAX_TITLE, sanitize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
	Toggle,
	Choice,
	Stepper,
	Text,
}

impl Control {
	#[must_use]
	pub fn word(self) -> &'static str {
		match self {
			Self::Toggle => "toggle",
			Self::Choice => "choice",
			Self::Stepper => "stepper",
			Self::Text => "text",
		}
	}
}

/// One key as the editor shows it.
#[allow(
	clippy::struct_excessive_bools,
	reason = "a flat row of independent display flags"
)]
#[derive(Debug, Clone, PartialEq)]
pub struct SettingView {
	pub key: String,
	pub control: Control,
	pub value: String,
	pub bool_value: bool,
	pub source: String,
	pub not_applied: bool,
	pub choices: Vec<String>,
	pub range: String,
	pub can_reset: bool,
	pub game_scope: bool,
}

#[must_use]
pub fn control_for(info: &KeyInfo) -> Control {
	match info.value_type {
		"bool" => Control::Toggle,
		"choice" => Control::Choice,
		"int" => Control::Stepper,
		_ => Control::Text,
	}
}

#[must_use]
pub fn display(value: &Value) -> String {
	match value {
		Value::String(s) => sanitize(s, MAX_TITLE),
		Value::Null => String::new(),
		other => sanitize(&other.to_string(), MAX_TITLE),
	}
}

/// Keys that the settings screen never shows (SDD-000 section 9.1).
const HIDDEN: [&str; 1] = ["paths.output_dir"];

/// Rows for the registry keys with their resolved values, without the hidden ones. With `per_game`, only the keys that
/// have a per-game scope (a global-only key is not offered there).
#[must_use]
pub fn rows(registry: &[KeyInfo], resolved: &[ResolvedValue], per_game: bool) -> Vec<SettingView> {
	registry
		.iter()
		.filter(|k| !per_game || k.per_game)
		.filter(|k| !HIDDEN.contains(&k.name))
		.filter_map(|k| {
			let r = resolved.iter().find(|r| r.key == k.name)?;
			let range = match (k.minimum, k.maximum) {
				(Some(lo), Some(hi)) => format!("{lo} to {hi}"),
				_ => String::new(),
			};
			Some(SettingView {
				key: k.name.to_owned(),
				control: control_for(k),
				value: display(&r.value),
				bool_value: r.value.as_bool().unwrap_or(false),
				source: r.source.as_str().to_owned(),
				not_applied: r.not_applied || !k.applied,
				choices: k.choices.iter().map(|c| (*c).to_owned()).collect(),
				range,
				can_reset: matches!(r.source, Source::Global | Source::Game),
				game_scope: k.per_game,
			})
		})
		.collect()
}

/// The raw text to give `SettingsStore::set` for a stepper moved by `delta`, kept inside the range.
#[must_use]
pub fn stepped(info: &KeyInfo, current: &str, delta: i64) -> String {
	let now: i64 = current.trim().parse().unwrap_or(0);
	let mut next = now.saturating_add(delta);
	if let Some(lo) = info.minimum {
		next = next.max(lo);
	}
	if let Some(hi) = info.maximum {
		next = next.min(hi);
	}
	next.to_string()
}
