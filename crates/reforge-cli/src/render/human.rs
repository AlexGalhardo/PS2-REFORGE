//! Human output (SDD-050 section 5.3): aligned blocks and tables, sizes, durations, errors,
//! colour and the progress throttle. Everything returns strings or takes injected inputs.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::ErrorReport;

/// Colour is on only when `NO_COLOR` is unset (or empty) and the stream is a terminal.
#[must_use]
pub fn use_color(no_color: Option<&str>, is_terminal: bool) -> bool {
	is_terminal && no_color.is_none_or(str::is_empty)
}

/// Meaning of a coloured word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
	Ok,
	Warn,
	Fail,
}

/// Applies colour codes, or nothing when colour is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
	color: bool,
}

impl Style {
	#[must_use]
	pub fn new(color: bool) -> Self {
		Self { color }
	}

	#[must_use]
	pub fn paint(self, tone: Tone, text: &str) -> String {
		if !self.color {
			return text.to_owned();
		}
		let code = match tone {
			Tone::Ok => "32",
			Tone::Warn => "33",
			Tone::Fail => "31",
		};
		format!("\x1b[{code}m{text}\x1b[0m")
	}
}

/// Makes text safe for a terminal: control characters (escape sequences, carriage returns, NUL)
/// are written in their escaped form, so hostile text cannot move the cursor or recolour output.
#[must_use]
pub fn sanitize(text: &str) -> String {
	text.chars()
		.flat_map(|c| {
			let escaped: Box<dyn Iterator<Item = char>> = if c.is_control() {
				Box::new(c.escape_default())
			} else {
				Box::new(std::iter::once(c))
			};
			escaped
		})
		.collect()
}

/// Aligned `key  value` lines; keys are padded to the longest key.
#[must_use]
pub fn key_value_block(pairs: &[(&str, String)]) -> String {
	let width = pairs
		.iter()
		.map(|(k, _)| k.chars().count())
		.max()
		.unwrap_or(0);
	let mut out = String::new();
	for (key, value) in pairs {
		let _ = writeln!(out, "{key:<width$}  {}", sanitize(value));
	}
	out
}

/// A table with a header row; columns are padded to their widest cell and trailing spaces are
/// trimmed.
#[must_use]
pub fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
	let cells: Vec<Vec<String>> =
		std::iter::once(headers.iter().map(|h| (*h).to_owned()).collect())
			.chain(rows.iter().map(|r| r.iter().map(|c| sanitize(c)).collect()))
			.collect();
	let columns = headers.len();
	let widths: Vec<usize> = (0..columns)
		.map(|i| {
			cells
				.iter()
				.map(|r| r.get(i).map_or(0, |c| c.chars().count()))
				.max()
				.unwrap_or(0)
		})
		.collect();
	let mut out = String::new();
	for row in &cells {
		let mut line = String::new();
		for (i, width) in widths.iter().enumerate() {
			let cell = row.get(i).map_or("", String::as_str);
			let _ = write!(line, "{cell:<width$}  ");
		}
		out.push_str(line.trim_end());
		out.push('\n');
	}
	out
}

/// A JSON value as text for people: an object becomes a key-value block, an array of objects a
/// table (columns are the sorted union of keys), an array of scalars one line per item.
/// Nested values are shown as compact JSON.
#[must_use]
pub fn value_text(value: &Value) -> String {
	match value {
		Value::Object(map) => {
			let pairs: Vec<(&str, String)> = map
				.iter()
				.map(|(k, v)| (k.as_str(), scalar_text(v)))
				.collect();
			key_value_block(&pairs)
		}
		Value::Array(items) if !items.is_empty() && items.iter().all(Value::is_object) => {
			let keys: BTreeSet<&str> = items
				.iter()
				.filter_map(Value::as_object)
				.flat_map(|o| o.keys().map(String::as_str))
				.collect();
			let headers: Vec<String> = keys.iter().map(|k| k.to_uppercase()).collect();
			let header_refs: Vec<&str> = headers.iter().map(String::as_str).collect();
			let rows: Vec<Vec<String>> = items
				.iter()
				.map(|item| {
					keys.iter()
						.map(|k| item.get(*k).map_or_else(String::new, scalar_text))
						.collect()
				})
				.collect();
			table(&header_refs, &rows)
		}
		Value::Array(items) => items
			.iter()
			.map(|v| sanitize(&scalar_text(v)) + "\n")
			.collect(),
		other => sanitize(&scalar_text(other)) + "\n",
	}
}

