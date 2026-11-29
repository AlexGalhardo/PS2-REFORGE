//! `parse_overlay_line`: what is an event line and what is not (EPIC-021, TASK-378).

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use proptest::prelude::*;
use reforgeon_core::engine::LogStream;
use reforgeon_core::overlay_events::{
	LINE_PREFIX, MAX_LINE_BYTES, OverlayEvent, OverlayLineError, parse_overlay_line,
};
use reforgeon_core::runtime_settings::OverlayToken;
use serde_json::{Value, json};

const TOKEN: &str = "00112233445566778899aabbccddeeff";

fn token() -> OverlayToken {
	OverlayToken::from_hex(TOKEN).expect("a valid token")
}

fn line(body: &Value) -> String {
	format!("{LINE_PREFIX} {body}")
}

fn parse(text: &str) -> Result<OverlayEvent, OverlayLineError> {
	parse_overlay_line(LogStream::Stdout, text, &token())
}

fn changed() -> Value {
	json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "video.fps_limit",
		"value": 60, "scope": "game"})
}

#[test]
fn overlay_parse_the_four_events() {
	assert_eq!(
		parse(&line(&changed())),
		Ok(OverlayEvent::SettingChanged {
			key: "video.fps_limit".into(),
			value: json!(60)
		})
	);
	assert_eq!(
		parse(&line(&json!({"token": TOKEN, "event": "overlay.opened"}))),
		Ok(OverlayEvent::Opened)
	);
	assert_eq!(
		parse(&line(
			&json!({"token": TOKEN, "event": "overlay.closed", "paused_ms": 12000})
		)),
		Ok(OverlayEvent::Closed { paused_ms: 12000 })
	);
	let caps = parse(&line(
		&json!({"token": TOKEN, "event": "overlay.capabilities",
		"unsupported": {"video.msaa": ["8"], "video.fxaa": true}, "live": ["video.fps_limit"]}),
	));
	let Ok(OverlayEvent::Capabilities(caps)) = caps else {
		panic!("capabilities: {caps:?}");
	};
	assert_eq!(caps.live, ["video.fps_limit"]);
	assert_eq!(caps.unsupported["video.fxaa"], json!(true));
	assert_eq!(caps.unsupported["video.msaa"], json!(["8"]));
	// Strings, booleans and numbers are the values of a setting.
	for value in [json!("native"), json!(true), json!(0), json!(-1)] {
		let mut body = changed();
		body["value"] = value.clone();
		assert_eq!(
			parse(&line(&body)),
			Ok(OverlayEvent::SettingChanged {
				key: "video.fps_limit".into(),
				value
			})
		);
	}
}

#[test]
fn overlay_parse_only_standard_output_counts() {
	assert_eq!(
		parse_overlay_line(LogStream::Stderr, &line(&changed()), &token()),
		Err(OverlayLineError::WrongStream)
	);
}

#[test]
fn overlay_parse_the_prefix_is_exact_and_at_column_zero() {
	let json = changed().to_string();
	for (text, why) in [
		(json.clone(), OverlayLineError::NoPrefix),
		(format!(" {LINE_PREFIX} {json}"), OverlayLineError::NoPrefix),
		(
			format!("\u{feff}{LINE_PREFIX} {json}"),
			OverlayLineError::NoPrefix,
		),
		(format!("{LINE_PREFIX}{json}"), OverlayLineError::NoPrefix),
		(format!("{LINE_PREFIX}\t{json}"), OverlayLineError::NoPrefix),
		(
			format!("@@reforge-overla {json}"),
			OverlayLineError::NoPrefix,
		),
		(
			format!("@@REFORGE-OVERLAY {json}"),
			OverlayLineError::NoPrefix,
		),
		(
			format!("[x] {LINE_PREFIX} {json}"),
			OverlayLineError::NoPrefix,
		),
		(String::new(), OverlayLineError::NoPrefix),
	] {
		assert_eq!(parse(&text), Err(why), "{text:?}");
	}
}

#[test]
fn overlay_parse_the_token_is_checked_before_anything_else() {
	let mut wrong = changed();
	wrong["token"] = json!("0".repeat(32));
	assert_eq!(parse(&line(&wrong)), Err(OverlayLineError::WrongToken));
	// A wrong token with a broken event is a token error, not an event error.
	assert_eq!(
		parse(&line(&json!({"token": "x", "event": 5}))),
		Err(OverlayLineError::WrongToken)
	);
	for bad in [
		json!({"event": "overlay.opened"}),
		json!({"token": null, "event": "overlay.opened"}),
		json!({"token": 12, "event": "overlay.opened"}),
		json!({"token": [TOKEN], "event": "overlay.opened"}),
	] {
		assert_eq!(
			parse(&line(&bad)),
			Err(OverlayLineError::MissingToken),
			"{bad}"
		);
	}
	for near in [
		TOKEN.to_ascii_uppercase(),
		TOKEN[1..].to_owned(),
		format!("{TOKEN}0"),
		format!(" {TOKEN}"),
		format!("{TOKEN} "),
	] {
		let body = json!({"token": near, "event": "overlay.opened"});
		assert_eq!(
			parse(&line(&body)),
			Err(OverlayLineError::WrongToken),
			"{near:?}"
		);
	}
}

#[test]
fn overlay_parse_the_size_limit_is_on_the_whole_line() {
	let mut body = changed();
	let base = line(&body).len();
	body["pad"] = json!("x".repeat(MAX_LINE_BYTES - base - ", \"pad\":\"\"".len() + 1));
	let at_limit = line(&body);
	assert_eq!(at_limit.len(), MAX_LINE_BYTES);
	assert!(parse(&at_limit).is_ok());
	body["pad"] = json!("x".repeat(MAX_LINE_BYTES));
	assert_eq!(parse(&line(&body)), Err(OverlayLineError::TooLong));
	assert_eq!(
		parse(&format!("{at_limit}x")),
		Err(OverlayLineError::TooLong)
	);
}

