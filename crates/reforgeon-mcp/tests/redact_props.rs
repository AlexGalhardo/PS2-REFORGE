//! The last round of the security review of the output filter: keys that become equal, the length
//! caps, and a property test with hostile names. The secrets are made-up pieces (`Q` and five
//! digits) that are put at every position of every path and in every name; none may be left in a key
//! or a value. Every name and path is made up.
#![expect(clippy::panic, reason = "test helpers outside #[test] functions")]

use proptest::prelude::*;
use reforgeon_mcp::{RedactContext, redact_value};
use serde_json::{Map, Value, json};

fn plain_context() -> RedactContext {
	RedactContext {
		data_dir: r"C:\Data\RF".into(),
		user: None,
		host: None,
	}
}

fn text_of(value: &Value) -> String {
	value
		.as_str()
		.unwrap_or_else(|| panic!("not a string: {value}"))
		.to_owned()
}

// ---- keys ----

#[test]
fn two_keys_that_become_equal_both_keep_their_value() {
	let value = json!({ "ti\u{200B}tle": 1, "title": 2 });
	let out = redact_value(value, &plain_context());
	let map = out.as_object().unwrap_or_else(|| panic!("not an object"));
	assert_eq!(map.len(), 2, "{out}");
	let mut values: Vec<i64> = map.values().filter_map(Value::as_i64).collect();
	values.sort_unstable();
	assert_eq!(values, [1, 2]);
	assert!(map.contains_key("title"), "{out}");
}

#[test]
fn many_keys_that_become_the_same_marker_keep_every_value() {
	let mut input = Map::new();
	for i in 0..50 {
		input.insert(format!(r"C:\Qsecret{i}\x"), json!(i));
	}
	input.insert("<path> (2)".to_owned(), json!(1000));
	let out = redact_value(Value::Object(input), &plain_context());
	let map = out.as_object().unwrap_or_else(|| panic!("not an object"));
	assert_eq!(map.len(), 51, "{out}");
	let mut values: Vec<i64> = map.values().filter_map(Value::as_i64).collect();
	values.sort_unstable();
	let mut expected: Vec<i64> = (0..50).collect();
	expected.push(1000);
	assert_eq!(values, expected);
	assert!(!out.to_string().contains("Qsecret"), "{out}");
}

#[test]
fn a_key_is_cut_to_the_string_cap_and_a_long_key_is_still_hidden() {
	let long = "k".repeat(5000);
	let out = redact_value(json!({ long: 1 }), &plain_context());
	let key = out
		.as_object()
		.and_then(|m| m.keys().next())
		.unwrap_or_else(|| panic!("no key"));
	assert_eq!(key.chars().count(), 4096);
	let path = format!(r"C:\Qsecret{}", "k".repeat(5000));
	let out = redact_value(json!({ path: 1 }), &plain_context());
	assert_eq!(out, json!({ "<path>": 1 }));
}

// ---- the length caps, near the cap, with a path at every offset ----

#[test]
fn the_caps_leave_no_piece_of_a_path_at_any_offset() {
	for cap_case in [("detail", 256usize), ("message", 4096usize)] {
		let (key, cap) = cap_case;
		for around in cap.saturating_sub(12)..cap + 12 {
			for lead in (0..around).filter(|l| *l + 40 >= around || l % 23 == 0) {
				let text = format!("{}{}", "x".repeat(lead), r" C:\Qsecret1\Qsecret2");
				let out = redact_value(json!({ key: text }), &plain_context());
				let shown = text_of(&out[key]);
				assert!(shown.chars().count() <= cap, "{key} {lead}");
				assert!(!shown.contains("Qsecret"), "{key} {lead}: {shown}");
			}
			// A text that is exactly as long as the cap, and one character more.
			for length in [around, around + 1] {
				let plain = "z".repeat(length);
				let out = redact_value(json!({ key: plain }), &plain_context());
				assert!(text_of(&out[key]).chars().count() <= cap);
			}
		}
	}
}

#[test]
fn a_key_near_the_cap_is_cut_and_hidden_the_same_way() {
	for length in 4085..4105 {
		let key = format!("{}{}", "x".repeat(length), r" C:\Qsecret1\Qsecret2");
		let out = redact_value(json!({ key: 1 }), &plain_context());
		let shown = out
			.as_object()
			.and_then(|m| m.keys().next())
			.unwrap_or_else(|| panic!("no key"));
		assert!(shown.chars().count() <= 4096, "{length}");
		assert!(!shown.contains("Qsecret"), "{length}: {shown}");
	}
}

// ---- hostile names ----

fn hostile() -> impl Strategy<Value = String> {
	proptest::collection::vec(
		prop_oneof![
			Just(" "),
			Just("'"),
			Just("\""),
			Just("`"),
			Just(":"),
			Just(": "),
			Just("<"),
			Just(">"),
			Just("|"),
			Just("?"),
			Just("*"),
			Just("("),
			Just(")"),
			Just("+"),
			Just(","),
			Just(";"),
			Just("&"),
			Just("-"),
			Just("_"),
			Just("."),
			Just("\u{e9}"),
			Just("\u{3b1}"),
			Just("a"),
			Just("1"),
		],
		0..4,
	)
	.prop_map(|pieces| pieces.concat())
}

fn secret() -> impl Strategy<Value = String> {
	"Q[0-9]{5}"
}