fn scalar_text(value: &Value) -> String {
	match value {
		Value::String(s) => s.clone(),
		Value::Null => "-".to_owned(),
		other => other.to_string(),
	}
}

/// Binary units with one decimal below 100, none from 100 up: `512 B`, `1.5 KiB`, `112 GiB`.
/// The value is truncated, never rounded up into the next unit.
#[must_use]
pub fn format_size(bytes: u64) -> String {
	const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
	let mut unit = 0;
	while unit + 1 < UNITS.len() && bytes >> (10 * (unit + 1)) > 0 {
		unit += 1;
	}
	if unit == 0 {
		return format!("{bytes} B");
	}
	let scaled_tenths = (u128::from(bytes) * 10) >> (10 * unit);
	let (whole, tenth) = (scaled_tenths / 10, scaled_tenths % 10);
	if whole >= 100 {
		format!("{whole} {}", UNITS[unit])
	} else {
		format!("{whole}.{tenth} {}", UNITS[unit])
	}
}

/// `250ms`, `5s`, `3m13s`, `1h02m03s`; sub-second precision is dropped from one second up.
#[must_use]
pub fn format_duration(d: Duration) -> String {
	let secs = d.as_secs();
	if secs == 0 {
		return format!("{}ms", d.subsec_millis());
	}
	let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
	match (h, m) {
		(0, 0) => format!("{s}s"),
		(0, _) => format!("{m}m{s:02}s"),
		_ => format!("{h}h{m:02}m{s:02}s"),
	}
}

/// `error: <message> [RF-XXXX-NNN]` and an optional `hint: ...` line, both newline-terminated.
#[must_use]
pub fn error_text(error: &ErrorReport, style: Style) -> String {
	let mut out = format!(
		"{} {}",
		style.paint(Tone::Fail, "error:"),
		sanitize(&error.message)
	);
	if let Some(code) = &error.code {
		let _ = write!(out, " [{}]", sanitize(code));
	}
	out.push('\n');
	if let Some(hint) = &error.hint {
		let _ = writeln!(out, "hint: {}", sanitize(hint));
	}
	out
}

/// Source of elapsed time, injected so tests never wait.
pub trait Clock {
	fn elapsed(&self) -> Duration;
}

/// Monotonic clock started at construction.
pub struct SystemClock(Instant);

impl SystemClock {
	#[must_use]
	pub fn start() -> Self {
		Self(Instant::now())
	}
}

impl Clock for SystemClock {
	fn elapsed(&self) -> Duration {
		self.0.elapsed()
	}
}

/// Limits progress updates: ten per second on a terminal, one per second otherwise.
#[derive(Debug)]
pub struct Throttle {
	min_interval: Duration,
	last: Option<Duration>,
}

impl Throttle {
	#[must_use]
	pub fn new(terminal: bool) -> Self {
		let min_interval = if terminal {
			Duration::from_millis(100)
		} else {
			Duration::from_secs(1)
		};
		Self {
			min_interval,
			last: None,
		}
	}

	/// True when an update may be shown now; the first update is always allowed.
	pub fn allow(&mut self, clock: &dyn Clock) -> bool {
		let now = clock.elapsed();
		let due = self
			.last
			.is_none_or(|last| now.saturating_sub(last) >= self.min_interval);
		if due {
			self.last = Some(now);
		}
		due
	}
}