#[test]
fn overlay_parse_text_that_is_not_utf8_is_refused() {
	let bytes = [
		LINE_PREFIX.as_bytes(),
		b" {\"token\":\"",
		TOKEN.as_bytes(),
		b"\",\"event\":\"overlay.opened\",\"x\":\"",
		&[0xff, 0xfe],
		b"\"}",
	]
	.concat();
	// The output reader decodes lossily, which is what the parser then sees.
	let decoded = String::from_utf8_lossy(&bytes).into_owned();
	assert_eq!(parse(&decoded), Err(OverlayLineError::NotUtf8));
}

#[test]
fn overlay_parse_malformed_json_is_an_error_not_a_panic() {
	for text in [
		format!("{LINE_PREFIX} "),
		format!("{LINE_PREFIX} {{"),
		format!("{LINE_PREFIX} nope"),
		format!("{LINE_PREFIX} null"),
		format!("{LINE_PREFIX} [1]"),
		format!("{LINE_PREFIX} \"text\""),
		format!("{LINE_PREFIX} 5"),
		format!("{LINE_PREFIX} {} tail", changed()),
		format!("{LINE_PREFIX} {}{}", changed(), changed()),
		format!("{LINE_PREFIX} {}", "[".repeat(3000)),
		format!("{LINE_PREFIX} {{\"token\":{}}}", "[".repeat(3000)),
	] {
		assert_eq!(
			parse(&text),
			Err(OverlayLineError::InvalidJson),
			"{text:.60}"
		);
	}
}

#[test]
#[expect(clippy::too_many_lines, reason = "one row per rejected shape")]
fn overlay_parse_unknown_events_and_wrong_types_are_errors() {
	let cases: Vec<(Value, OverlayLineError)> = vec![
		(
			json!({"token": TOKEN, "event": "overlay.nope"}),
			OverlayLineError::UnknownEvent,
		),
		(
			json!({"token": TOKEN, "event": "OVERLAY.OPENED"}),
			OverlayLineError::UnknownEvent,
		),
		(json!({"token": TOKEN}), OverlayLineError::BadField),
		(
			json!({"token": TOKEN, "event": 7}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": null}),
			OverlayLineError::BadField,
		),
		// paused_ms
		(
			json!({"token": TOKEN, "event": "overlay.closed"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.closed", "paused_ms": -1}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.closed", "paused_ms": "5"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.closed", "paused_ms": 1.5}),
			OverlayLineError::BadField,
		),
		// setting_changed
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "value": 1, "scope": "game"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": 5, "value": 1, "scope": "game"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "", "value": 1, "scope": "game"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "a", "scope": "game"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "a", "value": null, "scope": "game"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "a", "value": [1], "scope": "game"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "a", "value": {"b": 1}, "scope": "game"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "k".repeat(300), "value": 1, "scope": "game"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "a", "value": "v".repeat(300), "scope": "game"}),
			OverlayLineError::BadField,
		),
		// scope
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "a", "value": 1}),
			OverlayLineError::BadScope,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "a", "value": 1, "scope": "global"}),
			OverlayLineError::BadScope,
		),
		(
			json!({"token": TOKEN, "event": "overlay.setting_changed", "key": "a", "value": 1, "scope": true}),
			OverlayLineError::BadScope,
		),
		// capabilities
		(
			json!({"token": TOKEN, "event": "overlay.capabilities", "unsupported": []}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.capabilities", "unsupported": {"a": 5}}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.capabilities", "unsupported": {"a": [5]}}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.capabilities", "live": "x"}),
			OverlayLineError::BadField,
		),
		(
			json!({"token": TOKEN, "event": "overlay.capabilities", "live": [1]}),
			OverlayLineError::BadField,
		),
	];
	for (body, why) in cases {
		assert_eq!(parse(&line(&body)), Err(why), "{body}");
	}
	let many: Vec<String> = (0..65).map(|i| format!("k{i}")).collect();
	let body = json!({"token": TOKEN, "event": "overlay.capabilities", "live": many});
	assert_eq!(parse(&line(&body)), Err(OverlayLineError::BadField));
}

#[test]
fn overlay_parse_extra_fields_are_ignored() {
	let mut body = changed();
	body["future"] = json!({"anything": [1, 2, 3]});
	assert!(parse(&line(&body)).is_ok());
}

proptest! {
	#[test]
	fn overlay_parse_property_random_bytes_are_never_an_event(
		bytes in proptest::collection::vec(any::<u8>(), 0..600),
		stderr in any::<bool>(),
	) {
		let text = String::from_utf8_lossy(&bytes).into_owned();
		let stream = if stderr { LogStream::Stderr } else { LogStream::Stdout };
		prop_assert!(parse_overlay_line(stream, &text, &token()).is_err());
		let prefixed = format!("{LINE_PREFIX} {text}");
		prop_assert!(parse_overlay_line(stream, &prefixed, &token()).is_err());
	}

	#[test]
	fn overlay_parse_property_a_mutated_valid_line_never_panics(
		keep in 0usize..200,
		insert in ".{0,12}",
		at in 0usize..200,
	) {
		let valid = line(&changed());
		let mut chars: Vec<char> = valid.chars().collect();
		let at = at.min(chars.len());
		for (offset, c) in insert.chars().enumerate() {
			chars.insert(at + offset, c);
		}
		let kept = chars.len() - (chars.len().saturating_sub(keep)) / 2;
		let text: String = chars.into_iter().take(kept).collect();
		let result = parse(&text);
		if text == valid {
			prop_assert!(result.is_ok());
		}
	}
}
