//! The output filter (`EPIC-019` section 6.5, `TASK-353`): the only code that prepares a response.
//!
//! [`redact_value`] walks a JSON value and applies, to every string and every key, the rules of the
//! plan in this order: 7 (hidden and control characters), 2 (path keys are removed), 3 (the data
//! directory text becomes relative, then path-like substrings become `<path>`), 4 (the user and
//! the host name become `<user>` and `<host>` as whole words) and 5 (length caps). Rule 6 holds by
//! construction: the function takes and returns a JSON value, and a value nested deeper than
//! [`MAX_DEPTH`] is replaced by `null`, so nothing it cannot walk is returned.
//!
//! Where this code reads the plan more strictly than the plan's wording (more text is filtered, never
//! less):
//!
//! - A path token may start after any character that is not a letter, a digit or `_`, not only after
//!   a space, a quote, `(`, `=` or `:`.
//! - A token ends at a line break, `<`, `>`, `|`, a quote, or a colon that is followed by a space or the
//!   end of the string. The colon rule is what keeps `failed to open C:\x\y: denied` readable around
//!   the path. A token that a quote opened ends only at the same quote, so a path with an apostrophe
//!   is replaced whole. Spaces do not end a token.
//! - The data directory text and the user and host names are matched without regard to case on every
//!   host, and the two separators are the same character.

use std::path::PathBuf;

use serde_json::{Map, Value};

/// A value nested deeper than this is replaced by `null`.
pub const MAX_DEPTH: usize = 64;

const MAX_STRING_CHARS: usize = 4096;
const MAX_ENGINE_TEXT_CHARS: usize = 256;
const PATH_MARK: &str = "<path>";
const CUT_MARK: &str = "...";

/// Keys that never leave the process, compared without regard to case after rule 7.
const DENIED_KEYS: [&str; 7] = [
	"image_path",
	"path",
	"dir",
	"home",
	"user",
	"username",
	"host",
];

/// Keys of engine-sourced text that is cut shorter.
const ENGINE_TEXT_KEYS: [&str; 2] = ["detail", "hint"];

/// What the filter needs to know about this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactContext {
	/// The data directory of the core; its text becomes the relative form.
	pub data_dir: PathBuf,
	/// The current user name, read once at start-up.
	pub user: Option<String>,
	/// The host name, read once at start-up.
	pub host: Option<String>,
}

/// Filters a response value. Every string and every key is cleaned; see the module comment.
#[must_use]
pub fn redact_value(value: Value, ctx: &RedactContext) -> Value {
	let prepared = Prepared::new(ctx);
	walk(value, 0, &prepared)
}

/// The context in the form the scanners use, built once per call.
struct Prepared {
	data_dir: Vec<char>,
	user: Vec<char>,
	host: Vec<char>,
}

impl Prepared {
	fn new(ctx: &RedactContext) -> Self {
		let dir = ctx.data_dir.to_string_lossy();
		Self {
			data_dir: clean_chars(dir.trim_end_matches(['/', '\\']))
				.chars()
				.collect(),
			user: name_chars(ctx.user.as_deref()),
			host: name_chars(ctx.host.as_deref()),
		}
	}
}

fn name_chars(name: Option<&str>) -> Vec<char> {
	let trimmed = name.map(str::trim).filter(|n| !n.is_empty());
	trimmed.map_or_else(Vec::new, |n| n.chars().collect())
}

fn walk(value: Value, depth: usize, prepared: &Prepared) -> Value {
	if depth > MAX_DEPTH {
		return Value::Null;
	}
	match value {
		Value::String(s) => Value::String(filter_text(&s, MAX_STRING_CHARS, prepared)),
		Value::Array(items) => Value::Array(
			items
				.into_iter()
				.map(|v| walk(v, depth + 1, prepared))
				.collect(),
		),
		Value::Object(map) => {
			let mut out = Map::new();
			for (key, v) in map {
				let key = clean_chars(&key);
				if DENIED_KEYS.iter().any(|d| key.eq_ignore_ascii_case(d)) {
					continue;
				}
				let engine_text = ENGINE_TEXT_KEYS.iter().any(|d| key.eq_ignore_ascii_case(d));
				let value = match v {
					Value::String(s) if engine_text => {
						Value::String(filter_text(&s, MAX_ENGINE_TEXT_CHARS, prepared))
					}
					other => walk(other, depth + 1, prepared),
				};
				out.insert(filter_cleaned(&key, MAX_STRING_CHARS, prepared), value);
			}
			Value::Object(out)
		}
		other => other,
	}
}

