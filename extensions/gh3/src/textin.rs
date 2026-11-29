//! Shared rules of the two text readers: encoding, byte order marks, line caps, plain
//! decimal numbers and the text-field rule (EPIC-020 D-7, D-8).

use reforgeon_core::{RejectReason, validate_patch_text};

use crate::error::{PackRejection, Reason, RejectFile};
use crate::limits::MAX_NUMBER_DIGITS;

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Caps of one reader.
#[derive(Clone, Copy)]
pub struct TextCaps {
	pub file: RejectFile,
	pub max_bytes: usize,
	pub max_lines: usize,
	pub max_line_bytes: usize,
}

/// Checks the size and the encoding of `bytes` and splits it into lines.
///
/// The size cap comes first, so nothing is scanned or allocated beyond it. At most one
/// UTF-8 byte order mark is stripped. A trailing CR of a line is dropped; a final line break
/// does not make an extra line.
///
/// # Errors
/// A [`PackRejection`] naming the first offence.
pub fn split_lines(bytes: &[u8], caps: TextCaps) -> Result<Vec<&str>, PackRejection> {
	let file = caps.file;
	let fail = |reason| PackRejection::new(file, reason);
	if bytes.len() > caps.max_bytes {
		return Err(fail(Reason::TooLarge));
	}
	if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) || bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF])
	{
		return Err(fail(Reason::Utf32Bom));
	}
	if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
		return Err(fail(Reason::Utf16Bom));
	}
	let body = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
	if body.starts_with(UTF8_BOM) {
		return Err(fail(Reason::SecondBom));
	}
	if body.contains(&0) {
		return Err(fail(Reason::NulByte));
	}
	let text = std::str::from_utf8(body).map_err(|_| fail(Reason::InvalidUtf8))?;

	let mut lines = Vec::new();
	let mut pieces = text.split('\n').peekable();
	while let Some(piece) = pieces.next() {
		if pieces.peek().is_none() && piece.is_empty() {
			break;
		}
		let number = lines.len() + 1;
		if number > caps.max_lines {
			return Err(PackRejection::at(file, Reason::TooManyLines, number));
		}
		let line = piece.strip_suffix('\r').unwrap_or(piece);
		if line.len() > caps.max_line_bytes {
			return Err(PackRejection::at(file, Reason::LineTooLong, number));
		}
		lines.push(line);
	}
	Ok(lines)
}

/// The text-field rule: the core's shared rule, with its reasons mapped to ours.
///
/// # Errors
/// [`Reason::TextTooLong`] or [`Reason::BadText`].
pub fn check_text(value: &str, max_chars: usize) -> Result<(), Reason> {
	validate_patch_text(value, max_chars).map_err(|rejection| match rejection.reason {
		RejectReason::TextTooLong => Reason::TextTooLong,
		_ => Reason::BadText,
	})
}

/// A plain decimal integer: ASCII digits only, at most ten of them.
///
/// # Errors
/// [`Reason::BadNumber`] for anything else (a sign, a float, an exponent, a blank).
pub fn parse_digits(text: &str) -> Result<u64, Reason> {
	if text.is_empty()
		|| text.len() > MAX_NUMBER_DIGITS
		|| !text.bytes().all(|b| b.is_ascii_digit())
	{
		return Err(Reason::BadNumber);
	}
	text.parse::<u64>().map_err(|_| Reason::BadNumber)
}

/// A plain unsigned decimal integer within `min..=max`.
///
/// # Errors
/// [`Reason::BadNumber`] or [`Reason::NumberOutOfRange`].
pub fn parse_u32_in(text: &str, min: u32, max: u32) -> Result<u32, Reason> {
	let value = parse_digits(text)?;
	u32::try_from(value)
		.ok()
		.filter(|v| (min..=max).contains(v))
		.ok_or(Reason::NumberOutOfRange)
}

/// A plain decimal integer with an optional leading minus, within `min..=max`.
///
/// # Errors
/// [`Reason::BadNumber`] or [`Reason::NumberOutOfRange`].
pub fn parse_i32_in(text: &str, min: i32, max: i32) -> Result<i32, Reason> {
	let (negative, digits) = match text.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, text),
	};
	let magnitude = i64::try_from(parse_digits(digits)?).map_err(|_| Reason::BadNumber)?;
	let value = if negative { -magnitude } else { magnitude };
	i32::try_from(value)
		.ok()
		.filter(|v| (min..=max).contains(v))
		.ok_or(Reason::NumberOutOfRange)
}