#[cfg(test)]
mod tests {
	use std::cell::Cell;

	use super::*;

	struct FakeClock(Cell<Duration>);

	impl FakeClock {
		fn at(ms: u64) -> Self {
			Self(Cell::new(Duration::from_millis(ms)))
		}
		fn set(&self, ms: u64) {
			self.0.set(Duration::from_millis(ms));
		}
	}

	impl Clock for FakeClock {
		fn elapsed(&self) -> Duration {
			self.0.get()
		}
	}

	#[test]
	fn key_value_block_golden() {
		let block = key_value_block(&[
			("serial", "SLUS-21672".to_owned()),
			("region", "NTSC-U".to_owned()),
			("boot executable", "SLUS_216.72".to_owned()),
		]);
		assert_eq!(
			block,
			"serial           SLUS-21672\nregion           NTSC-U\nboot executable  SLUS_216.72\n"
		);
	}

	#[test]
	fn table_golden_with_trimmed_trailing_space() {
		let t = table(
			&["KEY", "VALUE", "NOTE"],
			&[
				vec!["run.scale".to_owned(), "1".to_owned(), String::new()],
				vec![
					"run.backend".to_owned(),
					"auto".to_owned(),
					"not yet applied".to_owned(),
				],
			],
		);
		assert_eq!(
			t,
			"KEY          VALUE  NOTE\nrun.scale    1\nrun.backend  auto   not yet applied\n"
		);
	}

	#[test]
	fn value_text_object_array_and_scalars() {
		use serde_json::json;
		assert_eq!(
			value_text(&json!({ "removed": "SLUS-21672", "n": 2, "none": null })),
			"n        2\nnone     -\nremoved  SLUS-21672\n"
		);
		assert_eq!(
			value_text(&json!([{ "id": "a", "state": "built" }, { "id": "b" }])),
			"ID  STATE\na   built\nb\n"
		);
		assert_eq!(value_text(&json!(["x", 3])), "x\n3\n");
		assert_eq!(value_text(&json!("plain")), "plain\n");
		assert_eq!(value_text(&json!({ "o": { "a": 1 } })), "o  {\"a\":1}\n");
		assert_eq!(value_text(&json!([])), "");
	}

	#[test]
	fn short_rows_do_not_panic() {
		let t = table(&["A", "B"], &[vec!["x".to_owned()]]);
		assert_eq!(t, "A  B\nx\n");
		assert_eq!(table(&["A"], &[]), "A\n");
	}

	#[test]
	fn size_formatting_table() {
		for (bytes, want) in [
			(0, "0 B"),
			(1023, "1023 B"),
			(1024, "1.0 KiB"),
			(1536, "1.5 KiB"),
			(1024 * 1024 - 1, "1023 KiB"),
			(1024 * 1024, "1.0 MiB"),
			(100 * 1024 * 1024, "100 MiB"),
			(112 * 1024 * 1024 * 1024, "112 GiB"),
			(4_700_000_000, "4.3 GiB"),
			(u64::MAX, "16383 PiB"),
		] {
			assert_eq!(format_size(bytes), want, "{bytes}");
		}
	}

	#[test]
	fn duration_formatting_table() {
		for (ms, want) in [
			(0, "0ms"),
			(250, "250ms"),
			(999, "999ms"),
			(1000, "1s"),
			(5400, "5s"),
			(59_999, "59s"),
			(60_000, "1m00s"),
			(193_000, "3m13s"),
			(3_600_000, "1h00m00s"),
			(3_723_000, "1h02m03s"),
			(100 * 3_600_000, "100h00m00s"),
		] {
			assert_eq!(format_duration(Duration::from_millis(ms)), want, "{ms}");
		}
	}

