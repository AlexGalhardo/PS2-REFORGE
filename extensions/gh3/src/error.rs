//! The extension's error table (`RF-GH-001` to `RF-GH-007`, EPIC-020 D-13).
//!
//! Messages are fixed text. A detail never repeats text taken from a pack, a chart or a
//! stored file; it names a file kind, a limit or a line number at most.

use std::fmt;

/// A registered extension error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GhCode {
	/// `RF-GH-001`: the game is not on the supported list.
	UnsupportedGame,
	/// `RF-GH-002`: the extension is blocked below the required level.
	Blocked,
	/// `RF-GH-003`: a pack or song was rejected by validation.
	PackRejected,
	/// `RF-GH-004`: a song was not found, or is already in the library.
	SongState,
	/// `RF-GH-005`: the rights notice has not been acknowledged.
	NoticeNotAccepted,
	/// `RF-GH-006`: no verified target format is available.
	NoTargetFormat,
	/// `RF-GH-007`: an invalid value.
	InvalidValue,
}

impl GhCode {
	/// Every code, in registry order.
	pub const ALL: [GhCode; 7] = [
		GhCode::UnsupportedGame,
		GhCode::Blocked,
		GhCode::PackRejected,
		GhCode::SongState,
		GhCode::NoticeNotAccepted,
		GhCode::NoTargetFormat,
		GhCode::InvalidValue,
	];

	/// The registered text, such as `RF-GH-001`.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			GhCode::UnsupportedGame => "RF-GH-001",
			GhCode::Blocked => "RF-GH-002",
			GhCode::PackRejected => "RF-GH-003",
			GhCode::SongState => "RF-GH-004",
			GhCode::NoticeNotAccepted => "RF-GH-005",
			GhCode::NoTargetFormat => "RF-GH-006",
			GhCode::InvalidValue => "RF-GH-007",
		}
	}

	/// Process exit code: 1 for `RF-GH-001` to `RF-GH-006`, 2 for `RF-GH-007` (D-13).
	#[must_use]
	pub fn exit_code(self) -> i32 {
		match self {
			GhCode::InvalidValue => 2,
			_ => 1,
		}
	}

	/// Fixed one-line message.
	#[must_use]
	pub fn message(self) -> &'static str {
		match self {
			GhCode::UnsupportedGame => "this extension does not support the game",
			GhCode::Blocked => "the extension is blocked for this game",
			GhCode::PackRejected => "the song pack was rejected by validation",
			GhCode::SongState => "the song was not found or is already in the library",
			GhCode::NoticeNotAccepted => "the rights notice has not been acknowledged",
			GhCode::NoTargetFormat => "no verified target format is available yet",
			GhCode::InvalidValue => "the value is not valid",
		}
	}

	/// Fixed next step for the user.
	#[must_use]
	pub fn hint(self) -> &'static str {
		match self {
			GhCode::UnsupportedGame => "use the game id SLUS-21672",
			GhCode::Blocked => "the game needs a compatibility report at level C6 or higher",
			GhCode::PackRejected => "fix the pack and add it again; nothing was imported from it",
			GhCode::SongState => "run `songs list` to see the song ids",
			GhCode::NoticeNotAccepted => "run `notice show`, then `notice accept`",
			GhCode::NoTargetFormat => "converting songs needs a verified target format",
			GhCode::InvalidValue => "check the value against the command help",
		}
	}
}

impl fmt::Display for GhCode {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(self.as_str())
	}
}

/// An error of the extension: a registered code and a bounded detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GhError {
	pub code: GhCode,
	/// Fixed reason text; never input text.
	pub detail: String,
}

impl GhError {
	/// An error with a detail.
	#[must_use]
	pub fn new(code: GhCode, detail: impl Into<String>) -> Self {
		Self {
			code,
			detail: detail.into(),
		}
	}
}

impl fmt::Display for GhError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{}: {}", self.code, self.code.message())?;
		if !self.detail.is_empty() {
			write!(f, " ({})", self.detail)?;
		}
		Ok(())
	}
}

impl std::error::Error for GhError {}

/// Which input a [`PackRejection`] is about. The names are fixed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectFile {
	SongIni,
	Chart,
	/// The pack folder as a whole (its layout, names, sizes and file kinds).
	Pack,
}

impl RejectFile {
	/// Fixed name used in messages.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			RejectFile::SongIni => "song.ini",
			RejectFile::Chart => "chart",
			RejectFile::Pack => "pack",
		}
	}
}

