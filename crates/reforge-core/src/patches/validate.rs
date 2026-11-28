//! Generic validation of patch bytes and of the free-text fields (EPIC-011 section 6.4).
//!
//! The patch syntax is not interpreted (B-1): the file must only be bounded plain text.

use sha2::{Digest, Sha256};

use super::{MAX_LINE_BYTES, MAX_PATCH_BYTES, MAX_PATCH_LINES, PatchRejection, RejectReason};

const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Checks that `bytes` is a bounded plain-text patch file: at most 1 048 576 bytes, UTF-8
/// (one leading byte-order mark allowed), no NUL, no control character except tab, line feed
/// and a carriage return directly before a line feed, no bidirectional control, at most 20 000
/// lines of at most 2 048 bytes, and not blank. The refusal carries the 1-based line.
///
/// # Errors
/// A [`PatchRejection`] with the first rule broken. It never contains file content.
pub fn validate_patch_bytes(bytes: &[u8]) -> Result<(), PatchRejection> {
	if bytes.len() as u64 > MAX_PATCH_BYTES {
		return Err(PatchRejection::new(RejectReason::TooLarge));
	}
	let body = bytes.strip_prefix(&BOM).unwrap_or(bytes);
	let text = std::str::from_utf8(body).map_err(|e| {
		let valid = body.get(..e.valid_up_to()).unwrap_or_default();
		let line = valid.split(|&b| b == b'\n').count();
		PatchRejection::at(line_number(line), RejectReason::NotUtf8)
	})?;

	let mut line: u32 = 1;
	let mut line_bytes: usize = 0;
	let mut visible = false;
	let mut chars = text.chars().peekable();
	while let Some(ch) = chars.next() {
		if line > MAX_PATCH_LINES {
			return Err(PatchRejection::at(line, RejectReason::TooManyLines));
		}
		match ch {
			'\n' => {
				line += 1;
				line_bytes = 0;
				continue;
			}
			'\r' if chars.peek() == Some(&'\n') => continue,
			' ' | '\t' => {}
			'\0' => return Err(PatchRejection::at(line, RejectReason::NulByte)),
			c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
				return Err(PatchRejection::at(line, RejectReason::ControlCharacter));
			}
			c if is_bidi_control(c) => {
				return Err(PatchRejection::at(line, RejectReason::BidiControl));
			}
			_ => visible = true,
		}
		line_bytes += ch.len_utf8();
		if line_bytes > MAX_LINE_BYTES {
			return Err(PatchRejection::at(line, RejectReason::LineTooLong));
		}
	}
	if visible {
		Ok(())
	} else {
		Err(PatchRejection::new(RejectReason::Empty))
	}
}

/// Checks a description or an author: at most `max_chars` characters, no control character,
/// no line break (CR, LF, U+0085, U+2028, U+2029) and no bidirectional control.
///
/// # Errors
/// A [`PatchRejection`] without a line.
pub fn validate_patch_text(text: &str, max_chars: usize) -> Result<(), PatchRejection> {
	if text.chars().count() > max_chars {
		return Err(PatchRejection::new(RejectReason::TextTooLong));
	}
	for c in text.chars() {
		if matches!(c, '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}') {
			return Err(PatchRejection::new(RejectReason::LineBreak));
		}
		if c.is_control() {
			return Err(PatchRejection::new(RejectReason::ControlCharacter));
		}
		if is_bidi_control(c) {
			return Err(PatchRejection::new(RejectReason::BidiControl));
		}
	}
	Ok(())
}

/// Lower-case hexadecimal SHA-256 of `bytes`.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
	hex_lower(&Sha256::digest(bytes))
}

/// Lower-case hexadecimal text of `bytes`.
pub(crate) fn hex_lower(bytes: &[u8]) -> String {
	let mut out = String::with_capacity(bytes.len() * 2);
	for byte in bytes {
		out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
		out.push(char::from_digit(u32::from(byte & 0xF), 16).unwrap_or('0'));
	}
	out
}

