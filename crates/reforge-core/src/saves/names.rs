//! Names of save entries: the plain-name rule, the case-fold and the backup identifier.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, ErrorCode};
use crate::user_path::is_device_name;

/// Longest accepted name of a save file, in bytes.
pub(crate) const MAX_NAME_BYTES: usize = 128;

/// Names that belong to the backup machinery, compared after [`fold`] (D-21).
const RESERVED: [&str; 2] = ["backup-manifest.json", "backups"];

/// Largest sequence suffix of a [`BackupId`].
const MAX_SUFFIX: u16 = 999;

fn refused(why: &str) -> CoreError {
	CoreError::storage(ErrorCode::IO_ESCAPE, "the save name is refused").with_detail(why)
}

/// The case-fold used for reserved names and collisions on every platform (D-21): the
/// Unicode default lowercase mapping, independent of locale and of the file system.
pub(crate) fn fold(name: &str) -> String {
	name.chars().flat_map(char::to_lowercase).collect()
}

/// True for a name the backup machinery owns (`backup-manifest.json`, `backups`).
pub(crate) fn is_reserved_name(name: &str) -> bool {
	let folded = fold(name);
	RESERVED.contains(&folded.as_str())
}

/// Checks that `name` is one plain file name that is safe on every platform.
///
/// The device-name test is the single table of [`crate::user_path`]; this module keeps no
/// list of its own (deviation from D-23, which planned a third copy).
///
/// # Errors
/// `RF-IO-004` with a fixed detail naming the rule that failed (never the name).
pub(crate) fn plain_save_name(name: &str) -> Result<(), CoreError> {
	if name.is_empty() {
		return Err(refused("the name is empty"));
	}
	if name.len() > MAX_NAME_BYTES {
		return Err(refused("the name is longer than 128 bytes"));
	}
	if name.chars().any(char::is_control) {
		return Err(refused("the name holds a control character"));
	}
	if name
		.chars()
		.any(|c| matches!(c, '/' | '\u{5c}' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
	{
		return Err(refused(
			"the name holds a separator or a reserved character",
		));
	}
	if name.starts_with('.') {
		return Err(refused("the name starts with a dot"));
	}
	if name.ends_with(['.', ' ']) {
		return Err(refused("the name ends with a dot or a space"));
	}
	if name.contains("..") {
		return Err(refused("the name holds two dots in a row"));
	}
	if is_device_name(name) {
		return Err(refused("the name is a Windows device name"));
	}
	if is_reserved_name(name) {
		return Err(refused("the name is reserved for backups"));
	}
	Ok(())
}

/// Identifier of a backup: the UTC creation time `YYYYMMDDTHHMMSSZ`, with a suffix `-N`
/// (`N` from 2 to 999) when the same second was taken. Ordered by (time, suffix) as numbers.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BackupId {
	/// `YYYYMMDDTHHMMSS`: fixed width, so text order is time order.
	stamp: String,
	/// 1 when there is no suffix.
	n: u16,
}

fn bad_id() -> CoreError {
	CoreError::config(ErrorCode::CFG_USAGE, "not a backup identifier")
		.with_detail("expected YYYYMMDDTHHMMSSZ or YYYYMMDDTHHMMSSZ-N with N from 2 to 999")
}

fn digits(part: &str, range: std::ops::RangeInclusive<u32>) -> bool {
	part.bytes().all(|b| b.is_ascii_digit())
		&& part.parse::<u32>().is_ok_and(|v| range.contains(&v))
}

impl BackupId {
	/// Parses the text form.
	///
	/// # Errors
	/// `RF-CFG-004` when `text` is not a well-formed identifier.
	pub fn parse(text: &str) -> Result<Self, CoreError> {
		let (time, suffix) = match text.split_once('-') {
			Some((time, suffix)) => (time, Some(suffix)),
			None => (text, None),
		};
		let n = match suffix {
			None => 1,
			Some(s) => {
				let plain = !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit());
				match s.parse::<u16>() {
					Ok(v) if plain && (2..=MAX_SUFFIX).contains(&v) => v,
					_ => return Err(bad_id()),
				}
			}
		};
		let bytes = time.as_bytes();
		let shape = bytes.len() == 16
			&& bytes.is_ascii()
			&& bytes.get(8) == Some(&b'T')
			&& bytes.get(15) == Some(&b'Z');
		if !shape {
			return Err(bad_id());
		}
		let field = |from: usize, to: usize| time.get(from..to).unwrap_or_default();
		let ok = digits(field(0, 4), 0..=9999)
			&& digits(field(4, 6), 1..=12)
			&& digits(field(6, 8), 1..=31)
			&& digits(field(9, 11), 0..=23)
			&& digits(field(11, 13), 0..=59)
			&& digits(field(13, 15), 0..=60);
		if !ok {
			return Err(bad_id());
		}
		Ok(Self {
			stamp: field(0, 15).to_owned(),
			n,
		})
	}

	/// The identifier for an RFC 3339 UTC time (`2026-11-28T12:00:00Z`, as `utc_now` gives)
	/// and a sequence number: 1 for none, 2 to 999 for a suffix.
	///
	/// # Errors
	/// `RF-CFG-004` for a malformed time or a sequence number outside 1 to 999.
	pub fn from_utc(utc: &str, n: u16) -> Result<Self, CoreError> {
		let compact: String = utc.chars().filter(|c| !matches!(c, '-' | ':')).collect();
		let mut id = Self::parse(&compact)?;
		if !(1..=MAX_SUFFIX).contains(&n) {
			return Err(bad_id());
		}
		id.n = n;
		Ok(id)
	}

	/// The sequence number: 1 when the identifier has no suffix.
	#[must_use]
	pub fn sequence(&self) -> u16 {
		self.n
	}

	/// The time part as `YYYYMMDDTHHMMSS` (no `Z`): fixed width, so text order is time order.
	pub(crate) fn stamp(&self) -> &str {
		&self.stamp
	}

	/// The identifier that follows this one in the same second, `None` after `-999`.
	#[must_use]
	pub(crate) fn next_in_second(&self) -> Option<Self> {
		(self.n < MAX_SUFFIX).then(|| Self {
			stamp: self.stamp.clone(),
			n: self.n + 1,
		})
	}

	/// The text form, `YYYYMMDDTHHMMSSZ` or with `-N`.
	#[must_use]
	pub fn as_str(&self) -> String {
		self.to_string()
	}
}