/// Rules 7, 3, 4 and 5 for one string.
fn filter_text(text: &str, cap: usize, prepared: &Prepared) -> String {
	filter_cleaned(&clean_chars(text), cap, prepared)
}

/// Rules 3, 4 and 5 for a string that rule 7 has already cleaned.
fn filter_cleaned(cleaned: &str, cap: usize, prepared: &Prepared) -> String {
	let relative = relative_to_data_dir(cleaned, &prepared.data_dir);
	let no_paths = replace_paths(&relative);
	let no_user = replace_word(&no_paths, &prepared.user, "<user>");
	let no_host = replace_word(&no_user, &prepared.host, "<host>");
	cut(&no_host, cap)
}

// ---- rule 7 ----

/// Characters that are not `char::is_control` but are invisible or change how text reads: the
/// invisible format set of the command line's `human::sanitize` (re-implemented here because this
/// crate does not depend on the command line) plus the variation selectors, which the terminal
/// output keeps but a model reading the text must not receive.
fn is_hidden(c: char) -> bool {
	matches!(
		c,
		'\u{00AD}'
			| '\u{0600}'..='\u{0605}'
			| '\u{061C}'
			| '\u{06DD}'
			| '\u{070F}'
			| '\u{0890}'..='\u{0891}'
			| '\u{08E2}'
			| '\u{115F}'..='\u{1160}'
			| '\u{17B4}'..='\u{17B5}'
			| '\u{180B}'..='\u{180F}'
			| '\u{200B}'..='\u{200F}'
			| '\u{2028}'..='\u{202E}'
			| '\u{2060}'..='\u{206F}'
			| '\u{3164}'
			| '\u{FE00}'..='\u{FE0F}'
			| '\u{FEFF}'
			| '\u{FFA0}'
			| '\u{FFF0}'..='\u{FFFB}'
			| '\u{110BD}'
			| '\u{110CD}'
			| '\u{13430}'..='\u{1343F}'
			| '\u{1BCA0}'..='\u{1BCA3}'
			| '\u{1D173}'..='\u{1D17A}'
			| '\u{E0000}'..='\u{E0FFF}'
	)
}

/// Rule 7: a control character (category `Cc`) becomes one space, a hidden character is removed.
fn clean_chars(text: &str) -> String {
	text.chars()
		.filter_map(|c| {
			if c.is_control() {
				Some(' ')
			} else if is_hidden(c) {
				None
			} else {
				Some(c)
			}
		})
		.collect()
}

// ---- rule 3 ----

fn is_separator(c: char) -> bool {
	c == '/' || c == '\\'
}

