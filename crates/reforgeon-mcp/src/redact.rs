//! The output filter (`EPIC-019` section 6.5, `TASK-353`): the only code that prepares a response.
//!
//! [`redact_value`] walks a JSON value and applies, to every string and every key, these steps in
//! this order: rule 7 (hidden characters, terminal sequences, control characters), rule 2 (path keys
//! are removed), rule 3 (one scan that hides the paths and makes a path in the data folder
//! relative), rule 4 (the user and host names), rule 5 (length caps). Rule 6 holds by construction:
//! the function takes and returns a JSON value, and a value nested deeper than [`MAX_DEPTH`] is
//! replaced by `null`, so nothing it cannot walk is returned.
//!
//! # What this code does differently from the plan (more text is hidden, never less)
//!
//! Section 6.5 rule 3 ends a path at a quote, `<`, `>`, `|` or a line break, and the TASK-353 row
//! keeps the text around each path. Three security reviews showed that free text never says where a
//! path ends: every one of those characters can be in a file name, and rule 7 has already turned the
//! line breaks into spaces. So:
//!
//! - **Where a path ends.** Once a path starts, everything to the end of the string is hidden,
//!   delimiters and line breaks included, and so is the text between two paths. Two exceptions, and
//!   nothing else: (a) the path starts right after a quote, the last character of the string is that
//!   same quote, and that quote is nowhere else between them: only that last quote is kept
//!   (`at "/home/x/y"` gives `at "<path>"`); (b) the whole string ends with the one known suffix
//!   `: denied`, which is kept (`failed to open C:\x\y: denied`). The list has one entry and grows
//!   only by a reviewed change. A file can be named `x: denied`; then the suffix is all that shows,
//!   and it is not private. A path that starts after a quote and ends in neither way, or that could
//!   take either exception, is hidden to the end.
//! - **What starts a path** (the text before the first start stays). A drive form `X:\`, a UNC or
//!   device form (`\\`, `//`, `\??\`) after any character, a letter included (`-IC:\x`). A home
//!   form `~/`, a rooted form and `..` followed by a separator after a character that is not a
//!   letter, a digit or `_`, or after a flag (`-L/home/x/y`). A rooted form is a separator, one
//!   character or more, and a second separator anywhere after them, with no rule for spaces,
//!   quotes or delimiters, so ordinary text with two slashes can be hidden.
//! - **Rule 7 goes further than the plan.** Hidden characters (the set of the command line's
//!   `human::sanitize`, the variation selectors and the Mongolian ones too) are removed first, so
//!   they cannot split a sequence or a path. Then complete ANSI CSI and OSC sequences, in the `ESC`
//!   form and the one-character C1 form, are replaced by one space, **with their visible letters**
//!   (`[31m`), because after `ESC` became a space the last letter of a colour code touched the path
//!   and hid it. A CSI that ends in a letter followed by `:` and a separator keeps that letter,
//!   since it could be a drive letter; an unfinished sequence is not removed. Last, every other
//!   control character becomes one space.
//!
//! # The data folder
//!
//! It is decided inside the same scan, never before it: nothing is deleted before the decision, and
//! the path that starts first decides, so a data folder inside another path is never replaced. At
//! the first path start there are two outcomes. If the data folder starts exactly there (any case,
//! either separator), nothing before it can belong to the same path (only the start of the string,
//! white space, a quote, a bracket, `<`, `>`, `=`, `,`, `;` or `|` count as clean), and a separator
//! or the end of the path follows it, then what follows must be a plain relative path up to the end
//! of the path: no separator first, no empty, `.` or `..` component, no colon, no quote and no
//! place where any path starts. Then the path is written in its relative form (`.` when nothing
//! follows). In every other case the whole path is `<path>`, the relative part too, because it is
//! not clear where it ends. A relative path such as `games\X` stays visible; the plan allows that.
//!
//! The data folder is used only when its structure says that it is a normal folder below a root, the
//! same way on every system: the `\\?\`, `\\.\` and `\??\` prefixes are taken off first (the `UNC`
//! form too), and then at least one folder must be below the drive, the `/`, the share of
//! `\\server\share`, the volume or the device name. A `.` or `..` component, an empty component, a
//! relative folder and a form that is not known make it unusable, and then no path is made
//! relative. A prefix on one side only never matches, and the path is hidden.
//!
//! # Names, terminal codes, rule 7 and the caps cannot undo the scan
//!
//! Rule 7 and the terminal codes run before the scan, so the scan sees the text that they leave.
//! The names and the caps run after it, on the text that the scan left visible, and the hidden part
//! is no longer in that text: a name is replaced by a fixed marker, so it cannot show part of a path
//! or build one; a marker is never replaced again; the cap only shortens the text. None of these
//! steps reads the hidden part or writes text that came from it.
//!
//! # Keys
//!
//! Keys are cleaned and hidden like values, so two keys can become the same text (`ti<U+200B>tle`
//! and `title`, or two paths that are both `<path>`). The first one, in the order of the object,
//! keeps the plain text and the later ones get ` (2)`, ` (3)` and so on, so no value is lost. The
//! shape of a result changes only for such keys, which the plan does not cover; the reviewer
//! decides whether this is allowed.
//!
//! # What can still leak
//!
//! - A path that no start rule recognises: a relative path (`games\X`, `a/b/c`), a path after a
//!   letter that is not a drive, UNC or device form (`word~/x/y`), a single segment (`/x`).
//! - A relative path in the data folder, by design, and the end of a last segment `a: denied`.
//! - A name that this code does not know: only the user and the host name that the caller gives.
//! - Text between hidden characters that the sets above do not list.
//! - A path inside a string is safer as a structured field: section 6.5 already removes the path
//!   keys, so a message that carries a path in its text is the weakest place.
//!
//! The user and host names are cleaned like the text (rule 7), folded with a case folding that can
//! change the length (`ss` and `\u{df}`), and looked for together in one pass over the text that
//! the scan left: the longest match wins at a position, a marker is never replaced again, and a
//! name is a whole word when no letter or digit touches it on a side where the name itself ends in
//! one.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::limits::{MAX_ENGINE_TEXT_CHARS, MAX_STRING_CHARS};

