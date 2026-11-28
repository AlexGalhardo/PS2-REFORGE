//! User-supplied patch files per game: storage, validation, status, the enabled set and the
//! lookup rules (EPIC-011). Patch bytes are opaque text: nothing here interprets them.

#![allow(
	dead_code,
	reason = "items are consumed by later tasks of EPIC-011 and by the public re-exports"
)]

mod limits;
mod name;

use std::fmt;

pub use limits::{
	MAX_CANDIDATES, MAX_INDEX_BYTES, MAX_LINE_BYTES, MAX_LOOKUP_BYTES, MAX_PATCH_BYTES,
	MAX_PATCH_LINES, MAX_PATCHES_PER_GAME, MAX_STORED_BYTES,
};
pub use name::validate_patch_name;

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