fn same_char(a: char, b: char) -> bool {
	(is_separator(a) && is_separator(b)) || a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// Replaces every occurrence of the data directory text by the relative form: the text after it
/// without the separator, or `.` when nothing relative follows.
fn relative_to_data_dir(text: &str, dir: &[char]) -> String {
	if dir.is_empty() {
		return text.to_owned();
	}
	let chars: Vec<char> = text.chars().collect();
	let mut out = String::with_capacity(text.len());
	let mut i = 0;
	while i < chars.len() {
		let previous = i.checked_sub(1).map(|p| chars[p]);
		if let Some(end) = match_data_dir(&chars, i, dir).filter(|_| is_boundary(previous)) {
			let mut next = end;
			if chars.get(next).copied().is_some_and(is_separator) {
				next += 1;
			}
			let rest_is_empty = chars
				.get(next)
				.is_none_or(|c| c.is_whitespace() || is_quote(*c) || is_stop(*c));
			if rest_is_empty || next == end {
				out.push('.');
			}
			i = next;
		} else {
			out.push(chars[i]);
			i += 1;
		}
	}
	out
}

/// The end of the data directory text at `start`, when it is there as a whole directory name: it
/// must be followed by a separator, the end of the string or a character that cannot continue a
/// name.
fn match_data_dir(chars: &[char], start: usize, dir: &[char]) -> Option<usize> {
	let end = start.checked_add(dir.len())?;
	let window = chars.get(start..end)?;
	if !window.iter().zip(dir).all(|(a, b)| same_char(*a, *b)) {
		return None;
	}
	match chars.get(end) {
		Some(c) if !is_separator(*c) && (c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) => {
			None
		}
		_ => Some(end),
	}
}

fn is_quote(c: char) -> bool {
	matches!(c, '"' | '\'' | '`')
}

fn is_stop(c: char) -> bool {
	matches!(c, '<' | '>' | '|' | '\n' | '\r')
}

/// Whether a path token may start after `previous`.
fn is_boundary(previous: Option<char>) -> bool {
	previous.is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
}

/// A character that may be part of a path segment for the rooted form.
fn is_segment_char(c: char) -> bool {
	!is_separator(c) && !c.is_whitespace() && !is_quote(c) && !is_stop(c)
}

/// Whether a path-like token starts at `i`.
fn starts_path(chars: &[char], i: usize) -> bool {
	let at = |k: usize| chars.get(i + k).copied();
	let first = chars[i];
	if first.is_ascii_alphabetic() {
		return at(1) == Some(':') && at(2).is_some_and(is_separator);
	}
	if first == '~' {
		return at(1).is_some_and(is_separator);
	}
	if !is_separator(first) {
		return false;
	}
	let second = at(1);
	if second.is_some_and(is_separator) {
		return true;
	}
	if first == '\\' && second == Some('?') && at(2) == Some('?') && at(3) == Some('\\') {
		return true;
	}
	// A rooted path with at least two segments: /seg/seg.
	let mut k = 1;
	while at(k).is_some_and(is_segment_char) {
		k += 1;
	}
	k > 1 && at(k).is_some_and(is_separator) && at(k + 1).is_some_and(is_segment_char)
}

/// The end of the token that starts at `start`.
fn token_end(chars: &[char], start: usize) -> usize {
	let opener = start
		.checked_sub(1)
		.and_then(|p| chars.get(p))
		.copied()
		.filter(|c| is_quote(*c));
	let mut j = start;
	while let Some(&c) = chars.get(j) {
		let ends = is_stop(c)
			|| match opener {
				Some(q) => c == q,
				None => is_quote(c),
			}
			|| (c == ':' && chars.get(j + 1).is_none_or(|n| *n == ' '));
		if ends {
			break;
		}
		j += 1;
	}
	j
}

/// Replaces every path-like token by `<path>`.
fn replace_paths(text: &str) -> String {
	let chars: Vec<char> = text.chars().collect();
	let mut out = String::with_capacity(text.len());
	let mut i = 0;
	while i < chars.len() {
		let previous = i.checked_sub(1).map(|p| chars[p]);
		if is_boundary(previous) && starts_path(&chars, i) {
			let end = token_end(&chars, i).max(i + 1);
			out.push_str(PATH_MARK);
			i = end;
		} else {
			out.push(chars[i]);
			i += 1;
		}
	}
	out
}

// ---- rule 4 ----

/// Replaces every whole-word, case-insensitive occurrence of `word` by `replacement`.
fn replace_word(text: &str, word: &[char], replacement: &str) -> String {
	if word.is_empty() {
		return text.to_owned();
	}
	let chars: Vec<char> = text.chars().collect();
	let mut out = String::with_capacity(text.len());
	let mut i = 0;
	while i < chars.len() {
		let end = i + word.len();
		let fits = chars.get(i..end).is_some_and(|w| {
			w.iter().zip(word).all(|(a, b)| same_char(*a, *b))
				&& i.checked_sub(1)
					.map(|p| chars[p])
					.is_none_or(|c| !c.is_alphanumeric())
				&& chars.get(end).is_none_or(|c| !c.is_alphanumeric())
		});
		if fits {
			out.push_str(replacement);
			i = end;
		} else {
			out.push(chars[i]);
			i += 1;
		}
	}
	out
}

// ---- rule 5 ----

/// Cuts to `max` characters in total, the cut mark included, on a character boundary.
fn cut(text: &str, max: usize) -> String {
	if text.chars().count() <= max {
		return text.to_owned();
	}
	let keep = max.saturating_sub(CUT_MARK.len());
	let mut out: String = text.chars().take(keep).collect();
	out.push_str(CUT_MARK);
	out
}
