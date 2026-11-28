//! What a disc is: serial, region, version, boot executable.

use crate::game_id::GameId;
use crate::image::ImageFormat;

/// Sector count above which a disc is considered a DVD (a CD holds at most this many).
pub(crate) const CD_MAX_SECTORS: u64 = 360_000;

/// Market region derived from the serial prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
	/// United States and Canada.
	NtscU,
	/// Europe and Oceania.
	Pal,
	/// Japan.
	NtscJ,
	/// Korea.
	NtscK,
	/// Prefix not in the table.
	Unknown,
}

/// Serial prefix to region. Data, not per-game logic (SDD-000 section 2.2).
const REGION_TABLE: &[(&str, Region)] = &[
	("SLUS", Region::NtscU),
	("SCUS", Region::NtscU),
	("SLES", Region::Pal),
	("SCES", Region::Pal),
	("SLPM", Region::NtscJ),
	("SLPS", Region::NtscJ),
	("SCPS", Region::NtscJ),
	("SCAJ", Region::NtscJ),
	("SLKA", Region::NtscK),
	("SCKA", Region::NtscK),
];

impl Region {
	/// Looks up a four-letter serial prefix, case-insensitively.
	#[must_use]
	pub fn from_prefix(prefix: &str) -> Self {
		REGION_TABLE
			.iter()
			.find(|(p, _)| p.eq_ignore_ascii_case(prefix))
			.map_or(Self::Unknown, |&(_, r)| r)
	}

	/// Stable text form: `NTSC-U`, `PAL`, `NTSC-J`, `NTSC-K` or `unknown`.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::NtscU => "NTSC-U",
			Self::Pal => "PAL",
			Self::NtscJ => "NTSC-J",
			Self::NtscK => "NTSC-K",
			Self::Unknown => "unknown",
		}
	}
}

/// Physical medium class, from the logical size only (informational).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
	/// At most 360,000 sectors.
	Cd,
	/// More than 360,000 sectors.
	Dvd,
}

impl Media {
	/// Stable text form: `cd` or `dvd`.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Cd => "cd",
			Self::Dvd => "dvd",
		}
	}
}

/// The boot executable named by `SYSTEM.CNF`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootExecutable {
	/// File name in the disc root, for example `SLUS_216.72`.
	pub name: String,
	/// Size of the file in bytes.
	pub size_bytes: u64,
}

/// Verified facts about a disc, derived from its content only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
	/// Canonical identifier, for example `SLUS-21672`.
	pub game_id: GameId,
	/// Serial as written on the disc, for example `SLUS_216.72`.
	pub serial_raw: String,
	/// Region from the serial prefix.
	pub region: Region,
	/// `VER` of `SYSTEM.CNF`.
	pub disc_version: Option<String>,
	/// `VMODE` of `SYSTEM.CNF`.
	pub video_mode: Option<String>,
	/// Boot executable name and size.
	pub boot_executable: BootExecutable,
	/// Volume identifier, at most 32 printable ASCII characters.
	pub volume_id: String,
	/// Medium class.
	pub media: Media,
	/// Container format of the image file.
	pub image_format: ImageFormat,
	/// Size of the image file in bytes.
	pub image_size_bytes: u64,
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn region_table_covers_sdd_000() {
		for p in ["SLUS", "SCUS"] {
			assert_eq!(Region::from_prefix(p), Region::NtscU);
		}
		for p in ["SLES", "SCES"] {
			assert_eq!(Region::from_prefix(p), Region::Pal);
		}
		for p in ["SLPM", "SLPS", "SCPS", "SCAJ"] {
			assert_eq!(Region::from_prefix(p), Region::NtscJ);
		}
		for p in ["SLKA", "SCKA"] {
			assert_eq!(Region::from_prefix(p), Region::NtscK);
		}
		assert_eq!(Region::from_prefix("slus"), Region::NtscU);
		assert_eq!(Region::from_prefix("ABCD"), Region::Unknown);
		assert_eq!(Region::from_prefix(""), Region::Unknown);
		assert_eq!(REGION_TABLE.len(), 10);
	}

	#[test]
	fn text_forms_are_stable() {
		let all = [
			(Region::NtscU, "NTSC-U"),
			(Region::Pal, "PAL"),
			(Region::NtscJ, "NTSC-J"),
			(Region::NtscK, "NTSC-K"),
			(Region::Unknown, "unknown"),
		];
		for (r, s) in all {
			assert_eq!(r.as_str(), s);
		}
		assert_eq!(Media::Cd.as_str(), "cd");
		assert_eq!(Media::Dvd.as_str(), "dvd");
	}
}
