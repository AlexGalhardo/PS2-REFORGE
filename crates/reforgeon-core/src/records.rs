//! Stored records: `identity.json` (SDD-000 section 11.3) and `library.json` (section 11.7).
//!
//! Field names are those of SDD-000 (decisions D-3 and D-4). Every record keeps unknown
//! fields in `extra` so that a rewrite by an older writer within the same schema version
//! does not drop them.

use std::fmt::Display;
use std::str::FromStr;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::compat::CompatLevel;
use crate::schema::{Extra, SchemaPolicy};
use crate::state::GameState;

/// Schema version of `identity.json` and `library.json`.
pub const RECORD_SCHEMA_VERSION: u32 = 1;

/// Policy shared by the records of this module.
pub const RECORD_POLICY: SchemaPolicy = SchemaPolicy::new(RECORD_SCHEMA_VERSION);

fn serialize_display<S: Serializer, T: Display>(value: &T, s: S) -> Result<S::Ok, S::Error> {
	s.collect_str(value)
}

fn deserialize_from_str<'de, D: Deserializer<'de>, T: FromStr>(d: D) -> Result<T, D::Error> {
	let text = String::deserialize(d)?;
	text.parse()
		.map_err(|_| D::Error::custom("unrecognised value"))
}

#[expect(
	clippy::ref_option,
	reason = "signature required by serde(serialize_with)"
)]
fn serialize_opt_display<S: Serializer, T: Display>(
	value: &Option<T>,
	s: S,
) -> Result<S::Ok, S::Error> {
	match value {
		Some(v) => s.collect_str(v),
		None => s.serialize_none(),
	}
}

fn deserialize_opt_from_str<'de, D: Deserializer<'de>, T: FromStr>(
	d: D,
) -> Result<Option<T>, D::Error> {
	match Option::<String>::deserialize(d)? {
		Some(text) => text
			.parse()
			.map(Some)
			.map_err(|_| D::Error::custom("unrecognised value")),
		None => Ok(None),
	}
}

/// The boot executable named by `SYSTEM.CNF`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootExecutable {
	pub name: String,
	pub size_bytes: u64,
}

/// What is known about the disc image file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageInfo {
	/// `iso` or `chd`.
	pub format: String,
	pub size_bytes: u64,
	/// Lower-case hexadecimal SHA-256 of the file as stored.
	pub sha256: String,
}

/// `games/<GameId>/identity.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityRecord {
	pub schema_version: u32,
	pub game_id: String,
	/// `NTSC-U`, `PAL`, `NTSC-J`, `NTSC-K` or `unknown`.
	pub region: String,
	pub disc_version: Option<String>,
	/// `cd` or `dvd`.
	pub media: String,
	pub boot_executable: BootExecutable,
	pub video_mode: Option<String>,
	pub image: ImageInfo,
	pub identified_at: String,
	pub tool_version: String,
	/// Boot entry as written on the disc (decision D-4).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub serial_raw: Option<String>,
	/// ISO 9660 volume identifier (decision D-4).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub volume_id: Option<String>,
	#[serde(flatten)]
	pub extra: Extra,
}

/// One game of `library.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryEntry {
	pub game_id: String,
	pub title: Option<String>,
	/// Absolute path of the disc image as the user gave it; never used for writing.
	pub image_path: String,
	pub image_sha256: String,
	pub image_format: String,
	pub added_at: String,
	/// Persisted states only; transient ones are computed on read.
	#[serde(
		serialize_with = "serialize_display",
		deserialize_with = "deserialize_from_str"
	)]
	pub state: GameState,
	/// Underlying state of a computed overlay; always null in the stored file.
	#[serde(
		serialize_with = "serialize_opt_display",
		deserialize_with = "deserialize_opt_from_str"
	)]
	pub base_state: Option<GameState>,
	pub last_error: Option<String>,
	pub latest_build_id: Option<String>,
	#[serde(
		serialize_with = "serialize_display",
		deserialize_with = "deserialize_from_str"
	)]
	pub compat_level: CompatLevel,
	pub last_played_at: Option<String>,
	#[serde(flatten)]
	pub extra: Extra,
}

/// `library.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryFile {
	pub schema_version: u32,
	pub updated_at: String,
	pub games: Vec<LibraryEntry>,
	#[serde(flatten)]
	pub extra: Extra,
}

impl LibraryFile {
	#[must_use]
	pub fn empty(updated_at: String) -> Self {
		Self {
			schema_version: RECORD_SCHEMA_VERSION,
			updated_at,
			games: Vec::new(),
			extra: Extra::new(),
		}
	}
}

/// States that may appear in a stored file.
#[must_use]
pub fn is_persisted_state(state: GameState) -> bool {
	matches!(
		state,
		GameState::Imported
			| GameState::AnalysisPending
			| GameState::BuildFailed
			| GameState::Built
			| GameState::Playable
			| GameState::Experimental
			| GameState::Unsupported
	)
}