/// A value nested deeper than this is replaced by `null`.
pub const MAX_DEPTH: usize = 64;

const PATH_MARK: &str = "<path>";
const USER_MARK: &str = "<user>";
const HOST_MARK: &str = "<host>";
const CUT_MARK: &str = "...";

// Counts the steps of the scanners in the tests, so that a test can show that the work grows
// with the text and not faster, without measuring time.
#[cfg(test)]
thread_local! {
	static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn step() {
	STEPS.with(|s| s.set(s.get() + 1));
}

#[cfg(not(test))]
#[inline(always)]
fn step() {}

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
	/// The user name first, then the host name: at an equal length the user wins.
	names: Vec<Name>,
}

/// A name to hide, case-folded, and the marker that replaces it.
struct Name {
	folded: Vec<char>,
	marker: &'static str,
}

impl Prepared {
	fn new(ctx: &RedactContext) -> Self {
		Self {
			data_dir: usable_data_dir(&ctx.data_dir.to_string_lossy()),
			names: [(&ctx.user, USER_MARK), (&ctx.host, HOST_MARK)]
				.into_iter()
				.filter_map(|(name, marker)| name_of(name.as_deref(), marker))
				.collect(),
		}
	}
}

/// The name cleaned like the text (rule 7), trimmed and case-folded; none when nothing is left.
fn name_of(name: Option<&str>, marker: &'static str) -> Option<Name> {
	let cleaned = clean_chars(name?).text;
	let chars: Vec<char> = cleaned.trim().chars().collect();
	let (folded, _) = fold_with_origin(&chars);
	(!folded.is_empty()).then_some(Name { folded, marker })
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
			let mut repeats: HashMap<String, usize> = HashMap::new();
			for (key, v) in map {
				let key = clean_chars(&key);
				if DENIED_KEYS.iter().any(|d| key.text.eq_ignore_ascii_case(d)) {
					continue;
				}
				let engine_text = ENGINE_TEXT_KEYS
					.iter()
					.any(|d| key.text.eq_ignore_ascii_case(d));
				let value = match v {
					Value::String(s) if engine_text => {
						Value::String(filter_text(&s, MAX_ENGINE_TEXT_CHARS, prepared))
					}
					other => walk(other, depth + 1, prepared),
				};
				let key = filter_cleaned(&key, MAX_STRING_CHARS, prepared);
				out.insert(unique_key(&out, &mut repeats, key), value);
			}
			Value::Object(out)
		}
		other => other,
	}
}

