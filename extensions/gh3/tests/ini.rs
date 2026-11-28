//! The `song.ini` reader (TASK-414). Every input is built here; nothing is a real song.

use proptest::prelude::*;
use reforge_gh3::limits::{INI_MAX_BYTES, INI_MAX_LINE_BYTES, INI_MAX_LINES};
use reforge_gh3::{GhCode, GhError, PackRejection, Reason, SongMeta, parse_song_ini};

const SENTINEL: &str = "SENTINEL-TEXT-42";

fn ok(text: &str) -> SongMeta {
	parse_song_ini(text.as_bytes()).expect("accepted")
}

fn err(bytes: &[u8]) -> PackRejection {
	parse_song_ini(bytes).expect_err("refused")
}

fn reason(text: &str) -> Reason {
	err(text.as_bytes()).reason
}

#[test]
fn a_synthetic_ini_yields_the_expected_meta() {
	let meta = ok(
		"[song]\nname = Test Tune\nartist = Nobody\nalbum = Fixture\ngenre = Test\nyear = 2001\ncharter = Me\nsong_length = 12345\ndelay = -250\nicon = x\n",
	);
	assert_eq!(
		meta,
		SongMeta {
			name: "Test Tune".into(),
			artist: Some("Nobody".into()),
			album: Some("Fixture".into()),
			genre: Some("Test".into()),
			year: Some("2001".into()),
			charter: Some("Me".into()),
			length_ms: Some(12345),
			delay_ms: Some(-250),
			ignored: 1,
		}
	);
}

#[test]
fn headers_and_keys_are_case_insensitive_and_comments_are_skipped() {
	let meta =
		ok("; comment\r\n# other\r\n[Song]\r\nNAME=A\r\nFrets = B\r\n\r\n[Other]\r\nx = 1\r\n");
	assert_eq!(meta.name, "A");
	assert_eq!(meta.charter.as_deref(), Some("B"));
	assert_eq!(meta.ignored, 1);
}

#[test]
fn a_field_naming_a_path_is_kept_as_text_never_resolved() {
	let meta = ok("[song]\nname = ../x\nartist = C:\\x\n");
	assert_eq!(meta.name, "../x");
	assert_eq!(meta.artist.as_deref(), Some("C:\\x"));
}

#[test]
fn size_line_and_length_caps() {
	let mut big = b"[song]\nname = a\n".to_vec();
	while big.len() + 1000 < INI_MAX_BYTES {
		big.extend_from_slice(&[b';'; 999]);
		big.push(b'\n');
	}
	big.resize(INI_MAX_BYTES, b';');
	assert!(parse_song_ini(&big).is_ok(), "exactly at the cap");
	big.push(b' ');
	assert_eq!(err(&big).reason, Reason::TooLarge);

	let mut lines = String::from("[song]\nname = a\n");
	while lines.lines().count() < INI_MAX_LINES {
		lines.push_str("; c\n");
	}
	assert!(parse_song_ini(lines.as_bytes()).is_ok());
	lines.push_str("; c\n");
	let rejection = err(lines.as_bytes());
	assert_eq!(rejection.reason, Reason::TooManyLines);
	assert_eq!(rejection.line, Some(INI_MAX_LINES + 1));

	let long = format!("[song]\nname = {}\n", "a".repeat(INI_MAX_LINE_BYTES));
	assert_eq!(err(long.as_bytes()).reason, Reason::LineTooLong);
	let edge = format!(
		"[song]\n;{}\nname = a\n",
		"a".repeat(INI_MAX_LINE_BYTES - 1)
	);
	assert!(
		parse_song_ini(edge.as_bytes()).is_ok(),
		"1,024 bytes is allowed"
	);
}

#[test]
fn text_rule_and_name_cap() {
	assert_eq!(reason("[song]\nname = a\u{7}b\n"), Reason::BadText);
	assert_eq!(reason("[song]\nname = a\u{202E}b\n"), Reason::BadText);
	assert_eq!(reason("[song]\nname = a\u{2028}b\n"), Reason::BadText);
	assert_eq!(reason("[song]\nname = a\tb\n"), Reason::BadText);
	assert!(parse_song_ini(format!("[song]\nname = {}\n", "a".repeat(128)).as_bytes()).is_ok());
	assert_eq!(
		reason(&format!("[song]\nname = {}\n", "a".repeat(129))),
		Reason::TextTooLong
	);
}

#[test]
fn structure_rules() {
	assert_eq!(
		reason("[song]\nname = a\n[SONG]\nname = b\n"),
		Reason::DuplicateSection
	);
	assert_eq!(
		reason("[a]\n[A]\n[song]\nname = a\n"),
		Reason::DuplicateSection
	);
	assert_eq!(reason("[song]\nname = a\nname = b\n"), Reason::DuplicateKey);
	assert_eq!(
		reason("[song]\ncharter = a\nfrets = b\nname = c\n"),
		Reason::DuplicateKey
	);
	assert_eq!(
		reason("[song]\nname = a\nx = 1\nX = 2\n"),
		Reason::DuplicateKey
	);
	assert_eq!(reason("name = a\n"), Reason::KeyOutsideSection);
	assert_eq!(reason("[song]\nname\n"), Reason::BadLine);
	assert_eq!(reason("[song\nname = a\n"), Reason::BadSectionHeader);
	assert_eq!(reason("[]\n"), Reason::BadSectionHeader);
	assert_eq!(reason("[song]\nna/me = a\n"), Reason::BadKey);
	assert_eq!(reason("[song]\n = a\n"), Reason::BadKey);
	assert_eq!(reason("[song]\nartist = a\n"), Reason::MissingName);
	assert_eq!(reason("[song]\nname =\n"), Reason::MissingName);
	assert_eq!(reason(""), Reason::MissingName);
}