	#[test]
	fn error_golden_with_and_without_hint() {
		let plain = Style::new(false);
		let e = ErrorReport {
			code: Some("RF-DISC-003".to_owned()),
			message: "not a PS2 disc".to_owned(),
			hint: Some("check the image".to_owned()),
			exit_code: 12,
		};
		assert_eq!(
			error_text(&e, plain),
			"error: not a PS2 disc [RF-DISC-003]\nhint: check the image\n"
		);
		let e = ErrorReport {
			code: None,
			message: "boom".to_owned(),
			hint: None,
			exit_code: 1,
		};
		assert_eq!(error_text(&e, plain), "error: boom\n");
	}

	#[test]
	fn hostile_text_cannot_inject_escape_sequences_or_lines() {
		let e = ErrorReport {
			code: Some("RF-IO-001".to_owned()),
			message: "bad\x1b[2J\rname\nnext".to_owned(),
			hint: None,
			exit_code: 30,
		};
		let text = error_text(&e, Style::new(false));
		assert_eq!(text.lines().count(), 1);
		assert!(!text.contains('\x1b'));
		assert!(!text.contains('\r'));
		assert!(text.contains("\\u{1b}[2J\\rname\\nnext"));
	}

	#[test]
	fn colour_codes_only_when_enabled() {
		let e = ErrorReport {
			code: None,
			message: "m".to_owned(),
			hint: None,
			exit_code: 1,
		};
		assert!(!error_text(&e, Style::new(false)).contains('\x1b'));
		assert!(error_text(&e, Style::new(true)).contains("\x1b[31m"));
		assert_eq!(Style::new(false).paint(Tone::Ok, "ok"), "ok");
		assert_eq!(Style::new(true).paint(Tone::Ok, "ok"), "\x1b[32mok\x1b[0m");
		assert_eq!(Style::new(true).paint(Tone::Warn, "w"), "\x1b[33mw\x1b[0m");
	}

	#[test]
	fn colour_decision() {
		assert!(use_color(None, true));
		assert!(use_color(Some(""), true));
		assert!(!use_color(Some("1"), true));
		assert!(!use_color(None, false));
		assert!(!use_color(Some("1"), false));
	}

	#[test]
	fn throttle_on_a_terminal_allows_ten_updates_per_second() {
		let clock = FakeClock::at(0);
		let mut t = Throttle::new(true);
		assert!(t.allow(&clock));
		clock.set(50);
		assert!(!t.allow(&clock));
		clock.set(99);
		assert!(!t.allow(&clock));
		clock.set(100);
		assert!(t.allow(&clock));
		clock.set(150);
		assert!(!t.allow(&clock));
		clock.set(200);
		assert!(t.allow(&clock));
	}

	#[test]
	fn throttle_without_a_terminal_allows_one_update_per_second() {
		let clock = FakeClock::at(5000);
		let mut t = Throttle::new(false);
		assert!(t.allow(&clock));
		let mut shown = 0;
		for ms in (5001..6000).step_by(10) {
			clock.set(ms);
			shown += u32::from(t.allow(&clock));
		}
		assert_eq!(shown, 0);
		clock.set(6000);
		assert!(t.allow(&clock));
	}

	#[test]
	fn real_clock_is_monotonic() {
		let c = SystemClock::start();
		let a = c.elapsed();
		assert!(c.elapsed() >= a);
	}

	#[test]
	fn rendered_output_is_ascii_without_emoji() {
		let all = format!(
			"{}{}{}{}{}",
			key_value_block(&[("k", "v".to_owned())]),
			table(&["A"], &[vec!["x".to_owned()]]),
			format_size(1 << 30),
			format_duration(Duration::from_secs(193)),
			error_text(
				&ErrorReport {
					code: Some("RF-CFG-004".to_owned()),
					message: "m".to_owned(),
					hint: Some("h".to_owned()),
					exit_code: 2
				},
				Style::new(false)
			),
		);
		assert!(all.is_ascii());
	}
}