fn is_bidi_control(c: char) -> bool {
	matches!(
		c,
		'\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
	)
}

fn line_number(n: usize) -> u32 {
	u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn line_of(bytes: &[u8]) -> Option<u32> {
		validate_patch_bytes(bytes).err().and_then(|r| r.line)
	}

	fn reason_of(bytes: &[u8]) -> Option<RejectReason> {
		validate_patch_bytes(bytes).err().map(|r| r.reason)
	}

	#[test]
	fn plain_text_with_either_line_ending_is_accepted() {
		assert!(validate_patch_bytes(b"synthetic-line-1\nsynthetic-line-2\n").is_ok());
		assert!(validate_patch_bytes(b"synthetic-line-1\r\nsynthetic-line-2").is_ok());
		assert!(validate_patch_bytes(b"synthetic\tline\n").is_ok());
		assert!(validate_patch_bytes("\u{feff}synthetic\n".as_bytes()).is_ok());
		assert!(validate_patch_bytes("synthetic \u{e9}\u{4e2d}\n".as_bytes()).is_ok());
	}

	#[test]
	fn empty_and_blank_files_are_refused() {
		assert_eq!(reason_of(b""), Some(RejectReason::Empty));
		assert_eq!(reason_of(b"\n\n"), Some(RejectReason::Empty));
		assert_eq!(reason_of(b" \t\r\n \n"), Some(RejectReason::Empty));
		assert_eq!(reason_of(&BOM), Some(RejectReason::Empty));
	}

	#[test]
	fn a_nul_on_the_seventh_line_names_line_seven() {
		let mut bytes = Vec::new();
		for n in 1..=6 {
			bytes.extend_from_slice(format!("synthetic-line-{n}\n").as_bytes());
		}
		bytes.extend_from_slice(b"synthetic\0-line-7\n");
		bytes.extend_from_slice(b"synthetic-line-8\n");
		let r = validate_patch_bytes(&bytes).expect_err("refused");
		assert_eq!(r.line, Some(7));
		assert_eq!(r.reason, RejectReason::NulByte);
		assert!(!r.to_string().contains("synthetic"));
	}

	#[test]
	fn control_characters_are_refused_except_tab_and_crlf() {
		for bad in [
			&b"a\x01b\n"[..],
			b"a\x1bb\n",
			b"a\rb\n",
			b"a\r",
			b"a\x7fb\n",
			"a\u{85}b\n".as_bytes(),
			"a\u{2028}b\n".as_bytes(),
			"a\u{2029}b\n".as_bytes(),
		] {
			assert_eq!(
				reason_of(bad),
				Some(RejectReason::ControlCharacter),
				"{bad:?}"
			);
			assert_eq!(line_of(bad), Some(1));
		}
	}

	#[test]
	fn every_bidi_control_is_refused_in_content_and_in_text() {
		let bidi = [
			'\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}',
			'\u{2068}', '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}',
		];
		for c in bidi {
			let content = format!("ok\nab{c}cd\n");
			assert_eq!(
				reason_of(content.as_bytes()),
				Some(RejectReason::BidiControl)
			);
			assert_eq!(line_of(content.as_bytes()), Some(2));
			let text = format!("ab{c}cd");
			assert_eq!(
				validate_patch_text(&text, 200).map_err(|r| r.reason),
				Err(RejectReason::BidiControl)
			);
		}
	}

	#[test]
	fn text_fields_refuse_breaks_controls_and_overlong_text() {
		assert!(validate_patch_text("A plain description", 200).is_ok());
		assert!(validate_patch_text("", 200).is_ok());
		for bad in ["a\nb", "a\rb", "a\u{85}b", "a\u{2028}b", "a\u{2029}b"] {
			assert_eq!(
				validate_patch_text(bad, 200).map_err(|r| r.reason),
				Err(RejectReason::LineBreak)
			);
		}
		for bad in ["a\0b", "a\tb", "a\x1bb", "a\x7fb"] {
			assert_eq!(
				validate_patch_text(bad, 200).map_err(|r| r.reason),
				Err(RejectReason::ControlCharacter)
			);
		}
		let at_cap = "\u{e9}".repeat(100);
		assert!(validate_patch_text(&at_cap, 100).is_ok());
		assert_eq!(
			validate_patch_text(&format!("{at_cap}x"), 100).map_err(|r| r.reason),
			Err(RejectReason::TextTooLong)
		);
	}

	#[test]
	fn invalid_utf8_names_the_line() {
		assert_eq!(line_of(b"ok\nok\nb\xffd\n"), Some(3));
		assert_eq!(reason_of(b"\xff"), Some(RejectReason::NotUtf8));
		assert_eq!(reason_of(b"a\xC0\xAFb"), Some(RejectReason::NotUtf8));
	}

	#[test]
	fn a_line_of_2048_bytes_is_accepted_and_2049_refused() {
		let ok = format!("{}\n", "a".repeat(2048));
		assert!(validate_patch_bytes(ok.as_bytes()).is_ok());
		let crlf = format!("{}\r\n", "a".repeat(2048));
		assert!(validate_patch_bytes(crlf.as_bytes()).is_ok());
		let long = format!("ok\n{}\n", "a".repeat(2049));
		assert_eq!(reason_of(long.as_bytes()), Some(RejectReason::LineTooLong));
		assert_eq!(line_of(long.as_bytes()), Some(2));
		let wide = format!("{}\n", "\u{e9}".repeat(1025));
		assert_eq!(reason_of(wide.as_bytes()), Some(RejectReason::LineTooLong));
	}

	#[test]
	fn twenty_thousand_lines_are_accepted_and_one_more_refused() {
		let ok = "a\n".repeat(20_000);
		assert!(validate_patch_bytes(ok.as_bytes()).is_ok());
		let no_final = format!("{}a", "a\n".repeat(19_999));
		assert!(validate_patch_bytes(no_final.as_bytes()).is_ok());
		let over = "a\n".repeat(20_001);
		assert_eq!(reason_of(over.as_bytes()), Some(RejectReason::TooManyLines));
		assert_eq!(line_of(over.as_bytes()), Some(20_001));
		let blank_over = format!("a\n{}", "\n".repeat(20_000));
		assert_eq!(
			reason_of(blank_over.as_bytes()),
			Some(RejectReason::TooManyLines)
		);
	}

	#[test]
	fn the_size_cap_is_exactly_one_mebibyte() {
		let line = format!("{}\n", "a".repeat(2047));
		let mut bytes = line.repeat(512);
		assert_eq!(bytes.len(), 1_048_576);
		assert!(validate_patch_bytes(bytes.as_bytes()).is_ok());
		bytes.push('a');
		assert_eq!(reason_of(bytes.as_bytes()), Some(RejectReason::TooLarge));
		assert_eq!(line_of(bytes.as_bytes()), None);
	}

	#[test]
	fn the_digest_is_lower_case_hex_of_the_bytes() {
		assert_eq!(
			sha256_hex(b"abc"),
			"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
		);
		assert_eq!(sha256_hex(b"").len(), 64);
	}

	mod prop {
		use proptest::prelude::*;

		use super::*;

		proptest! {
			#[test]
			fn arbitrary_bytes_never_panic_and_a_nul_is_never_accepted(
				bytes in proptest::collection::vec(any::<u8>(), 0..4096)
			) {
				let result = validate_patch_bytes(&bytes);
				if bytes.contains(&0) {
					prop_assert!(result.is_err());
				}
			}

			#[test]
			fn arbitrary_text_never_panics(text in ".{0,300}") {
				let _ = validate_patch_text(&text, 200);
				let _ = validate_patch_bytes(text.as_bytes());
			}
		}
	}
}
