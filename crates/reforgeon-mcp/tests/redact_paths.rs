//! Findings 1 to 4 of the two security reviews of the output filter. Free text does not show where
//! a path ends, so after a path starts everything to the end of the string is hidden. The only
//! exceptions: a closing quote that ends the string, and the known suffix `: denied`.
//! Every name and path is made up.
#![expect(clippy::panic, reason = "test helpers outside #[test] functions")]

use reforgeon_mcp::{RedactContext, redact_value};
use serde_json::{Value, json};

fn context(data_dir: &str) -> RedactContext {
	RedactContext {
		data_dir: data_dir.into(),
		user: Some("Name".into()),
		host: Some("hostbox".into()),
	}
}

fn text_in(input: &str, ctx: &RedactContext) -> String {
	match redact_value(json!(input), ctx) {
		Value::String(s) => s,
		other => panic!("not a string: {other}"),
	}
}

fn text(input: &str) -> String {
	text_in(input, &context(r"C:\Data\RF"))
}

fn unix(input: &str) -> String {
	text_in(input, &context("/srv/RF"))
}

// ---- where a path ends: the quote ----

#[test]
fn a_quote_inside_a_quoted_path_never_ends_it() {
	for input in [
		r"see 'C:\Games\Players' Choice\private\x.iso' now",
		r"see 'C:\a\O', x\y' z",
		r"see 'C:\a') b\c' z",
		r#"see "/Games/Players" Choice/private" now"#,
		r#"say "C:\a"b\c" end"#,
		r#"say "C:\a"x"#,
		r#"open "C:\a\b and more text"#,
		r#"say "C:\x"Name rest"#,
	] {
		let out = text(input);
		assert!(out.ends_with("<path>"), "{input} -> {out}");
		for secret in [
			"Choice", "private", "x\\y", "b\\c", "more", "Name", " rest", " end", " z",
		] {
			assert!(!out.contains(secret), "{input} -> {out} has {secret}");
		}
	}
}

