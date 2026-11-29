//! The output filter (`TASK-353`, `EPIC-019` section 6.5). Every name and path is made up.
#![expect(clippy::panic, reason = "test helpers outside #[test] functions")]

use proptest::prelude::*;
use reforgeon_mcp::{RedactContext, redact_value};
use serde_json::{Value, json};

fn ctx() -> RedactContext {
	RedactContext {
		data_dir: r"C:\Data\RF".into(),
		user: Some("someone".into()),
		host: Some("hostbox".into()),
	}
}

fn text_with(input: &str, ctx: &RedactContext) -> String {
	match redact_value(json!(input), ctx) {
		Value::String(s) => s,
		other => panic!("not a string: {other}"),
	}
}

fn text(input: &str) -> String {
	text_with(input, &ctx())
}

#[test]
fn rule_2_the_path_keys_are_removed_wherever_they_appear() {
	let value = json!({
		"image_path": "x",
		"keep": 1,
		"nested": [{ "path": "x", "dir": "x", "home": "x", "user": "x", "username": "x", "host": "x", "title": "T" }],
		"Image_Path": "x",
	});
	assert_eq!(
		redact_value(value, &ctx()),
		json!({ "keep": 1, "nested": [{ "title": "T" }] })
	);
}

#[test]
fn rule_2_a_key_with_an_invisible_character_is_still_removed() {
	let value = json!({ "ima\u{200B}ge_path": "x", "pa\u{E0041}th": "y", "ok": "z" });
	assert_eq!(redact_value(value, &ctx()), json!({ "ok": "z" }));
}

#[test]
fn rule_3_whole_values_in_every_form_become_path() {
	for form in [
		r"C:\x",
		"C:/x",
		r"\\?\C:\x",
		r"\\server\share\x",
		"//?/UNC/h/s",
		r"\??\C:\x",
		"~/x",
		r"~\x",
		"/home/x/y",
		r"\Users\x",
		r"\\.\COM1",
		"z:/a/b",
	] {
		assert_eq!(text(form), "<path>", "{form}");
	}
}

