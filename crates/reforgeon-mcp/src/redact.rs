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
//! - Quotes (a security review changed this; the plan says "up to the next quote"): a quote does not
//!   end an unquoted path, so `C:\Users\O'Name\x` is hidden whole. A path that starts right after a
//!   quote ends only at the same quote when a space, a closing punctuation mark or the end of the
//!   string follows it; with no such quote the rest of the string is hidden.
//! - Colon (the plan contradicts itself: rule 3 has no colon rule, but the corpus keeps
//!   `failed to open C:\x\y: denied` readable around the path): an unquoted path ends at its last `: `
//!   only when what follows, up to a hard delimiter or the end, has no separator, dot, quote or
//!   colon. In every other case the rest is hidden. This can still show the end of a last segment
//!   such as `a: b` (it shows ` b`). It is not solved: the reviewer decides. A colon never ends a
//!   quoted path.
//! - Rooted paths (`/seg/seg`, `\seg\seg`) may have spaces and quotes inside a segment; the second
//!   separator is looked for before a hard delimiter (`<`, `>`, `|`, a line break). More text than
//!   necessary may be hidden.
//! - The data directory text is accepted only before a separator, the end of the string or a clear
//!   delimiter (a character that a Windows file name cannot have, or a colon and a space). The
//!   neighbours `RF backup`, `RF (old)` and `RF+1` are not it, and the path scan hides all of them.
//! - The data directory text and the user and host names are matched without regard to case on every
//!   host, and the two separators are the same character.

use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::limits::{MAX_ENGINE_TEXT_CHARS, MAX_STRING_CHARS};

/// A value nested deeper than this is replaced by `null`.
pub const MAX_DEPTH: usize = 64;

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
				.is_none_or(|c| c.is_whitespace() || is_quote(*c) || is_hard(*c));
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
/// must be followed by a separator, the end of the string or a clear delimiter. A clear delimiter
/// is a character that a file name cannot have on Windows (`"`, `<`, `>`, `|`, `?`, `*`) or a colon
/// and a space. A space or any other character that a name can have is not one: the neighbour
/// `RF backup` is another folder, and the path scan hides all of it.
fn match_data_dir(chars: &[char], start: usize, dir: &[char]) -> Option<usize> {
	let end = start.checked_add(dir.len())?;
	let window = chars.get(start..end)?;
	if !window.iter().zip(dir).all(|(a, b)| same_char(*a, *b)) {
		return None;
	}
	match chars.get(end) {
		None => Some(end),
		Some(c) if is_separator(*c) || matches!(c, '"' | '<' | '>' | '|' | '?' | '*') => Some(end),
		Some(':') if chars.get(end + 1).is_none_or(|n| *n == ' ') => Some(end),
		Some(_) => None,
	}
}

fn is_quote(c: char) -> bool {
	matches!(c, '"' | '\'' | '`')
}

/// A hard delimiter: `<`, `>` and `|` cannot be in a Windows file name, and a line break is not
/// one either. An unquoted path ends at one.
fn is_hard(c: char) -> bool {
	matches!(c, '<' | '>' | '|' | '\n' | '\r')
}

/// What may follow the quote that closes a quoted path: a space, or a punctuation mark that ends a
/// phrase. A letter or a digit after a quote means that the quote is part of a name.
fn is_closing_delimiter(c: char) -> bool {
	c.is_whitespace() || matches!(c, ',' | ';' | ':' | ')' | ']' | '}' | '<' | '>' | '|')
}

/// Whether a path token may start after `previous`.
fn is_boundary(previous: Option<char>) -> bool {
	previous.is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
}

/// Whether a rooted path with at least two segments starts at `i`, where `chars[i]` is a
/// separator. A segment may hold spaces and quotes; the second separator must come before a hard
/// delimiter, and something other than a space must follow it. The search stops at the next
/// separator, so the scans of all the starts of a string add up to one pass over it.
fn rooted_path_starts(chars: &[char], i: usize) -> bool {
	let mut j = i + 1;
	while chars
		.get(j)
		.is_some_and(|c| !is_separator(*c) && !is_hard(*c))
	{
		j += 1;
	}
	j > i + 1
		&& chars.get(j).is_some_and(|c| is_separator(*c))
		&& chars
			.get(j + 1)
			.is_some_and(|c| !c.is_whitespace() && !is_hard(*c))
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
	rooted_path_starts(chars, i)
}

/// The end of the token that starts at `start`. When text is unclear the token is longer.
///
/// - After a quote, the token runs to the closing quote, the same quote that a delimiter or the end
///   of the string follows; with none, to the end of the string. Nothing else ends it.
/// - Without a quote, a quote does not end the token. It ends at a hard delimiter or at the end of
///   the string, except that it ends at the last `: ` (a colon and a space) of that stretch when
///   nothing after it holds a separator, a dot, a quote or a colon: the plain error shape
///   `<path>: denied`. A name such as `a: b` as the last segment can still show its end that way.
fn token_end(chars: &[char], start: usize) -> usize {
	let opener = start
		.checked_sub(1)
		.and_then(|p| chars.get(p))
		.copied()
		.filter(|c| is_quote(*c));
	if let Some(quote) = opener {
		return (start..chars.len())
			.find(|&j| {
				chars[j] == quote
					&& chars
						.get(j + 1)
						.is_none_or(|next| is_closing_delimiter(*next))
			})
			.unwrap_or(chars.len());
	}
	let stretch_end = (start..chars.len())
		.find(|&j| is_hard(chars[j]))
		.unwrap_or(chars.len());
	let last_colon_space = (start..stretch_end.saturating_sub(1))
		.rev()
		.find(|&j| chars[j] == ':' && chars[j + 1] == ' ');
	match last_colon_space {
		Some(colon)
			if chars[colon + 2..stretch_end]
				.iter()
				.all(|c| !is_separator(*c) && *c != '.' && !is_quote(*c) && *c != ':') =>
		{
			colon
		}
		_ => stretch_end,
	}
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
