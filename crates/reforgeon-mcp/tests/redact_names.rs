//! Finding 6 of the security review of the output filter: the user and host names. Both names are
//! looked for in the original text in one pass, the longest match wins at each position, and a
//! marker is never replaced again. Every name is made up.
#![expect(clippy::panic, reason = "test helpers outside #[test] functions")]

use reforgeon_mcp::{RedactContext, redact_value};
use serde_json::{Value, json};

fn names(user: &str, host: &str) -> RedactContext {
	RedactContext {
		data_dir: "d".into(),
		user: Some(user.into()),
		host: Some(host.into()),
	}
}

fn text(input: &str, ctx: &RedactContext) -> String {
	match redact_value(json!(input), ctx) {
		Value::String(s) => s,
		other => panic!("not a string: {other}"),
	}
}

#[test]
fn the_longer_name_wins_when_one_name_starts_the_other() {
	let ctx = names("alice", "alice-ThinkPad");
	for (input, expected) in [
		("alice-ThinkPad", "<host>"),
		("alice", "<user>"),
		("ThinkPad-alice", "ThinkPad-<user>"),
		("alice-ThinkPad and alice", "<host> and <user>"),
		("ALICE-thinkpad", "<host>"),
		("Alice", "<user>"),
		("(alice-ThinkPad)", "(<host>)"),
		("alice-ThinkPadX", "<user>-ThinkPadX"),
	] {
		assert_eq!(text(input, &ctx), expected, "{input}");
	}
}

#[test]
fn the_result_does_not_depend_on_which_name_is_the_user() {
	let ctx = names("alice-ThinkPad", "alice");
	for (input, expected) in [
		("alice-ThinkPad", "<user>"),
		("alice", "<host>"),
		("alice-ThinkPad and alice", "<user> and <host>"),
	] {
		assert_eq!(text(input, &ctx), expected, "{input}");
	}
	let same = names("alice", "ALICE");
	assert_eq!(text("alice", &same), "<user>");
}

#[test]
fn a_name_with_a_hyphen_or_a_space_is_found_whole() {
	let ctx = names("mary ann", "my-host");
	assert_eq!(text("mary ann here", &ctx), "<user> here");
	assert_eq!(text("on my-host now", &ctx), "on <host> now");
	assert_eq!(text("my-hosts", &ctx), "my-hosts");
	assert_eq!(text("mary  ann", &ctx), "mary  ann");
}

#[test]
fn a_name_next_to_an_underscore_or_another_symbol_is_replaced() {
	let ctx = names("alice", "hostbox");
	assert_eq!(text("alice_x", &ctx), "<user>_x");
	assert_eq!(text("x_alice", &ctx), "x_<user>");
	assert_eq!(text("x-alice-y", &ctx), "x-<user>-y");
	assert_eq!(text("alice.", &ctx), "<user>.");
	assert_eq!(text("alice1", &ctx), "alice1");
	assert_eq!(text("1alice", &ctx), "1alice");
	assert_eq!(text("alic\u{e9}", &ctx), "alic\u{e9}");
	assert_eq!(text("alice\u{e9}", &ctx), "alice\u{e9}");
	assert_eq!(text("alice alice", &ctx), "<user> <user>");
}

#[test]
fn a_marker_is_never_replaced_again() {
	let host_is_user = names("alice", "user");
	assert_eq!(text("alice", &host_is_user), "<user>");
	assert_eq!(text("user", &host_is_user), "<host>");
	assert_eq!(text("alice user", &host_is_user), "<user> <host>");

	let user_is_path = names("path", "hostbox");
	assert_eq!(text("see path now", &user_is_path), "see <user> now");
	assert_eq!(text(r"C:\x", &user_is_path), "<path>");
	assert_eq!(text("<path> and path", &user_is_path), "<path> and <user>");

	let user_is_user = names("user", "host");
	assert_eq!(
		text("user <user> host <host>", &user_is_user),
		"<user> <user> <host> <host>"
	);
}

#[test]
fn a_name_that_rule_7_changes_is_cleaned_like_the_text() {
	let hidden = names("al\u{200B}ice", "ho\u{E0041}st");
	assert_eq!(text("alice", &hidden), "<user>");
	assert_eq!(text("al\u{200B}ice", &hidden), "<user>");
	assert_eq!(text("host", &hidden), "<host>");
	let control = names("al\nice", "hostbox");
	assert_eq!(text("al ice", &control), "<user>");
	assert_eq!(text("al\nice", &control), "<user>");
	let sequence = names("\u{1b}[31malice", "hostbox");
	// The name is cleaned like the text, so the colour code goes and the letters stay.
	assert_eq!(text("alice", &sequence), "<user>");
}

#[test]
fn letters_that_change_length_in_lower_case_are_matched() {
	let ctx = names("STRASSE", "hostbox");
	assert_eq!(text("stra\u{df}e", &ctx), "<user>");
	assert_eq!(text("Stra\u{df}e!", &ctx), "<user>!");
	assert_eq!(text("xx stra\u{df}e yy", &ctx), "xx <user> yy");
	let sharp = names("stra\u{df}e", "hostbox");
	assert_eq!(text("STRASSE", &sharp), "<user>");
	assert_eq!(text("Strasse", &sharp), "<user>");
	let dotted = names("\u{130}stanbul", "hostbox");
	assert_eq!(text("i\u{307}stanbul", &dotted), "<user>");
	assert_eq!(text("\u{130}STANBUL", &dotted), "<user>");
	let lone = names("ss", "hostbox");
	assert_eq!(text("\u{df}", &lone), "<user>");
}

#[test]
fn overlapping_and_nested_names_are_replaced_once_each() {
	let ctx = names("ab", "abc");
	assert_eq!(text("abc", &ctx), "<host>");
	assert_eq!(text("ab", &ctx), "<user>");
	assert_eq!(text("abc ab abcd", &ctx), "<host> <user> abcd");
	let nested = names("aa", "hostbox");
	assert_eq!(text("aa aaa", &nested), "<user> aaa");
}

#[test]
fn empty_names_and_names_with_symbols_are_handled() {
	let ctx = RedactContext {
		data_dir: "d".into(),
		user: Some("   ".into()),
		host: Some(String::new()),
	};
	assert_eq!(text("anything at all", &ctx), "anything at all");
	let dot = names("a.b", "hostbox");
	assert_eq!(text("a.b axb", &dot), "<user> axb");
	let paren = names("(x)", "hostbox");
	assert_eq!(text("a(x)", &paren), "a<user>");
}
