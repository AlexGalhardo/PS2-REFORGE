//! User-supplied patch files per game: storage, validation, status, the enabled set and the
//! lookup rules (EPIC-011). Patch bytes are opaque text: nothing here interprets them.

#![warn(missing_docs)]

mod export;
mod index;
mod limits;
mod lookup;
mod name;
mod set;
mod source;
mod status;
mod store;
#[cfg(test)]
mod testkit;
mod validate;

use std::fmt;

use serde::Serialize;

use crate::core::Services;

pub use limits::{
	MAX_CANDIDATES, MAX_INDEX_BYTES, MAX_LINE_BYTES, MAX_LOOKUP_BYTES, MAX_PATCH_BYTES,
	MAX_PATCH_LINES, MAX_PATCHES_PER_GAME, MAX_STORED_BYTES,
};
pub use lookup::{
	Candidate, LookupDisclosure, LookupLimits, LookupOutcome, LookupRequest, PatchProvider,
	ProviderError, RejectedCandidate,
};
pub use name::validate_patch_name;
pub(crate) use validate::hex_lower;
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
	/// 1-based line of the first offence, when it has one.
	pub line: Option<u32>,
	/// The rule that was broken.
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

/// Where a patch stands against its file and the game (EPIC-011 section 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PatchStatus {
	/// The file matches its record and the record belongs to this game and disc version.
	Ok,
	/// The record was made for another game or another disc version.
	Incompatible,
	/// The file's size or SHA-256 differs from the record.
	Changed,
	/// The file is absent.
	Missing,
}

impl PatchStatus {
	/// `ok`, `incompatible`, `changed` or `missing`.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Ok => "ok",
			Self::Incompatible => "incompatible",
			Self::Changed => "changed",
			Self::Missing => "missing",
		}
	}
}

/// The optional text fields of a patch being added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewPatch {
	/// At most 200 characters of plain text.
	pub description: String,
	/// At most 100 characters of plain text.
	pub author: String,
}

/// One stored patch as shown to a caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PatchView {
	/// File name.
	pub name: String,
	/// Status against the file and the game.
	pub status: PatchStatus,
	/// Whether the patch is enabled.
	pub enabled: bool,
	/// Size of the stored file in bytes.
	pub size_bytes: u64,
	/// Lower-case hexadecimal SHA-256.
	pub sha256: String,
	/// Plain-text description.
	pub description: String,
	/// Plain-text author.
	pub author: String,
	/// `user`, or `lookup:<provider-id>`.
	pub origin: String,
	/// Eight hexadecimal digits from a `_<crc>` file-name suffix; informational only.
	pub declared_crc: Option<String>,
	/// `disc_version` of the game's identity when the patch was added.
	pub disc_version: Option<String>,
	/// RFC 3339 UTC time the patch was added.
	pub added_at: String,
}

/// The patch operations of one opened data directory, from [`crate::Core::patches`].
pub struct PatchesApi<'a> {
	pub(crate) services: &'a Services,
}

/// A game's patches and what its patch directory holds besides them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PatchListing {
	/// The game the listing belongs to.
	pub game_id: String,
	/// The registered patches in apply order.
	pub patches: Vec<PatchView>,
	/// Valid-named files in the patch directory that no record accounts for.
	pub unregistered: Vec<String>,
	/// Other entries (the index and its backups, temporary files, invalid names): counted,
	/// never named.
	pub ignored: u32,
	/// Hash of the enabled `ok` patches in order; none when the set is empty.
	pub patch_set_sha256: Option<String>,
}

/// One enabled patch file: where it is and the SHA-256 verified when the set was built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnabledFile {
	/// Absolute path inside the data directory.
	pub path: std::path::PathBuf,
	/// Lower-case hexadecimal SHA-256.
	pub sha256: String,
}

/// The ordered enabled `ok` patches of a game, as the adapter shall receive them.
///
/// A snapshot: a file can change after the set is returned, so the consumer shall revalidate
/// each hash or stage a copy before use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnabledSet {
	/// The enabled `ok` patches in order.
	pub files: Vec<EnabledFile>,
	/// `patch_set_sha256`; none for an empty set, like the `null` of SDD-030.
	pub sha256: Option<String>,
}
