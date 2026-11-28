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