/// The rule a pack file broke. Each reason is fixed text; none carries input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
	TooLarge,
	TooManyLines,
	LineTooLong,
	Utf16Bom,
	Utf32Bom,
	SecondBom,
	InvalidUtf8,
	NulByte,
	BadLine,
	BadSectionHeader,
	DuplicateSection,
	DuplicateKey,
	BadKey,
	KeyOutsideSection,
	TextTooLong,
	BadText,
	BadNumber,
	NumberOutOfRange,
	MissingName,
	MissingResolution,
	MissingBrace,
	Unterminated,
	TextOutsideSection,
	BadEntry,
	BadTick,
	BadLane,
	TickOverflow,
	TooManyEvents,
	TooManyNotes,
	/// The pack folder path was refused by the core screening.
	FolderRefused,
	/// The pack path is not a plain folder.
	NotAFolder,
	/// A link, junction or other reparse point.
	Link,
	/// A device, pipe, socket or other special file.
	SpecialFile,
	/// A file or folder name that is not allowed.
	BadName,
	/// Two names that differ only by letter case.
	NameCollision,
	/// More entries than a pack may hold.
	TooManyEntries,
	/// A folder nested deeper than allowed.
	TooDeep,
	/// A file whose extension is not on the allow-list.
	BadExtension,
	/// A file without the signature of its kind.
	BadSignature,
	/// An audio file larger than allowed.
	AudioTooLarge,
	/// A pack larger than allowed in total.
	PackTooLarge,
	/// No `song.ini`.
	MissingIni,
	/// More than one `song.ini`.
	TooManyInis,
	/// No chart.
	MissingChart,
	/// More than one chart.
	TooManyCharts,
	/// A file differs from what was seen when the pack was listed.
	Changed,
	/// A file or folder could not be read.
	ReadFailed,
	/// The check was cancelled; this is not a rejection of the song.
	Cancelled,
}

impl Reason {
	/// Fixed reason text.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Reason::TooLarge => "the file is larger than the allowed size",
			Reason::TooManyLines => "the file has more lines than allowed",
			Reason::LineTooLong => "a line is longer than allowed",
			Reason::Utf16Bom => "the file is UTF-16; only UTF-8 is accepted",
			Reason::Utf32Bom => "the file is UTF-32; only UTF-8 is accepted",
			Reason::SecondBom => "the file starts with more than one byte order mark",
			Reason::InvalidUtf8 => "the file is not valid UTF-8",
			Reason::NulByte => "the file contains a NUL byte",
			Reason::BadLine => "the line is not valid here",
			Reason::BadSectionHeader => "the section header is not valid",
			Reason::DuplicateSection => "a section appears twice",
			Reason::DuplicateKey => "a key appears twice in its section",
			Reason::BadKey => "the key is not valid",
			Reason::KeyOutsideSection => "a key appears before any section",
			Reason::TextTooLong => "a text value is longer than allowed",
			Reason::BadText => "a text value has a control, line-break or bidirectional character",
			Reason::BadNumber => "a number is not a plain decimal integer",
			Reason::NumberOutOfRange => "a number is outside the allowed range",
			Reason::MissingName => "the song name is missing",
			Reason::MissingResolution => "the resolution is missing",
			Reason::MissingBrace => "a section does not open with a brace",
			Reason::Unterminated => "a section is not closed",
			Reason::TextOutsideSection => "text appears outside any section",
			Reason::BadEntry => "an entry is not valid",
			Reason::BadTick => "a tick is not valid",
			Reason::BadLane => "a note lane is not valid",
			Reason::TickOverflow => "a tick plus a length does not fit the allowed range",
			Reason::TooManyEvents => "there are more tempo or section events than allowed",
			Reason::TooManyNotes => "a track has more notes than allowed",
			Reason::FolderRefused => "the folder path is not allowed",
			Reason::NotAFolder => "the pack path is not a plain folder",
			Reason::Link => "a link, junction or other reparse point is not allowed",
			Reason::SpecialFile => "a device, pipe or other special file is not allowed",
			Reason::BadName => "a file or folder name is not allowed",
			Reason::NameCollision => "two names differ only by letter case",
			Reason::TooManyEntries => "the pack has more files and folders than allowed",
			Reason::TooDeep => "a folder is nested deeper than allowed",
			Reason::BadExtension => "a file has an extension that is not allowed",
			Reason::BadSignature => "a file does not carry the signature of its kind",
			Reason::AudioTooLarge => "an audio file is larger than allowed",
			Reason::PackTooLarge => "the pack is larger than allowed",
			Reason::MissingIni => "the pack has no song.ini",
			Reason::TooManyInis => "the pack has more than one song.ini",
			Reason::MissingChart => "the pack has no chart",
			Reason::TooManyCharts => "the pack has more than one chart",
			Reason::Changed => "a file changed while the pack was being checked",
			Reason::ReadFailed => "a file or folder could not be read",
			Reason::Cancelled => "the check was cancelled",
		}
	}
}

/// A pack file refused by validation: the file, a fixed reason and the 1-based line of the
/// first offence when it has one. Never carries the offending text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackRejection {
	pub file: RejectFile,
	pub reason: Reason,
	pub line: Option<usize>,
}

impl PackRejection {
	/// A rejection without a line.
	#[must_use]
	pub fn new(file: RejectFile, reason: Reason) -> Self {
		Self {
			file,
			reason,
			line: None,
		}
	}

	/// A rejection at a 1-based line.
	#[must_use]
	pub fn at(file: RejectFile, reason: Reason, line: usize) -> Self {
		Self {
			file,
			reason,
			line: Some(line),
		}
	}
}

impl fmt::Display for PackRejection {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{}: ", self.file.as_str())?;
		if let Some(line) = self.line {
			write!(f, "line {line}: ")?;
		}
		f.write_str(self.reason.as_str())
	}
}

impl std::error::Error for PackRejection {}

impl From<PackRejection> for GhError {
	fn from(rejection: PackRejection) -> Self {
		GhError::new(GhCode::PackRejected, rejection.to_string())
	}
}
