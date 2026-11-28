//! Text from a disc, the engine or an error message is untrusted: it is cleaned and bounded
//! before it reaches a `Text` element (EPIC-008 section 10).

use std::collections::VecDeque;

pub const MAX_TITLE: usize = 120;
pub const MAX_ERROR: usize = 400;
pub const MAX_LOG_LINE: usize = 512;
pub const MAX_LOG_LINES: usize = 500;

const ELLIPSIS: char = '\u{2026}';

/// Characters that change text direction or are invisible; they are dropped.
fn is_hidden_format(c: char) -> bool {
	matches!(c,
		'\u{061C}'
		| '\u{200B}'..='\u{200F}'
		| '\u{202A}'..='\u{202E}'
		| '\u{2060}'..='\u{2064}'
		| '\u{2066}'..='\u{2069}'
		| '\u{FEFF}')
}

/// Replaces line breaks and tabs by a space, drops other control and direction-changing
/// characters, and cuts the result to `max_chars` characters (ending in an ellipsis).
#[must_use]
pub fn sanitize(input: &str, max_chars: usize) -> String {
	let mut out = String::new();
	let mut count = 0;
	for c in input.chars() {
		let c = match c {
			'\n' | '\r' | '\t' => ' ',
			c if c.is_control() || is_hidden_format(c) => continue,
			c => c,
		};
		if count == max_chars {
			out.pop();
			out.push(ELLIPSIS);
			return out;
		}
		out.push(c);
		count += 1;
	}
	out
}

/// `m:ss`, or `h:mm:ss` from one hour.
#[must_use]
pub fn elapsed(ms: u64) -> String {
	let total = ms / 1000;
	let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
	if h > 0 {
		format!("{h}:{m:02}:{s:02}")
	} else {
		format!("{m}:{s:02}")
	}
}

/// A byte count in binary units, one decimal.
#[must_use]
pub fn bytes_text(bytes: u64) -> String {
	const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
	let mut value = bytes;
	let mut unit = 0;
	let mut rest = 0;
	while value >= 1024 && unit < UNITS.len() - 1 {
		rest = value % 1024;
		value /= 1024;
		unit += 1;
	}
	if unit == 0 {
		format!("{value} B")
	} else {
		format!("{value}.{} {}", rest * 10 / 1024, UNITS[unit])
	}
}

/// Up to two letters or digits from a title, for the generated cover.
#[must_use]
pub fn monogram(title: &str, serial: &str) -> String {
	let words: Vec<&str> = title.split_whitespace().collect();
	let mut out: String = words
		.iter()
		.filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
		.take(2)
		.collect();
	if out.is_empty() {
		out = serial
			.chars()
			.filter(|c| c.is_alphanumeric())
			.take(2)
			.collect();
	}
	out.to_uppercase()
}

/// The last `MAX_LOG_LINES` lines of a job log, each cut to `MAX_LOG_LINE` characters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogRing {
	lines: VecDeque<(u8, String)>,
	dropped: usize,
}

impl LogRing {
	/// `level` is 0 for info and debug, 1 for warn and 2 for error.
	pub fn push(&mut self, level: u8, line: &str) {
		if self.lines.len() == MAX_LOG_LINES {
			self.lines.pop_front();
			self.dropped += 1;
		}
		self.lines.push_back((level, sanitize(line, MAX_LOG_LINE)));
	}

	#[must_use]
	pub fn len(&self) -> usize {
		self.lines.len()
	}

	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.lines.is_empty()
	}

	/// Lines that fell off the front.
	#[must_use]
	pub fn dropped(&self) -> usize {
		self.dropped
	}

	pub fn iter(&self) -> impl Iterator<Item = (u8, &str)> {
		self.lines.iter().map(|(l, s)| (*l, s.as_str()))
	}

	/// The whole tail as text for the Copy log action.
	#[must_use]
	pub fn to_text(&self) -> String {
		let mut out = String::new();
		for (_, line) in self.iter() {
			out.push_str(line);
			out.push('\n');
		}
		out
	}
}