#[test]
fn numbers_are_plain_decimal_integers_in_range() {
	for bad in ["1.5", "1e3", "0x10", "+5", "", "12345678901", "--1", "1 2"] {
		assert_eq!(
			reason(&format!("[song]\nname = a\ndelay = {bad}\n")),
			Reason::BadNumber,
			"delay {bad:?}"
		);
	}
	assert_eq!(
		reason("[song]\nname = a\ndelay = 60001\n"),
		Reason::NumberOutOfRange
	);
	assert_eq!(
		reason("[song]\nname = a\ndelay = -60001\n"),
		Reason::NumberOutOfRange
	);
	assert_eq!(
		reason("[song]\nname = a\nsong_length = 86400001\n"),
		Reason::NumberOutOfRange
	);
	assert_eq!(
		reason("[song]\nname = a\nsong_length = -1\n"),
		Reason::BadNumber
	);
	assert_eq!(
		ok("[song]\nname = a\ndelay = 60000\nsong_length = 86400000\n").delay_ms,
		Some(60000)
	);
	assert_eq!(
		ok("[song]\nname = a\ndelay = -60000\n").delay_ms,
		Some(-60000)
	);
	assert_eq!(ok("[song]\nname = a\ndelay = 0010\n").delay_ms, Some(10));
}

#[test]
fn encoding_rules() {
	let body = b"[song]\nname = a\n";
	let mut with_bom = vec![0xEF, 0xBB, 0xBF];
	with_bom.extend_from_slice(body);
	assert_eq!(parse_song_ini(&with_bom).expect("one BOM").name, "a");
	let mut twice = vec![0xEF, 0xBB, 0xBF];
	twice.extend_from_slice(&with_bom);
	assert_eq!(err(&twice).reason, Reason::SecondBom);

	let mut utf16 = vec![0xFF, 0xFE];
	utf16.extend(body.iter().flat_map(|b| [*b, 0]));
	assert_eq!(err(&utf16).reason, Reason::Utf16Bom);
	let mut utf16be = vec![0xFE, 0xFF];
	utf16be.extend(body.iter().flat_map(|b| [0, *b]));
	assert_eq!(err(&utf16be).reason, Reason::Utf16Bom);
	assert_eq!(
		err(&[0xFF, 0xFE, 0, 0, b'a', 0, 0, 0]).reason,
		Reason::Utf32Bom
	);
	assert_eq!(
		err(&[0, 0, 0xFE, 0xFF, 0, 0, 0, b'a']).reason,
		Reason::Utf32Bom
	);
	assert_eq!(err(b"[song]\nname = a\0b\n").reason, Reason::NulByte);
	assert_eq!(
		err(b"[song]\nname = \xC3\x28\n").reason,
		Reason::InvalidUtf8
	);
}

#[test]
fn messages_never_carry_input_text() {
	let inputs = [
		format!("[song]\nname = {SENTINEL}\u{7}\n"),
		format!("[song]\nname = a\nname = {SENTINEL}\n"),
		format!("[song]\nname = a\ndelay = {SENTINEL}\n"),
		format!("[{SENTINEL}\n"),
		format!("[song]\n{SENTINEL}\n"),
		format!("[song]\nname = a\n[{SENTINEL}]\n[{SENTINEL}]\n"),
		format!("[song]\nname = {}\n", SENTINEL.repeat(40)),
	];
	for input in inputs {
		let rejection = err(input.as_bytes());
		let ge: GhError = rejection.into();
		assert_eq!(ge.code, GhCode::PackRejected);
		assert!(rejection.to_string().contains("song.ini"));
		for text in [
			rejection.to_string(),
			ge.to_string(),
			format!("{rejection:?}"),
		] {
			assert!(!text.contains("SENTINEL"), "{text}");
		}
	}
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(512))]

	#[test]
	fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
		let _ = parse_song_ini(&bytes);
	}

	#[test]
	fn random_ini_shaped_text_never_panics(
		lines in proptest::collection::vec("[ -~\u{80}-\u{2FF}]{0,40}", 0..60),
		bom in any::<bool>(),
	) {
		let mut bytes = if bom { vec![0xEF, 0xBB, 0xBF] } else { Vec::new() };
		bytes.extend_from_slice(format!("[song]\nname = x\n{}", lines.join("\n")).as_bytes());
		let _ = parse_song_ini(&bytes);
	}

	#[test]
	fn oversized_input_is_always_refused(extra in 1usize..2048) {
		let bytes = vec![b'a'; INI_MAX_BYTES + extra];
		prop_assert_eq!(err(&bytes).reason, Reason::TooLarge);
	}
}