/// A key that is not in `out` yet. Two keys that become the same text after the filter (a hidden
/// character removed, two paths that are both `<path>`) must not lose a value, so the later one gets
/// ` (2)`, ` (3)` and so on, still within the length cap. A key that was not changed is never
/// renamed unless an earlier key already took its name. The first key keeps the plain text, in the
/// order of the input object.
fn unique_key(
	out: &Map<String, Value>,
	repeats: &mut HashMap<String, usize>,
	key: String,
) -> String {
	if !out.contains_key(&key) {
		return key;
	}
	let count = repeats.entry(key.clone()).or_insert(1);
	loop {
		*count += 1;
		let suffix = format!(" ({count})");
		let room = MAX_STRING_CHARS.saturating_sub(suffix.chars().count());
		let candidate: String = key.chars().take(room).chain(suffix.chars()).collect();
		if !out.contains_key(&candidate) {
			return candidate;
		}
	}
}

/// Rules 7, 3, 4 and 5 for one string.
fn filter_text(text: &str, cap: usize, prepared: &Prepared) -> String {
	filter_cleaned(&clean_chars(text), cap, prepared)
}

/// Rules 3, 4 and 5 for a string that rule 7 has already cleaned.
fn filter_cleaned(cleaned: &Cleaned, cap: usize, prepared: &Prepared) -> String {
	let no_paths = scan_paths(cleaned, &prepared.data_dir);
	let no_names = replace_names(&no_paths, &prepared.names);
	cut(&no_names, cap)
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

/// Rule 7, in three steps so that no step can split what the next one looks for: hidden
/// characters are removed; complete terminal sequences are replaced by one space (see
/// [`strip_terminal_sequences`]); every control character that is left (category `Cc`) becomes one
/// space.
fn clean_chars(text: &str) -> Cleaned {
	let visible: Vec<char> = text.chars().filter(|c| !is_hidden(*c)).collect();
	let terminal = visible
		.iter()
		.any(|c| *c == ESC || ('\u{80}'..='\u{9f}').contains(c));
	let text = strip_terminal_sequences(&visible)
		.into_iter()
		.map(|c| if c.is_control() { ' ' } else { c })
		.collect();
	Cleaned { text, terminal }
}

/// A text after rule 7.
struct Cleaned {
	text: String,
	/// The text had ESC or a C1 control. A part of a sequence that was not removed (the `B` of
	/// `ESC ( B`) can touch a path, so any character may stand before a path in this text.
	terminal: bool,
}

const ESC: char = '\u{1b}';
const BEL: char = '\u{7}';
const C1_CSI: char = '\u{9b}';
const C1_OSC: char = '\u{9d}';
const C1_ST: char = '\u{9c}';

/// Replaces every complete ANSI CSI sequence and every complete OSC sequence by one space, in the
/// two-character form (`ESC [`, `ESC ]`) and in the one-character C1 form (U+009B, U+009D). An OSC
/// sequence ends at BEL, at `ESC \` or at U+009C. This removes visible letters (`[31m`) and goes
/// beyond rule 7 as the plan writes it: after `ESC` became a space the last letter of a colour code
/// could touch the path that follows and hide it.
///
/// An unfinished sequence is not removed: only its introducer is a control character that becomes a
/// space later, and the text after it is scanned like any other. When the final byte of a CSI is a
/// letter that is followed by `:` and a separator, it could as well be a drive letter, so it is kept.
///
/// The work is linear: the parameter bytes of one CSI cannot hold another introducer, and once no
/// OSC terminator was found after one position there is none after a later one.
fn strip_terminal_sequences(chars: &[char]) -> Vec<char> {
	let mut out = Vec::with_capacity(chars.len());
	let mut no_osc_end = false;
	let mut i = 0;
	while i < chars.len() {
		step();
		let at = |k: usize| chars.get(i + k).copied();
		let (csi_body, osc_body) = match chars[i] {
			ESC if at(1) == Some('[') => (Some(i + 2), None),
			ESC if at(1) == Some(']') => (None, Some(i + 2)),
			C1_CSI => (Some(i + 1), None),
			C1_OSC => (None, Some(i + 1)),
			_ => (None, None),
		};
		if let Some(body) = csi_body {
			if let Some(end) = csi_end(chars, body) {
				out.push(' ');
				i = csi_resume(chars, body, end);
				continue;
			}
		} else if let Some(body) = osc_body
			&& !no_osc_end
		{
			if let Some(end) = osc_end(chars, body) {
				out.push(' ');
				i = end + 1;
				continue;
			}
			no_osc_end = true;
		}
		out.push(chars[i]);
		i += 1;
	}
	out
}

/// The index of the final byte of the CSI whose body starts at `body`: parameter bytes
/// (0x30 to 0x3F), intermediate bytes (0x20 to 0x2F), then a final byte (0x40 to 0x7E).
fn csi_end(chars: &[char], body: usize) -> Option<usize> {
	let mut j = body;
	while chars
		.get(j)
		.is_some_and(|c| ('\u{30}'..='\u{3f}').contains(c))
	{
		step();
		j += 1;
	}
	while chars
		.get(j)
		.is_some_and(|c| ('\u{20}'..='\u{2f}').contains(c))
	{
		step();
		j += 1;
	}
	chars
		.get(j)
		.is_some_and(|c| ('\u{40}'..='\u{7e}').contains(c))
		.then_some(j)
}

/// Where the text goes on after the complete CSI that ends at `end`: after it, or at its first
/// character that can start a path. `/` and `.` are intermediate bytes; a separator, `~` and a
/// drive letter are final bytes. They stay in the text, so that the path scan sees them.
fn csi_resume(chars: &[char], body: usize, end: usize) -> usize {
	let separator = |k: usize| chars.get(k).copied().is_some_and(is_separator);
	let starts = match chars[end] {
		'~' => separator(end + 1),
		c if c.is_ascii_alphabetic() => chars.get(end + 1) == Some(&':') && separator(end + 2),
		c => is_separator(c),
	};
	(body..end)
		.find(|k| matches!(chars[*k], '/' | '.'))
		.unwrap_or(if starts { end } else { end + 1 })
}

/// The index of the last character of the terminator of the OSC whose body starts at `body`.
fn osc_end(chars: &[char], body: usize) -> Option<usize> {
	(body..chars.len()).find_map(|j| {
		step();
		match chars[j] {
			BEL | C1_ST => Some(j),
			ESC if chars.get(j + 1) == Some(&'\\') => Some(j + 1),
			_ => None,
		}
	})
}

// ---- rule 3 ----

fn is_separator(c: char) -> bool {
	c == '/' || c == '\\'
}

fn same_char(a: char, b: char) -> bool {
	(is_separator(a) && is_separator(b)) || a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// The data folder as the characters that the scan compares, or nothing. It is used only when it is a
/// normal folder below a root, decided by the structure of the text and the same way on every
/// system: either separator, any letter case, and the `\\?\`, `\\.\` and `\??\` prefixes taken off
/// first (the `UNC` form too). Below the root there must be at least one folder: below the drive,
/// the `/`, the share of `\\server\share`, the volume or any other device name. A `.` or `..`
/// component, an empty component, a relative folder and any form that is not known make it
/// unusable, and then no path is ever made relative, so all of them are hidden.
fn usable_data_dir(dir: &str) -> Vec<char> {
	let cleaned = clean_chars(dir).text;
	let chars: Vec<char> = cleaned.trim_end_matches(['/', '\\']).chars().collect();
	if is_normal_folder_below_a_root(&chars) {
		chars
	} else {
		Vec::new()
	}
}

/// The text after a `\\?\`, `\\.\` or `\??\` prefix, when there is one.
fn strip_device_prefix(chars: &[char]) -> Option<&[char]> {
	let [a, b, c, d, rest @ ..] = chars else {
		return None;
	};
	let verbatim = is_separator(*a) && is_separator(*b) && matches!(*c, '?' | '.');
	let nt = is_separator(*a) && *b == '?' && *c == '?';
	((verbatim || nt) && is_separator(*d)).then_some(rest)
}

fn is_normal_folder_below_a_root(chars: &[char]) -> bool {
	let normal = |c: &&[char]| !c.is_empty() && *c != ['.'] && *c != ['.', '.'];
	let prefixed = strip_device_prefix(chars);
	let body = prefixed.unwrap_or(chars);
	let parts: Vec<&[char]> = body.split(|c| is_separator(*c)).collect();
	if prefixed.is_some() {
		let unc = parts[0].len() == 3
			&& parts[0]
				.iter()
				.collect::<String>()
				.eq_ignore_ascii_case("unc");
		// `UNC`, the server, the share and a folder; or a drive, a volume or a device and a folder.
		let needed = if unc { 4 } else { 2 };
		return parts.len() >= needed && parts.iter().all(normal);
	}
	match body {
		[a, b, ..] if is_separator(*a) && is_separator(*b) => {
			// \\server\share\folder
			parts.len() >= 5
				&& parts[..2].iter().all(|p| p.is_empty())
				&& parts[2..].iter().all(normal)
		}
		[a, ..] if is_separator(*a) => {
			parts.len() >= 2 && parts[0].is_empty() && parts[1..].iter().all(normal)
		}
		[d, ':', s, ..] if d.is_ascii_alphabetic() && is_separator(*s) => {
			parts.len() >= 2 && parts.iter().all(normal)
		}
		_ => false,
	}
}

/// A character that may stand right before a data folder that is to become relative. Anything else
/// (a separator, `.`, `~`, `:`, a letter, a flag) means that the text before it can belong to the
/// same path, and then the path is hidden.
fn is_clean_before(c: char) -> bool {
	c.is_whitespace()
		|| matches!(
			c,
			'"' | '\'' | '`' | '(' | '[' | '{' | '<' | '>' | '=' | ',' | ';' | '|'
		)
}

/// The end of the data folder text when it stands at `start` exactly as a whole folder: nothing
/// before it can belong to the same path, and a separator or the end of the path follows it.
fn data_dir_at(chars: &[char], start: usize, dir: &[char], path_end: usize) -> Option<usize> {
	if dir.is_empty() || start.checked_add(dir.len())? > chars.len() {
		return None;
	}
	if start > 0 && !is_clean_before(chars[start - 1]) {
		return None;
	}
	let end = start + dir.len();
	let same = chars[start..end]
		.iter()
		.zip(dir)
		.inspect(|_| step())
		.all(|(a, b)| same_char(*a, *b));
	let closed = chars.get(end).is_none_or(|c| is_separator(*c)) || end == path_end;
	(same && closed && end <= path_end).then_some(end)
}

/// The relative form of the path `chars[start..end]`, when the data folder starts exactly where the
/// path starts and what follows it is a plain relative path up to the end of the path.
fn relative_form(
	chars: &[char],
	start: usize,
	end: usize,
	dir: &[char],
	terminal: bool,
) -> Option<String> {
	let matched = data_dir_at(chars, start, dir, end)?;
	let rest_start = if matched < end { matched + 1 } else { matched };
	if rest_start >= end {
		return Some(".".to_owned());
	}
	plain_relative(chars, rest_start, end, terminal)
		.then(|| chars[rest_start..end].iter().collect())
}

/// Whether `chars[start..end]` is a plain relative path: no separator first, no empty, `.` or `..`
/// component, no colon or quote, and no place where any path form starts. When it is not plain, it
/// is not clear where the path ends, and all of it is hidden.
fn plain_relative(chars: &[char], start: usize, end: usize, terminal: bool) -> bool {
	let rest = &chars[start..end];
	if rest.first().is_none_or(|c| is_separator(*c)) {
		return false;
	}
	for c in rest {
		step();
		if *c == ':' || is_quote(*c) {
			return false;
		}
	}
	if rest
		.split(|c| is_separator(*c))
		.any(|part| part.is_empty() || part == ['.'] || part == ['.', '.'])
	{
		return false;
	}
	(start..end).all(|k| !starts_path(chars, k, terminal))
}

fn is_quote(c: char) -> bool {
	matches!(c, '"' | '\'' | '`')
}

/// Whether a path token may start after `previous`. Only ASCII letters and digits block it: many
/// scripts have no spaces, so a word of such a script can touch a path.
fn is_boundary(previous: Option<char>) -> bool {
	previous.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'))
}

/// Whether a rooted path starts at `i`, where `chars[i]` is a separator: one character or more
/// (not a separator) and then a second separator anywhere after them. There is no rule about
/// spaces, quotes, delimiters or what follows the second separator, because none of them is
/// reliable. The search stops at the first separator, so the scans of all the starts of a string
/// add up to one pass over it.
fn rooted_path_starts(chars: &[char], i: usize) -> bool {
	if chars.get(i + 1).is_none_or(|c| is_separator(*c)) {
		return false;
	}
	let mut j = i + 2;
	while let Some(c) = chars.get(j) {
		step();
		if is_separator(*c) {
			return true;
		}
		j += 1;
	}
	false
}

/// Whether the word right before `i` is a compiler or command flag (`-L`, `-isystem`): a hyphen,
/// then letters, digits, `-` or `_`, and the hyphen is itself at the start of a word.
fn follows_flag(chars: &[char], i: usize) -> bool {
	let mut k = i;
	while k > 0 && (chars[k - 1].is_ascii_alphanumeric() || matches!(chars[k - 1], '-' | '_')) {
		step();
		k -= 1;
	}
	k + 1 < i && chars[k] == '-' && is_boundary(k.checked_sub(1).map(|p| chars[p]))
}

/// Whether an encoded separator starts at the `%` at `i`: `%2F` or `%5C`, or `%3A` before a plain
/// separator. The `%` itself may be encoded any number of times (`%252F`).
fn encoded_start(chars: &[char], i: usize) -> bool {
	let mut k = i + 1;
	while chars.get(k) == Some(&'2') && chars.get(k + 1) == Some(&'5') {
		step();
		k += 2;
	}
	match (chars.get(k), chars.get(k + 1)) {
		(Some('2'), Some('f' | 'F')) | (Some('5'), Some('c' | 'C')) => true,
		(Some('3'), Some('a' | 'A')) => chars.get(k + 2).copied().is_some_and(is_separator),
		_ => false,
	}
}

/// Whether a path-like token starts at `i`.
///
/// A drive form (`C:\`), a UNC or device form (`\\`, `//`, `\??\`) is recognised after any
/// character, a letter included: `-IC:\x` is a path. A home form (`~/`) and a rooted form
/// (`/seg/seg`) need a boundary before them (anything but a letter, a digit or `_`) or a flag
/// before them (`-L/home/x/y`), so that `and/or/maybe` is kept. In a text that had a terminal
/// control, any character may stand before them (see [`Cleaned`]).
fn starts_path(chars: &[char], i: usize, terminal: bool) -> bool {
	let at = |k: usize| chars.get(i + k).copied();
	let first = chars[i];
	if first.is_ascii_alphabetic() {
		return at(1) == Some(':') && at(2).is_some_and(is_separator);
	}
	if first == '%' {
		return encoded_start(chars, i);
	}
	let second = at(1);
	if is_separator(first) && second.is_some_and(is_separator) {
		return true;
	}
	if first == '\\' && second == Some('?') && at(2) == Some('?') && at(3) == Some('\\') {
		return true;
	}
	// The cheap shape test first: the boundary and flag tests look backwards, and they run only
	// for a character that can start a home, `..` or rooted form.
	let shape = match first {
		'~' => second.is_some_and(is_separator),
		'.' => second == Some('.') && at(2).is_some_and(is_separator),
		c => is_separator(c),
	};
	let previous = i.checked_sub(1).map(|p| chars[p]);
	if !shape || !(terminal || is_boundary(previous) || follows_flag(chars, i)) {
		return false;
	}
	// A home form and `..` are complete; a rooted form needs its second separator.
	!is_separator(first) || rooted_path_starts(chars, i)
}

/// The one suffix that is kept after a path (`failed to open C:\x\y: denied`).
const KNOWN_SUFFIX: [char; 8] = [':', ' ', 'd', 'e', 'n', 'i', 'e', 'd'];

/// The end of the token that starts at `start`: the end of the string, with two exceptions.
///
/// - (a) The path starts right after a quote, the last character of the string is that same
///   quote, and the quote is nowhere else after the start: the token ends before that last quote.
/// - (b) The path does not start after a quote and the whole string ends with [`KNOWN_SUFFIX`]:
///   the token ends before it.
///
/// A path that starts after a quote and ends in neither way is hidden to the end, even when the
/// string ends with the suffix: if it is not clear, hide more.
fn token_end(chars: &[char], start: usize) -> usize {
	let n = chars.len();
	let opener = start
		.checked_sub(1)
		.and_then(|p| chars.get(p))
		.copied()
		.filter(|c| is_quote(*c));
	if let Some(quote) = opener {
		let closes = n > start + 1
			&& chars[n - 1] == quote
			&& !chars[start..n - 1]
				.iter()
				.inspect(|_| step())
				.any(|c| *c == quote);
		return if closes { n - 1 } else { n };
	}
	if n >= start + 1 + KNOWN_SUFFIX.len() && chars.ends_with(&KNOWN_SUFFIX) {
		return n - KNOWN_SUFFIX.len();
	}
	n
}

/// Rule 3 in one scan of the cleaned text, from left to right, deleting nothing before the
/// decision. At the first place where a path starts there are two outcomes only. If the data folder
/// starts exactly there, with nothing before it that can belong to the same path, and what follows
/// it is a plain relative path up to the end of the path, the path is written in its relative form.
/// In every other case the path is replaced by `<path>` up to its end (see [`token_end`]). The path
/// that starts first decides, so a data folder inside another path is never replaced.
fn scan_paths(cleaned: &Cleaned, dir: &[char]) -> String {
	let Cleaned { text, terminal } = cleaned;
	let chars: Vec<char> = text.chars().collect();
	let mut out = String::with_capacity(text.len());
	let mut i = 0;
	while i < chars.len() {
		step();
		if starts_path(&chars, i, *terminal) {
			let end = token_end(&chars, i).max(i + 1);
			match relative_form(&chars, i, end, dir, *terminal) {
				Some(relative) => out.push_str(&relative),
				None => out.push_str(PATH_MARK),
			}
			i = end;
		} else {
			out.push(chars[i]);
			i += 1;
		}
	}
	out
}

// ---- rule 4 ----

/// Case folding that can change the length: every character goes to upper case and then to lower
/// case (`\u{df}` becomes `ss`, `\u{130}` becomes `i` and a combining dot). The second vector says
/// which character of the input each folded character came from.
fn fold_with_origin(chars: &[char]) -> (Vec<char>, Vec<usize>) {
	let mut folded = Vec::with_capacity(chars.len());
	let mut origin = Vec::with_capacity(chars.len());
	for (index, &c) in chars.iter().enumerate() {
		step();
		for upper in c.to_uppercase() {
			for lower in upper.to_lowercase() {
				folded.push(lower);
				origin.push(index);
			}
		}
	}
	(folded, origin)
}

/// Every start of `needle` in `haystack`, overlapping ones too, in linear time.
fn find_all(haystack: &[char], needle: &[char]) -> Vec<usize> {
	let m = needle.len();
	let mut found = Vec::new();
	if m == 0 || haystack.len() < m {
		return found;
	}
	let mut fail = vec![0usize; m];
	let mut k = 0;
	for i in 1..m {
		step();
		while k > 0 && needle[i] != needle[k] {
			k = fail[k - 1];
		}
		if needle[i] == needle[k] {
			k += 1;
		}
		fail[i] = k;
	}
	k = 0;
	for (i, &c) in haystack.iter().enumerate() {
		step();
		while k > 0 && c != needle[k] {
			k = fail[k - 1];
		}
		if c == needle[k] {
			k += 1;
		}
		if k == m {
			found.push(i + 1 - m);
			k = fail[m - 1];
		}
	}
	found
}

/// The end of a marker (`<path>`, `<user>`, `<host>`) that starts at `start`, the filter's own or a
/// text that looks like one: names are never looked for inside it.
fn is_marker(chars: &[char], start: usize) -> Option<usize> {
	[PATH_MARK, USER_MARK, HOST_MARK].iter().find_map(|mark| {
		let length = mark.chars().count();
		chars
			.get(start..start + length)
			.filter(|window| window.iter().copied().eq(mark.chars()))
			.map(|_| start + length)
	})
}

/// Rule 4: replaces the user and the host name, wherever they stand as whole words, in one pass over
/// the text. At a position where both match, the longer one wins (and the user, at an equal
/// length), so `alice` and `alice-ThinkPad` cannot leave `<user>-ThinkPad`. The replacements are
/// not looked at again: a marker is never replaced, whatever the names are. A name is a whole word
/// when no letter or digit touches it on a side where the name itself ends in a letter or a digit.
fn replace_names(text: &str, names: &[Name]) -> String {
	if names.is_empty() {
		return text.to_owned();
	}
	let chars: Vec<char> = text.chars().collect();
	let (folded, origin) = fold_with_origin(&chars);
	let mut protected = vec![false; chars.len()];
	for i in 0..chars.len() {
		step();
		if let Some(end) = is_marker(&chars, i) {
			protected[i..end].fill(true);
		}
	}
	// (start, end) in `chars`, and the index of the name.
	let mut matches: Vec<(usize, usize, usize)> = Vec::new();
	for (index, name) in names.iter().enumerate() {
		for first in find_all(&folded, &name.folded) {
			let start = origin[first];
			let end = origin[first + name.folded.len() - 1] + 1;
			let left_ok = !chars[start].is_alphanumeric()
				|| start
					.checked_sub(1)
					.is_none_or(|p| !chars[p].is_alphanumeric());
			let right_ok = !chars[end - 1].is_alphanumeric()
				|| chars.get(end).is_none_or(|c| !c.is_alphanumeric());
			if left_ok && right_ok && !protected[start..end].contains(&true) {
				matches.push((start, end, index));
			}
		}
	}
	matches.sort_by_key(|&(start, end, index)| (start, std::cmp::Reverse(end - start), index));
	let mut out = String::with_capacity(text.len());
	let mut cursor = 0;
	for (start, end, index) in matches {
		if start >= cursor {
			out.extend(&chars[cursor..start]);
			out.push_str(names[index].marker);
			cursor = end;
		}
	}
	out.extend(&chars[cursor..]);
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

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	fn context() -> RedactContext {
		RedactContext {
			data_dir: r"C:\Data\RF".into(),
			user: Some("alice".into()),
			host: Some("alice-ThinkPad".into()),
		}
	}

	/// The steps that the scanners take for one string.
	fn steps(text: &str) -> u64 {
		STEPS.with(|s| s.set(0));
		let _ = redact_value(json!(text), &context());
		STEPS.with(std::cell::Cell::get)
	}

	/// The work for four times the text is at most five times the work for the text (linear work
	/// gives about four times; quadratic work gives about sixteen).
	fn assert_linear(unit: &str) {
		let small = steps(&unit.repeat(5_000));
		let large = steps(&unit.repeat(20_000));
		assert!(
			large <= small * 5 + 1_000,
			"{unit:?}: {small} steps for the text, {large} for four times the text"
		);
	}

	#[test]
	fn the_work_grows_with_the_text_and_not_faster() {
		for unit in [
			"/ ",
			" /a",
			"a/",
			"1",
			"a-",
			"-a/",
			"\u{1b}]",
			"\u{1b}[1;",
			"\u{9d}x",
			"\u{9b}1",
			r"C:\Data\RF\x ",
			r"C:\Data\RF",
			"..",
			". .\\",
			"~",
			"/",
			"\\\\",
			": denied ",
			"x\"y'z`",
			"alice ",
			"alice-ThinkPad_",
			// Many path starts, partial matches of the data folder and many separators.
			r"C:\Data\R",
			r"C:\Data\RF\a ",
			r"C:\Data\RF",
			r"\\?\C:\Data\RF ",
			"x /a/b/c ",
			"/a",
			"\\a\\",
			"//",
			"a/./",
			"~/ ",
			"-I/ ",
			"'C:\\a' ",
			"\"/a/b\" ",
		] {
			assert_linear(unit);
		}
	}
}