#[test]
fn only_a_closing_quote_that_ends_the_string_is_kept() {
	for (input, expected) in [
		(r#"at "/home/someone/g.iso""#, r#"at "<path>""#),
		(r"open 'C:\a\b'", "open '<path>'"),
		("see `~/x/y`", "see `<path>`"),
		(r#"open "C:\a\b" now"#, r#"open "<path>"#),
		(r#"open "C:\a"b\c""#, r#"open "<path>"#),
		(r#"open "C:\a\b"""#, r#"open "<path>"#),
		(r#"open 'C:\a\b""#, "open '<path>"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn a_quote_does_not_end_an_unquoted_path() {
	for input in [
		r"C:\Users\O'Name\x",
		r#"C:\Users\O"Name\x"#,
		r"C:\Users\O`Name\x",
		r"see C:\Users\O'Name\x",
		r"/home/o'Name/x/y",
	] {
		let out = text(input);
		assert!(!out.contains("Name"), "{input} -> {out}");
		assert!(
			!out.contains('\\') && !out.contains('/'),
			"{input} -> {out}"
		);
		assert!(out.ends_with("<path>"), "{input} -> {out}");
	}
}

// ---- where a path ends: delimiters, colons and the one known suffix ----

#[test]
fn a_path_hides_everything_after_it_including_delimiters() {
	for input in [
		r"C:\a\b and D:\c\d",
		r"x C:\a y /home/b/c",
		r"C:\a<b",
		r"C:\a>secret",
		r"C:\a\b|secret",
		r"/home/a|b/c",
		r"/home/a>b/c: x",
		r"C:\a<b: secret",
		"C:\\a\\b\nsecret",
		r"C:\x: busy",
		r"C:\x: file not found.",
		r"C:\x: see a/b",
		r"C:\x: it's gone",
		r"C:\x:",
		r"C:\x:no",
		r"C:\x: ",
		r"C:\Games\a: b\c.iso",
		r"C:\x: a: b",
		r"note: \\h\s\f: busy",
	] {
		let out = text(input);
		assert!(out.ends_with("<path>"), "{input} -> {out}");
		assert!(
			!out.contains("secret") && !out.contains("busy"),
			"{input} -> {out}"
		);
	}
	assert_eq!(text(r"x C:\a y /home/b/c"), "x <path>");
}

#[test]
fn the_text_before_a_path_stays() {
	assert_eq!(text(r"cannot read C:\a\b now"), "cannot read <path>");
	assert_eq!(text(r"first: second C:\a"), "first: second <path>");
	assert_eq!(text("a (b) c=/x/y"), "a (b) c=<path>");
}

#[test]
fn only_the_whole_known_suffix_is_kept() {
	for (input, expected) in [
		(
			r"failed to open C:\Users\someone\g.iso: denied",
			"failed to open <path>: denied",
		),
		(r"C:\a\x: denied", "<path>: denied"),
		(r"C:\x: denied: denied", "<path>: denied"),
		(r"C:\x: busy: denied", "<path>: denied"),
		(r"C:\x: denied.", "<path>"),
		(r"C:\x: denied ", "<path>"),
		(r"C:\x: DENIED", "<path>"),
		(r"C:\x: denied | next", "<path>"),
		(r"C:\x:denied", "<path>"),
		(r"C:\x; denied", "<path>"),
		(r"C:\x : denied", "<path>: denied"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

// ---- the data folder ----

#[test]
fn the_data_folder_becomes_relative_only_before_a_separator_or_the_end() {
	for (input, expected) in [
		(r"C:\Data\RF\games\X", r"games\X"),
		(r"C:\Data\RF", "."),
		(r"C:\Data\RF\", "."),
		("C:/Data/RF/games/X", "games/X"),
		// Changed by the single scan: what follows the data folder must be a plain relative path to
		// the end of the string, and a colon makes it unclear where that path ends.
		(r"error in C:\Data\RF\cache: busy", "error in <path>"),
		(r#"open "C:\Data\RF\a\b""#, r#"open "a\b""#),
		(r"x = C:\Data\RF", "x = ."),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn a_neighbour_of_the_data_folder_is_a_path_and_nothing_of_it_stays() {
	for (input, secret) in [
		(r"C:\Data\RF backup\x", "backup"),
		(r"C:\Data\RF (old)\x", "old"),
		(r"C:\Data\RF+1\x", "+1"),
		(r"C:\Data\RF.bak\x", "bak"),
		(r"C:\Data\RF 2\x", " 2"),
		(r"C:\Data\RF'x\y", "'x"),
		(r"C:\Data\RF,x\y", ",x"),
		(r"C:\Data\RF;x\y", ";x"),
		(r"C:\Data\RF&x\y", "&x"),
		(r"C:\Data\RF-x\y", "-x"),
		(r"C:\Data\RF_x\y", "_x"),
		(r#"C:\Data\RF"old\x"#, "old"),
		(r"C:\Data\RF: backup\x", "backup"),
		("C:/Data/RF backup/x", "backup"),
	] {
		let out = text(input);
		assert_eq!(out, "<path>", "{input}");
		assert!(!out.contains(secret), "{input}");
	}
	for (input, secret) in [
		("/srv/RF: backup/x", "backup"),
		(r#"/srv/RF"old/x"#, "old"),
		("/srv/RF?old/x", "old"),
		("/srv/RF|old/x", "old"),
		("/srv/RF<old/x", "old"),
		("/srv/RF>old/x", "old"),
		("/srv/RF*old/x", "old"),
		("/srv/RF old/x", "old"),
		("/srv/RF'old/x", "old"),
	] {
		let out = unix(input);
		assert_eq!(out, "<path>", "{input}");
		assert!(!out.contains(secret), "{input}");
	}
	assert_eq!(text(r"in C:\Data\RF: busy"), "in <path>");
	assert_eq!(text(r#"open "C:\Data\RF" now"#), r#"open "<path>"#);
	assert_eq!(text(r"in <C:\Data\RF> now"), "in <<path>");
	assert_eq!(unix("/srv/RF/games/a"), "games/a");
	assert_eq!(unix("/srv/RF"), ".");
}

#[test]
fn what_stays_after_the_data_folder_cannot_hold_another_path() {
	for (input, expected) in [
		(r"C:\Data\RF\..\secret\x", "<path>"),
		// Changed by the single scan: a relative part that is not plain (a `..`, a colon, a second
		// path) hides the whole path, the relative part too.
		(r"C:\Data\RF\sub\..\..\secret", "<path>"),
		("/srv/RF/../other/x", "<path>"),
		(r"C:\Data\RF\a and C:\Other\b", "<path>"),
		(r"C:\Data\RF\a and /home/b/c", "<path>"),
		(r"C:\Data\RF\a ~/b", "<path>"),
		(r"C:\Data\RF\\server\share\x", "<path>"),
		(r"C:\Data\RF\x\C:\Data\RF\y", "<path>"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn a_root_or_empty_data_folder_never_turns_every_path_relative() {
	for dir in ["", "/", r"\", "C:", r"C:\", "C:/", "RF", ".", "//"] {
		let ctx = context(dir);
		for input in [r"C:\x\y", "/home/x/y", r"\Users\x", r"D:\q"] {
			assert_eq!(
				text_in(input, &ctx),
				"<path>",
				"data folder {dir:?}: {input}"
			);
		}
	}
}

#[test]
fn text_cut_from_the_data_folder_cannot_join_the_text_before_it_into_a_missed_path() {
	for (input, expected) in [
		(r"a=C:\Data\RF\/b/c", "a=<path>"),
		(r"-IC:\Data\RF\a\b", "-I<path>"),
		(r"~C:\Data\RF\/x/y", "~<path>"),
		(r"/C:\Data\RF\x/y", "<path>"),
		(r"\\C:\Data\RF\x", "<path>"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

// ---- rooted paths ----

#[test]
fn a_rooted_path_is_two_separators_with_something_between() {
	for input in [
		"/My Games/x/y",
		r"\Program Files\x",
		"/My Games/x",
		r#"/My "Games"/x"#,
		r"\My 'G'\x",
		"/a b c/d e f",
		"/Games/ private/x.iso",
		r"\Games\ private\x.iso",
		"/ x/y",
		"/a//b",
		"/a/",
		"/a\\b",
		"/a b/\u{e9}",
	] {
		assert_eq!(text(input), "<path>", "{input}");
	}
}

#[test]
fn a_rooted_path_inside_a_message_hides_the_rest() {
	for (input, expected) in [
		("cannot read /My Games/x/y now", "cannot read <path>"),
		(r"open \Program Files\x", "open <path>"),
		("at (/My Games/x)", "at (<path>"),
		(r#"at "/My Games/x" now"#, r#"at "<path>"#),
		("see /etc/ for details", "see <path>"),
		("a /b/ c", "a <path>"),
		("and /usr and /etc", "and <path>"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn text_with_one_separator_or_after_a_word_is_kept() {
	for kept in [
		"/x",
		"/ x",
		"in /",
		"half/half and/or",
		"a/b/c",
		"\\",
		"3/4",
		"a ./b",
	] {
		assert_eq!(text(kept), kept, "{kept}");
	}
}

#[test]
fn a_parent_directory_is_a_path() {
	for (input, expected) in [
		(r"..\secret\x", "<path>"),
		("../secret", "<path>"),
		(r"see ..\a", "see <path>"),
		(r"x\..\y", r"x\<path>"),
		("a/../b", "a/<path>"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
	for kept in ["..", "a..b", "x.. y", "...", "a ..b"] {
		assert_eq!(text(kept), kept, "{kept}");
	}
}