impl fmt::Display for BackupId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{}Z", self.stamp)?;
		if self.n > 1 {
			write!(f, "-{}", self.n)?;
		}
		Ok(())
	}
}

impl FromStr for BackupId {
	type Err = CoreError;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		Self::parse(s)
	}
}

impl Serialize for BackupId {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		serializer.collect_str(self)
	}
}

impl<'de> Deserialize<'de> for BackupId {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		let text = String::deserialize(deserializer)?;
		Self::parse(&text).map_err(|_| serde::de::Error::custom("not a backup identifier"))
	}
}

#[cfg(test)]
mod tests {
	use proptest::prelude::*;

	use super::*;
	use crate::HasErrorCode;

	fn code<T>(r: Result<T, CoreError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	#[test]
	fn plain_names_are_accepted() {
		for name in [
			"card.ps2",
			"a b.bin",
			"x",
			"Card.PS2",
			"console.txt",
			"COM10",
		] {
			assert!(plain_save_name(name).is_ok(), "{name}");
		}
	}

	#[test]
	fn the_name_corpus_is_refused_with_rf_io_004() {
		let long = "a".repeat(129);
		let bad = [
			"",
			".",
			"..",
			".hidden",
			"a..b",
			"\u{1e7f0}..0",
			"a.",
			"a ",
			"a/b",
			"a\u{5c}b",
			"a:b",
			"a*b",
			"a?b",
			"a\"b",
			"a<b",
			"a>b",
			"a|b",
			"a\u{0}b",
			"a\nb",
			"a\u{7f}b",
			long.as_str(),
			"CON",
			"nul.txt",
			"COM1",
			"lpt9.x",
			"backup-manifest.json",
			"Backups",
			"BACKUP-MANIFEST.JSON",
		];
		for name in bad {
			assert_eq!(code(plain_save_name(name)), Some("RF-IO-004"), "{name:?}");
		}
		assert!(plain_save_name(&"a".repeat(128)).is_ok());
	}

	#[test]
	fn the_fold_is_the_unicode_lowercase_mapping() {
		assert_eq!(fold("Card.PS2"), "card.ps2");
		assert_eq!(fold("\u{130}"), "i\u{307}");
		assert!(is_reserved_name("BaCkUpS"));
		assert!(!is_reserved_name("backups.json"));
	}

	#[test]
	fn ids_round_trip_and_order_as_numbers() {
		let a = BackupId::parse("20261128T120000Z").expect("a");
		let b = BackupId::parse("20261128T120000Z-2").expect("b");
		let c = BackupId::parse("20261128T120000Z-10").expect("c");
		let d = BackupId::parse("20261128T120001Z").expect("d");
		assert!(a < b && b < c && c < d);
		for id in [&a, &b, &c, &d] {
			assert_eq!(&BackupId::parse(&id.to_string()).expect("round trip"), id);
		}
		assert_eq!(b.sequence(), 2);
		assert_eq!(a.sequence(), 1);
		assert_eq!(c.to_string(), "20261128T120000Z-10");
	}

	#[test]
	fn malformed_ids_are_usage_errors() {
		for text in [
			"",
			"20261128T120000",
			"20261128T120000Z-",
			"20261128T120000Z-0",
			"20261128T120000Z-1",
			"20261128T120000Z-02",
			"20261128T120000Z-1000",
			"20261128T120000Z--2",
			"20261128T120000Z-+2",
			"20261128 120000Z",
			"20261328T120000Z",
			"20261128T250000Z",
			"2026112aT120000Z",
			"20261128T120000Zx",
			"../20261128T120000Z",
			"\u{e9}0261128T120000Z",
		] {
			assert_eq!(code(BackupId::parse(text)), Some("RF-CFG-004"), "{text:?}");
		}
	}

	#[test]
	fn an_id_is_built_from_a_utc_string_and_a_counter() {
		let id = BackupId::from_utc("2026-11-28T12:00:00Z", 1).expect("id");
		assert_eq!(id.to_string(), "20261128T120000Z");
		let id = BackupId::from_utc("2026-11-28T12:00:00Z", 3).expect("id");
		assert_eq!(id.to_string(), "20261128T120000Z-3");
		assert!(BackupId::from_utc("2026-11-28T12:00:00Z", 0).is_err());
		assert!(BackupId::from_utc("2026-11-28T12:00:00Z", 1000).is_err());
		assert!(BackupId::from_utc("yesterday", 1).is_err());
		let last = BackupId::from_utc("2026-11-28T12:00:00Z", 999).expect("last");
		assert!(last.next_in_second().is_none());
	}

	#[test]
	fn an_id_serialises_as_its_text() {
		let id = BackupId::parse("20261128T120000Z-2").expect("id");
		let json = serde_json::to_string(&id).expect("json");
		assert_eq!(json, "\"20261128T120000Z-2\"");
		assert_eq!(serde_json::from_str::<BackupId>(&json).expect("back"), id);
		assert!(serde_json::from_str::<BackupId>("\"x\"").is_err());
	}

	proptest! {
		#[test]
		fn plain_names_never_hold_a_separator_or_a_device_name(name in "\\PC{0,40}") {
			if plain_save_name(&name).is_ok() {
				let has_separator = name.contains(['/', '\u{5c}', ':']);
				prop_assert!(!has_separator);
				prop_assert!(!name.contains(".."));
				prop_assert!(!name.chars().any(char::is_control));
				prop_assert!(!is_device_name(&name));
				prop_assert!(!is_reserved_name(&name));
			}
		}

		#[test]
		fn ids_round_trip(
			y in 0u32..=9999, mo in 1u32..=12, d in 1u32..=31,
			h in 0u32..=23, mi in 0u32..=59, s in 0u32..=60, n in 1u16..=999,
		) {
			let text = if n == 1 {
				format!("{y:04}{mo:02}{d:02}T{h:02}{mi:02}{s:02}Z")
			} else {
				format!("{y:04}{mo:02}{d:02}T{h:02}{mi:02}{s:02}Z-{n}")
			};
			let id = BackupId::parse(&text).expect("generated id");
			prop_assert_eq!(id.to_string(), text);
		}
	}
}