#[test]
fn rule_3_paths_in_the_middle_of_a_message_keep_the_text_around_them() {
	for (input, expected) in [
		(
			r"failed to open C:\Users\someone\g.iso: denied",
			"failed to open <path>: denied",
		),
		(r#"at "/home/someone/g.iso""#, r#"at "<path>""#),
		("path=D:/a b/c", "path=<path>"),
		// Changed by the rule that a path hides everything to the end of the string (the only
		// exceptions: a closing quote that ends the string, and the suffix `: denied`). Each case
		// used to keep the text after the path.
		("`~/games/x` is gone", "`<path>"),
		(r#"open "C:\Program Files\x" now"#, r#"open "<path>"#),
		(r"a <C:\x> b", "a <<path>"),
		(r"first C:\x | second", "first <path>"),
		(r"note: \\h\s\f: busy", "note: <path>"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn rule_3_a_line_break_is_a_space_by_rule_7_so_it_does_not_end_a_path() {
	// Rule 7 runs first, so the line break is already a space when the path is scanned, and a path
	// runs to the end of the string: more text is hidden, never less.
	assert_eq!(text("line one C:\\x\nline two"), "line one <path>");
}

#[test]
fn rule_3_a_path_with_spaces_is_replaced_whole() {
	assert_eq!(text(r"C:\Program Files\x"), "<path>");
	assert_eq!(text("d: /var/some dir/x y z"), "d: <path>");
}

#[test]
fn rule_3_a_path_split_by_an_invisible_character_is_still_replaced() {
	assert_eq!(text("C:\\Us\u{200B}ers\\x"), "<path>");
	assert_eq!(text("/ho\u{2060}me/x/y"), "<path>");
	assert_eq!(text("see \u{200B}C:\\x\u{2060}\\y"), "see <path>");
}

#[test]
fn rule_3_ordinary_text_with_one_slash_or_one_segment_is_kept() {
	for kept in [
		"and/or",
		"1/2",
		"a/b",
		"/x",
		r"\x",
		"save 3/4 done",
		"C: drive",
	] {
		assert_eq!(text(kept), kept, "{kept}");
	}
}

#[test]
fn rule_3_a_path_inside_the_data_directory_becomes_relative() {
	for (input, expected) in [
		(r"C:\Data\RF\games\X\saves", r"games\X\saves"),
		("C:/Data/RF/games/X", "games/X"),
		(r"c:\data\rf\logs\a.log", r"logs\a.log"),
		(r"C:\Data\RF", "."),
		// Changed by the single scan: what follows the data folder must be a plain relative path to
		// the end of the string, and a colon makes it unclear where that path ends.
		(r"error in C:\Data\RF\cache: busy", "error in <path>"),
		(r#"open "C:\Data\RF\a\b""#, r#"open "a\b""#),
		(r"C:\Data\RF/mixed\x", r"mixed\x"),
	] {
		assert_eq!(text(input), expected, "{input}");
	}
}

#[test]
fn rule_3_a_longer_directory_name_is_not_the_data_directory() {
	assert_eq!(text(r"C:\Data\RF2\x"), "<path>");
	assert_eq!(text(r"C:\Data\RFx"), "<path>");
}

#[test]
fn rule_3_the_data_directory_works_without_a_drive_with_a_trailing_separator_or_empty() {
	let ctx = RedactContext {
		data_dir: "/srv/rf/data/".into(),
		user: None,
		host: None,
	};
	assert_eq!(text_with("/srv/rf/data/games/a", &ctx), "games/a");
	assert_eq!(text_with("x /srv/rf/data/cache", &ctx), "x cache");
	let none = RedactContext {
		data_dir: String::new().into(),
		user: None,
		host: None,
	};
	assert_eq!(text_with("/home/x/y", &none), "<path>");
}

#[test]
fn rule_4_the_user_and_the_host_are_replaced_as_whole_words() {
	let ctx = RedactContext {
		data_dir: "d".into(),
		user: Some("user".into()),
		host: Some("hostbox".into()),
	};
	assert_eq!(text_with("userland stays", &ctx), "userland stays");
	assert_eq!(text_with("the User said", &ctx), "the <user> said");
	assert_eq!(text_with("user", &ctx), "<user>");
	assert_eq!(text_with("(USER)", &ctx), "(<user>)");
	assert_eq!(text_with("an auser here", &ctx), "an auser here");
	assert_eq!(text_with("to HostBox, then", &ctx), "to <host>, then");
	assert_eq!(text_with("hostboxes", &ctx), "hostboxes");
	assert_eq!(text_with("user user", &ctx), "<user> <user>");
}

#[test]
fn rule_4_a_missing_name_replaces_nothing() {
	let ctx = RedactContext {
		data_dir: "d".into(),
		user: None,
		host: Some(String::new()),
	};
	assert_eq!(text_with("user hostbox", &ctx), "user hostbox");
}

#[test]
fn rule_7_hidden_characters_are_removed_and_controls_become_spaces() {
	let title = "A\u{E0041}\u{E007A}\u{202E}B\u{2066}\u{2069}C\u{200B}\u{200C}\u{200D}\u{2060}\u{FEFF}D\u{FE00}\u{FE0F}E\u{E0100}\u{E01EF}F\0G\x1bH\nI\u{061C}\u{200E}\u{200F}J\u{00AD}K";
	assert_eq!(text(title), "ABCDEF G H IJK");
}

#[test]
fn rule_7_applies_to_keys_too() {
	let value = json!({ "ti\u{200B}tle": "x", "a\nb": "y" });
	assert_eq!(
		redact_value(value, &ctx()),
		json!({ "title": "x", "a b": "y" })
	);
}

#[test]
fn rule_7_visible_letters_of_other_scripts_are_kept() {
	let kept = "Okami \u{30B2}\u{30FC}\u{30E0} caf\u{e9} \u{5E9}\u{5DC}\u{5D5}\u{5DD}";
	assert_eq!(text(kept), kept);
}

#[test]
fn rule_5_engine_detail_and_hint_are_cut_to_256_characters_after_redaction() {
	let long = "x".repeat(1000);
	let value = json!({ "error": { "detail": long, "hint": long, "message": long } });
	let out = redact_value(value, &ctx());
	for key in ["detail", "hint"] {
		let s = out["error"][key].as_str().unwrap();
		assert_eq!(s.chars().count(), 256, "{key}");
		assert!(s.ends_with("..."), "{key}");
		assert!(s.starts_with("xxx"));
	}
	assert_eq!(
		out["error"]["message"].as_str().unwrap().chars().count(),
		1000
	);
}

#[test]
fn rule_5_a_path_at_the_cut_leaves_no_fragment() {
	for before in [230, 245, 250, 252, 253, 254, 255, 256, 260] {
		let detail = format!(
			"{} C:\\Users\\someone\\games\\g.iso end",
			"a".repeat(before)
		);
		let out = redact_value(json!({ "detail": detail }), &ctx());
		let s = out["detail"].as_str().unwrap();
		assert!(s.chars().count() <= 256, "{before}: {}", s.chars().count());
		for fragment in ["Users", "someone", "games", "g.iso", "C:", ":\\"] {
			assert!(!s.contains(fragment), "{before}: {fragment} in {s}");
		}
	}
}

#[test]
fn rule_5_any_other_string_is_cut_to_4096_characters() {
	let out = text(&"y".repeat(10_000));
	assert_eq!(out.chars().count(), 4096);
	assert!(out.ends_with("..."));
	let exact = "z".repeat(4096);
	assert_eq!(text(&exact), exact);
	let over = "z".repeat(4097);
	assert_eq!(text(&over).chars().count(), 4096);
}

#[test]
fn rule_5_the_cut_falls_on_a_character_boundary() {
	let out = text(&"\u{1F600}".repeat(5000));
	assert_eq!(out.chars().count(), 4096);
	assert!(out.ends_with("..."));
	let detail = redact_value(json!({ "detail": "\u{e9}".repeat(400) }), &ctx());
	assert_eq!(detail["detail"].as_str().unwrap().chars().count(), 256);
}

fn nested(levels: usize, leaf: Value) -> Value {
	let mut v = leaf;
	for _ in 0..levels {
		v = json!([v]);
	}
	v
}

#[test]
fn rule_6_values_deeper_than_64_levels_are_replaced_by_null() {
	let at_64 = redact_value(nested(64, json!("leaf")), &ctx());
	assert_eq!(at_64, nested(64, json!("leaf")));
	let at_65 = redact_value(nested(65, json!("leaf")), &ctx());
	assert_eq!(at_65, nested(65, Value::Null));
	let deep = redact_value(nested(200, json!("C:\\secret\\x")), &ctx());
	assert_eq!(deep, nested(65, Value::Null));
	let object = redact_value(json!({ "a": nested(70, json!("leaf")) }), &ctx());
	assert!(!object.to_string().contains("leaf"));
}

#[test]
fn numbers_booleans_and_null_pass_through_unchanged() {
	let value = json!({ "n": 1, "f": 1.5, "b": true, "z": null, "list": [1, 2, 3] });
	assert_eq!(redact_value(value.clone(), &ctx()), value);
}

#[test]
fn a_realistic_document_is_filtered_everywhere() {
	let value = json!({
		"games": [{ "id": "SLUS-00000", "image_path": r"C:\Games\a.iso", "title": "A\u{202E}B" }],
		"error": { "code": "RF-IO-001", "message": r"cannot read C:\Games\a.iso: denied", "hint": "ask someone" },
	});
	let out = redact_value(value, &ctx());
	assert_eq!(
		out,
		json!({
			"games": [{ "id": "SLUS-00000", "title": "AB" }],
			"error": { "code": "RF-IO-001", "message": "cannot read <path>: denied", "hint": "ask <user>" },
		})
	);
}

fn leak_free(value: &Value) -> bool {
	match value {
		Value::String(s) => !hidden_or_path(s),
		Value::Array(a) => a.iter().all(leak_free),
		Value::Object(m) => m.iter().all(|(k, v)| !hidden_or_path(k) && leak_free(v)),
		_ => true,
	}
}

/// Independent of the filter: the generated text holds no `/`, `\` or hidden character except
/// the ones that the generators put there as paths or hidden characters.
fn hidden_or_path(s: &str) -> bool {
	s.contains(['/', '\\']) || s.chars().any(is_hidden)
}

fn is_hidden(c: char) -> bool {
	c.is_control()
		|| matches!(c,
			'\u{00AD}' | '\u{0600}'..='\u{0605}' | '\u{061C}' | '\u{06DD}' | '\u{070F}' | '\u{0890}'..='\u{0891}'
			| '\u{08E2}' | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}' | '\u{180E}'
			| '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}'
			| '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}'
			| '\u{13430}'..='\u{1343F}' | '\u{E0000}'..='\u{E0FFF}')
}

fn path_form() -> impl Strategy<Value = String> {
	let seg_list = proptest::collection::vec("[a-z]{1,6}", 2..5);
	(0..9usize, seg_list, proptest::bool::ANY).prop_map(|(kind, segs, back)| {
		let sep = if back { "\\" } else { "/" };
		let joined = segs.join(sep);
		match kind {
			0 => format!("C:{sep}{joined}"),
			1 => format!("z:{sep}{joined}"),
			2 => format!("{sep}{sep}{joined}"),
			3 => format!("{sep}{sep}?{sep}C:{sep}{joined}"),
			4 => format!("\\??\\C:\\{}", segs.join("\\")),
			5 => format!("~{sep}{joined}"),
			6 => format!("{sep}{joined}"),
			7 => format!("{sep}{sep}?{sep}UNC{sep}{joined}"),
			_ => format!("{sep}{sep}.{sep}{joined}"),
		}
	})
}

fn hidden_char() -> impl Strategy<Value = char> {
	prop_oneof![
		Just('\u{200B}'),
		Just('\u{2060}'),
		Just('\u{202E}'),
		Just('\u{E0041}'),
		Just('\u{FE0F}'),
		Just('\u{E0100}'),
		Just('\0'),
		Just('\n'),
		Just('\u{1b}'),
	]
}

fn generated_text() -> impl Strategy<Value = String> {
	let piece = prop_oneof![
		"[a-zA-Z ]{0,12}",
		(
			path_form(),
			prop_oneof![Just(" "), Just("\""), Just("("), Just("="), Just(": ")]
		)
			.prop_map(|(p, lead)| format!("{lead}{p}")),
		hidden_char().prop_map(String::from),
	];
	proptest::collection::vec(piece, 0..8).prop_map(|v| v.concat())
}

fn generated_json() -> impl Strategy<Value = Value> {
	let leaf = prop_oneof![
		Just(Value::Null),
		any::<bool>().prop_map(Value::Bool),
		any::<i32>().prop_map(|n| json!(n)),
		generated_text().prop_map(Value::String),
	];
	leaf.prop_recursive(4, 32, 4, |inner| {
		prop_oneof![
			proptest::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
			proptest::collection::vec(("[a-z]{1,5}", inner), 0..4)
				.prop_map(|pairs| Value::Object(pairs.into_iter().collect())),
		]
	})
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(512))]

	#[test]
	fn no_output_string_holds_a_path_form_or_a_hidden_character(value in generated_json()) {
		let out = redact_value(value, &ctx());
		prop_assert!(leak_free(&out), "{out}");
	}

	#[test]
	fn the_filter_is_idempotent(value in generated_json()) {
		let once = redact_value(value, &ctx());
		let twice = redact_value(once.clone(), &ctx());
		prop_assert_eq!(once, twice);
	}
}
