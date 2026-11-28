//! User-supplied patch files per game: storage, validation, status, the enabled set and the
//! lookup rules (EPIC-011). Patch bytes are opaque text: nothing here interprets them.

#![allow(
	dead_code,
	reason = "items are consumed by later tasks of EPIC-011 and by the public re-exports"
)]

mod index;
mod limits;
mod name;
mod source;
mod validate;

use std::fmt;

pub use limits::{
	MAX_CANDIDATES, MAX_INDEX_BYTES, MAX_LINE_BYTES, MAX_LOOKUP_BYTES, MAX_PATCH_BYTES,
	MAX_PATCH_LINES, MAX_PATCHES_PER_GAME, MAX_STORED_BYTES,
};
pub use name::validate_patch_name;
pub use validate::{validate_patch_bytes, validate_patch_text};

/// Why a patch file, name or text was refused. A closed set: no variant carries content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RejectReason {
	/// The name is shorter than 7 or longer than 96 bytes.
	NameLength,
	/// The name has a character outside `[A-Za-z0-9._-]` or does not start alphanumeric.
	NameCharacter,
	/// The name contains `..`.
	NameDots,
	/// The name does not end in exactly `.pnach`.
	NameExtension,
	/// The part of the name before the first dot is a Windows device name.
	NameDevice,
	/// The file is empty or holds only blank lines.
	Empty,
	/// The file is larger than 1 048 576 bytes.
	TooLarge,
	/// The file has more than 20 000 lines.
	TooManyLines,
	/// A line is longer than 2 048 bytes.
	LineTooLong,
	/// The bytes are not UTF-8.
	NotUtf8,
	/// A NUL byte.
	NulByte,
	/// A control character other than tab, line feed and a carriage return before a line feed.
	ControlCharacter,
	/// A bidirectional control character (U+202A to U+202E, U+2066 to U+2069, U+200E, U+200F, U+061C).
	BidiControl,
	/// A line or paragraph separator (U+2028, U+2029) or a line break inside a text field.
	LineBreak,
	/// A text field longer than its cap.
	TextTooLong,
}

impl RejectReason {
	/// A fixed sentence that names no content.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::NameLength => "the name must be 7 to 96 bytes long",
			Self::NameCharacter => {
				"the name may use only letters, digits, dot, underscore and hyphen, and must start with a letter or digit"
			}
			Self::NameDots => "the name must not contain two dots in a row",
			Self::NameExtension => "the name must end in .pnach",
			Self::NameDevice => "the name must not be a Windows device name",
			Self::Empty => "the file is empty or has only blank lines",
			Self::TooLarge => "the file is larger than 1048576 bytes",
			Self::TooManyLines => "the file has more than 20000 lines",
			Self::LineTooLong => "a line is longer than 2048 bytes",
			Self::NotUtf8 => "the file is not valid UTF-8 text",
			Self::NulByte => "the file contains a NUL byte",
			Self::ControlCharacter => "the file contains a control character",
			Self::BidiControl => "the text contains a bidirectional control character",
			Self::LineBreak => "the text contains a line or paragraph separator",
			Self::TextTooLong => "the text is longer than its limit",
		}
	}
}

/// A refusal with the 1-based line where it was found, when it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatchRejection {
	pub line: Option<u32>,
	pub reason: RejectReason,
}

impl PatchRejection {
	pub(crate) fn new(reason: RejectReason) -> Self {
		Self { line: None, reason }
	}

	pub(crate) fn at(line: u32, reason: RejectReason) -> Self {
		Self {
			line: Some(line),
			reason,
		}
	}
}

impl fmt::Display for PatchRejection {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self.line {
			Some(line) => write!(f, "line {line}: {}", self.reason.as_str()),
			None => f.write_str(self.reason.as_str()),
		}
	}
}

impl std::error::Error for PatchRejection {}
