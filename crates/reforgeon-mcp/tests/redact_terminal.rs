//! Finding 5 of the security review of the output filter: terminal colour codes and compiler flags
//! that touch a path. Every name and path is made up.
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

#[test]
fn a_colour_code_before_a_path_does_not_hide_it() {
	for (input, expected) in [
		("\x1b[31mC:\\x", " <path>"),
		("\x1b[1;31m/home/x/y\x1b[0m", " <path>"),
		("\x1b[0;32mC:\\a\\b", " <path>"),
		("\u{9b}31mC:\\x", " <path>"),
		("\u{9b}1;31m~/x", " <path>"),
		(
			"error \x1b[31mfailed\x1b[0m at C:\\x",
			"error  failed  at <path>",
		),
		("\x1b[?25lC:\\x", " <path>"),
	] {
		assert_eq!(text(input), expected, "{input:?}");
	}
}

#[test]
fn an_operating_system_command_before_a_path_does_not_hide_it() {
	for (input, expected) in [
		("\x1b]0;a title\x07C:\\x", " <path>"),
		("\x1b]8;;http-link\x1b\\C:\\x", " <path>"),
		("\u{9d}0;t\u{9c}C:\\x", " <path>"),
		("\u{9d}0;t\x07C:\\x", " <path>"),
		("\x1b]0;t\x07/home/x/y", " <path>"),
	] {
		assert_eq!(text(input), expected, "{input:?}");
	}
}

#[test]
fn a_final_letter_that_is_a_drive_letter_is_kept() {
	// `ESC [ 3 1 C` is a complete sequence, and the `C` could as well be the drive letter.
	assert_eq!(text("\x1b[31C:\\x"), " <path>");
	assert_eq!(text("\x1b[31 C:\\x"), " <path>");
	assert_eq!(text("\u{9b}31C:\\x"), " <path>");
}

#[test]
fn an_unfinished_sequence_neither_hides_a_path_nor_leaves_one_visible() {
	assert_eq!(text("\x1b[31"), " [31");
	assert_eq!(text("\x1b]0;title C:\\x"), " ]0;title <path>");
	assert_eq!(text("a\u{9b}"), "a ");
	assert_eq!(text("\x1b[31;"), " [31;");
	// Many introducers with no end must not make the work grow faster than the text.
	let flood = "\x1b]".repeat(20_000) + "C:\\x";
	let out = text(&flood);
	assert!(!out.contains('\\'), "{out}");
	let params = "\x1b[".to_owned() + &"1;".repeat(20_000);
	assert!(text(&params).starts_with(" ["));
}

#[test]
fn a_hidden_character_inside_a_sequence_or_before_a_path_does_not_split_them() {
	assert_eq!(text("\x1b[3\u{200B}1mC:\\x"), " <path>");
	assert_eq!(text("\x1b[31m\u{200B}C:\\x"), " <path>");
	assert_eq!(text("\x1b[31\u{2060}m\u{E0041}/home/x/y"), " <path>");
	assert_eq!(text("\x1b]0;t\u{FE0F}\x07C:\\x"), " <path>");
}

#[test]
fn a_compiler_flag_before_a_path_does_not_hide_it() {
	for (input, expected) in [
		(r"-IC:\x", "-I<path>"),
		("-L/home/x/y", "-L<path>"),
		("-isystem/home/x/y", "-isystem<path>"),
		("-I~/x", "-I<path>"),
		(r"-LD:/a/b", "-L<path>"),
		(r"-I\\server\share\x", "-I<path>"),
		(r"cc -I/opt/a/b -o out", "cc -I<path>"),
		("--include-dir=/home/x/y", "--include-dir=<path>"),
		(r"-fmacro-prefix-map=C:\x", "-fmacro-prefix-map=<path>"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn drive_unc_and_device_forms_are_found_after_a_letter() {
	for (input, expected) in [
		(r"fileC:\x", "file<path>"),
		(r"readC:/a/b", "read<path>"),
		(r"x\\server\share", "x<path>"),
		(r"a\\.\COM1", "a<path>"),
		("xx//?/UNC/h/s", "xx<path>"),
		(r"1\??\C:\x", "1<path>"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn rooted_and_home_forms_after_a_word_are_not_taken_for_paths() {
	for kept in [
		"state-of-the-art/foo/bar",
		"-v/x",
		"-x",
		"ratio 3:1",
		"and/or/maybe",
	] {
		assert_eq!(text(kept), kept, "{kept}");
	}
}
