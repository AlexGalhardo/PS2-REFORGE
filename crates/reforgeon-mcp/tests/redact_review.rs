//! Findings of the specialist-security review of `TASK-353`: paths that still got through, and a
//! changed key that took the name of a real one. Every name and path is made up.
#![expect(clippy::panic, reason = "test helpers outside #[test] functions")]

use reforgeon_mcp::{RedactContext, redact_value};
use serde_json::{Value, json};

fn ctx() -> RedactContext {
	RedactContext {
		data_dir: r"C:\Data\RF".into(),
		user: None,
		host: None,
	}
}

fn text(input: &str) -> String {
	match redact_value(json!(input), &ctx()) {
		Value::String(s) => s,
		other => panic!("not a string: {other}"),
	}
}

/// Every input that still shows a piece of its path, with what came out. Every path has `Qsecret`
/// at each place that must be hidden.
fn shown(inputs: &[&str]) -> Vec<(String, String)> {
	inputs
		.iter()
		.map(|i| ((*i).to_owned(), text(i)))
		.filter(|(_, out)| out.contains("Qsecret"))
		.collect()
}

#[test]
fn a_terminal_sequence_never_takes_the_start_of_a_path() {
	// `/` and `.` are intermediate bytes of a CSI, and `\` and `~` are final bytes.
	assert_eq!(
		shown(&[
			"\x1b[/home/Qsecret/x",
			"\x1b[31 /home/Qsecret/x",
			"\x1b[\\Users\\Qsecret",
			"\x1b[31\\Users\\Qsecret",
			"\x1b[31\\\\Qsecret\\x",
			"\x1b[1~/Qsecret",
			"\x1b[../Qsecret",
			"\x1b[31..\\Qsecret",
			"\u{9b}/home/Qsecret/x",
			"\u{9b}\\Users\\Qsecret",
			"\u{9b}31~/Qsecret",
		]),
		[]
	);
}

#[test]
fn the_rest_of_a_terminal_sequence_before_a_path_does_not_hide_it() {
	// `ESC ( B` is what `tput sgr0` prints. Its last letter stays in the text.
	assert_eq!(
		shown(&[
			"\x1b(B/home/Qsecret/x",
			"\x1b(B~/Qsecret",
			"\x1b(B../Qsecret",
			"\x1b7/home/Qsecret/x",
			"\x1bM\\Users\\Qsecret",
			"\x1bOP/home/Qsecret/x",
			"\x1b[31/\u{e9}/Qsecret/x",
			"\u{8f}P/home/Qsecret/x",
		]),
		[]
	);
	// Text without a terminal sequence keeps its words.
	assert_eq!(text("and/or/maybe"), "and/or/maybe");
}

#[test]
fn a_path_after_a_letter_that_is_not_ascii_is_hidden() {
	assert_eq!(
		shown(&[
			"\u{958b}\u{3051}\u{307e}\u{305b}\u{3093}/home/Qsecret/x",
			"\u{958b}\\Users\\Qsecret",
			"\u{e9}~/Qsecret",
			"\u{3b1}../Qsecret",
			"\u{661}/home/Qsecret/x",
		]),
		[]
	);
	assert_eq!(text("caf\u{e9}/bar"), "caf\u{e9}/bar");
}
