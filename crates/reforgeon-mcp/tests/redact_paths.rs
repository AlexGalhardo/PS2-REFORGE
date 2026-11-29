//! Findings 1 to 4 of the security review of the output filter: neighbouring data folders, quotes,
//! the colon rule and rooted paths with spaces. When the text is ambiguous the filter hides more.
//! Every name and path is made up.
#![expect(clippy::panic, reason = "test helpers outside #[test] functions")]

use reforgeon_mcp::{RedactContext, redact_value};
use serde_json::{Value, json};

fn ctx() -> RedactContext {
	RedactContext {
		data_dir: r"C:\Data\RF".into(),
		user: Some("Name".into()),
		host: Some("hostbox".into()),
	}
}

fn text(input: &str) -> String {
	match redact_value(json!(input), &ctx()) {
		Value::String(s) => s,
		other => panic!("not a string: {other}"),
	}
}

// ---- finding 1: the data folder ----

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
		("C:/Data/RF backup/x", "backup"),
	] {
		let out = text(input);
		assert_eq!(out, "<path>", "{input}");
		assert!(!out.contains(secret), "{input}");
	}
	assert_eq!(
		text(r"cannot open C:\Data\RF backup\x\y now"),
		"cannot open <path>"
	);
}

#[test]
fn the_data_folder_itself_still_becomes_relative_before_a_clear_delimiter() {
	for (input, expected) in [
		(r"C:\Data\RF\games\X", r"games\X"),
		(r"C:\Data\RF", "."),
		(r#"open "C:\Data\RF" now"#, r#"open "." now"#),
		(r"in C:\Data\RF: busy", "in .: busy"),
		(r"in <C:\Data\RF> now", "in <.> now"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

// ---- finding 2: quotes ----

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

#[test]
fn a_quoted_path_ends_at_a_closing_quote_that_a_delimiter_follows() {
	for (input, expected) in [
		(r#"open "C:\a\b" now"#, r#"open "<path>" now"#),
		(r"open 'C:\a\O'Name\x' now", "open '<path>' now"),
		(r#"open "C:\a\b", then"#, r#"open "<path>", then"#),
		(r#"(see "C:\a\b")"#, r#"(see "<path>")"#),
		(r#"open "C:\a\b""#, r#"open "<path>""#),
		(r#"open "C:\a"b\c" end"#, r#"open "<path>" end"#),
		(r#"open "C:\a"x"#, r#"open "<path>"#),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn an_unclear_quote_hides_the_rest() {
	assert_eq!(text(r#"open "C:\a\b and more text"#), r#"open "<path>"#);
	assert_eq!(text(r#"say "C:\x"Name rest"#), r#"say "<path>"#);
}

#[test]
fn a_user_name_next_to_a_split_path_is_still_replaced() {
	let out = text(r"C:\Users\O'Name\x and Name again");
	assert!(!out.contains("Name"), "{out}");
	assert_eq!(
		text(r#"file ("C:\x") belongs to Name"#),
		r#"file ("<path>") belongs to <user>"#
	);
}

// ---- finding 3: the colon ----

#[test]
fn the_colon_rule_keeps_the_text_after_a_path_only_for_the_plain_error_shape() {
	for (input, expected) in [
		(
			r"failed to open C:\Users\someone\g.iso: denied",
			"failed to open <path>: denied",
		),
		(r"note: \\h\s\f: busy", "note: <path>: busy"),
		(r"C:\x: a: b", "<path>: b"),
		(r"C:\x: denied | next", "<path>: denied | next"),
		(r"C:\x: ", "<path>: "),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn a_colon_that_does_not_fit_the_plain_shape_hides_the_rest() {
	for input in [
		r"C:\Games\a: b\c.iso",
		r"C:\x: file not found.",
		r"C:\x: see a/b",
		r"C:\x: it's gone",
		r#"C:\x: say "no""#,
		r"C:\x:",
		r"C:\x:no",
		r"/home/a: b/c",
	] {
		assert_eq!(text(input), "<path>", "{input}");
	}
}

#[test]
fn a_colon_inside_quotes_never_ends_the_path() {
	assert_eq!(
		text(r#"open "C:\My: Folder\x" now"#),
		r#"open "<path>" now"#
	);
	assert_eq!(text(r#"open "C:\My: Folder" now"#), r#"open "<path>" now"#);
	assert_eq!(text(r"open 'C:\a: b' now"), "open '<path>' now");
}

// ---- finding 4: rooted paths with spaces ----

#[test]
fn a_rooted_path_may_have_spaces_and_quotes_in_a_segment() {
	for input in [
		"/My Games/x/y",
		r"\Program Files\x",
		"/My Games/x",
		r#"/My "Games"/x"#,
		r"\My 'G'\x",
		"/a b c/d e f",
	] {
		assert_eq!(text(input), "<path>", "{input}");
	}
}

#[test]
fn a_rooted_path_with_spaces_inside_a_message_hides_the_rest() {
	assert_eq!(text("cannot read /My Games/x/y now"), "cannot read <path>");
	assert_eq!(text(r"open \Program Files\x"), "open <path>");
	assert_eq!(text("at (/My Games/x)"), "at (<path>");
	assert_eq!(text(r#"at "/My Games/x" now"#), r#"at "<path>" now"#);
}

#[test]
fn text_that_only_looks_rooted_is_kept() {
	for kept in [
		"/x",
		"see /etc/ for details",
		"a /b/ c",
		"half/half and/or",
		"/ x",
		"in /",
	] {
		assert_eq!(text(kept), kept, "{kept}");
	}
}