/// A name of a path: a hostile part, a secret and a hostile part.
fn component() -> impl Strategy<Value = (String, String)> {
	(hostile(), secret(), hostile()).prop_map(|(a, s, b)| (format!("{a}{s}{b}"), s))
}

fn root(secrets: &mut Vec<String>, kind: u8, sep: &str) -> String {
	match kind {
		0 => format!("C:{sep}"),
		1 => {
			secrets.push("Qsrv01".to_owned());
			secrets.push("Qshr02".to_owned());
			format!("{sep}{sep}Qsrv01{sep}Qshr02{sep}")
		}
		2 => sep.to_owned(),
		3 => format!("~{sep}"),
		4 => format!("{sep}{sep}?{sep}C:{sep}"),
		_ => format!("{sep}??{sep}C:{sep}"),
	}
}

fn generated_path() -> impl Strategy<Value = (String, Vec<String>)> {
	(
		0..6u8,
		proptest::bool::ANY,
		proptest::collection::vec(component(), 2..5),
	)
		.prop_map(|(kind, backslash, parts)| {
			let sep = if backslash { "\\" } else { "/" };
			let mut secrets = Vec::new();
			let head = root(&mut secrets, kind, sep);
			let names: Vec<String> = parts
				.into_iter()
				.map(|(name, secret)| {
					secrets.push(secret);
					name
				})
				.collect();
			(format!("{head}{}", names.join(sep)), secrets)
		})
}

fn leads() -> impl Strategy<Value = &'static str> {
	prop_oneof![
		Just(""),
		Just("see "),
		Just("x="),
		Just("("),
		Just("\""),
		Just("'"),
		Just("`"),
		Just("-I"),
		Just("\u{1b}[31m"),
		Just("failed to open "),
	]
}

fn trails() -> impl Strategy<Value = &'static str> {
	prop_oneof![
		Just(""),
		Just(" and then more text"),
		Just(": denied"),
		Just("\""),
		Just("'"),
		Just("`"),
		Just(": busy"),
		Just("\u{1b}[0m"),
	]
}

fn has_secret(haystack: &str, secrets: &[String]) -> Option<String> {
	let lower = haystack.to_lowercase();
	secrets
		.iter()
		.find(|s| lower.contains(&s.to_lowercase()))
		.cloned()
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(800))]

	#[test]
	fn no_secret_piece_of_a_hostile_path_is_left_in_a_value_or_a_key(
		(path, secrets) in generated_path(),
		lead in leads(),
		trail in trails(),
	) {
		let text = format!("{lead}{path}{trail}");
		let ctx = plain_context();
		let out = redact_value(json!({ text.clone(): text.clone(), "detail": text.clone() }), &ctx);
		let rendered = out.to_string();
		prop_assert!(has_secret(&rendered, &secrets).is_none(), "{:?} left in {} for {:?}", has_secret(&rendered, &secrets), rendered, text);
	}

	#[test]
	fn two_hostile_paths_in_one_string_leave_nothing(
		(first, mut secrets) in generated_path(),
		(second, more) in generated_path(),
		lead in leads(),
	) {
		secrets.extend(more);
		let text = format!("{lead}{first} and {second}");
		let out = redact_value(json!(text.clone()), &plain_context());
		let shown = text_of(&out);
		prop_assert!(has_secret(&shown, &secrets).is_none(), "{} left in {} for {:?}", has_secret(&shown, &secrets).unwrap_or_default(), shown, text);
	}
}

fn name_pair() -> impl Strategy<Value = (String, String)> {
	prop_oneof![
		Just(("Q11111".to_owned(), "Q11111-Pad".to_owned())),
		Just(("Q11111-Pad".to_owned(), "Q11111".to_owned())),
		Just(("Q11111 Pad".to_owned(), "Q11111".to_owned())),
		Just(("Q11111".to_owned(), "q11111".to_owned())),
		Just(("Q22222".to_owned(), "Q22222_Pad".to_owned())),
		Just(("Q33333-A-B".to_owned(), "Q33333-A".to_owned())),
		Just(("Q44444".to_owned(), "Q44444".to_owned())),
	]
}

fn glue() -> impl Strategy<Value = &'static str> {
	prop_oneof![
		Just(" "),
		Just(", "),
		Just(";"),
		Just("("),
		Just(")"),
		Just("="),
		Just("_"),
		Just("-"),
		Just("."),
		Just("\""),
	]
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(1000))]

	#[test]
	fn overlapping_hostile_names_are_always_replaced_whole(
		(user, host) in name_pair(),
		pieces in proptest::collection::vec((glue(), 0..4usize, proptest::bool::ANY), 1..8),
	) {
		let ctx = RedactContext {
			data_dir: r"C:\Data\RF".into(),
			user: Some(user.clone()),
			host: Some(host.clone()),
		};
		let mut text = String::new();
		for (glue, which, upper) in pieces {
			let name = match which {
				0 => user.clone(),
				1 => host.clone(),
				2 => format!("{user}-{host}"),
				_ => "word".to_owned(),
			};
			text.push_str(glue);
			text.push_str(&if upper { name.to_uppercase() } else { name });
		}
		let out = text_of(&redact_value(json!(text.clone()), &ctx));
		let lower = out.to_lowercase();
		for name in [&user, &host] {
			prop_assert!(!lower.contains(&name.to_lowercase()), "{name} left in {out} for {text:?}");
		}
	}
}
