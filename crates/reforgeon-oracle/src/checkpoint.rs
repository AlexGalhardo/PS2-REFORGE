//! Memory ranges, checkpoints and the checkpoint file (epic D-5).
//!
//! A checkpoint file is TOML:
//!
//! ```toml
//! [[checkpoint]]
//! name = "title-screen"
//! ranges = [{ address = 0x00100000, length = 4096 }]
//! ```
//!
//! Registers are not part of the model: PINE exposes none.

use serde::{Deserialize, Serialize};

use crate::OracleError;

/// Largest number of ranges in one checkpoint.
pub const MAX_RANGES_PER_CHECKPOINT: usize = 64;
/// Largest length of one range: 16 MiB.
pub const MAX_RANGE_LENGTH: u32 = 16 * 1024 * 1024;
/// Largest total length of all ranges of one checkpoint: 64 MiB.
pub const MAX_CHECKPOINT_BYTES: u64 = 64 * 1024 * 1024;
/// Longest checkpoint name, in characters.
pub const MAX_NAME_LEN: usize = 64;
/// Largest number of checkpoints in one file.
pub const MAX_CHECKPOINTS: usize = 1024;
/// Largest accepted checkpoint file text: 1 MiB.
pub const MAX_FILE_BYTES: usize = 1024 * 1024;

/// A span of guest memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryRange {
	/// First byte of the span.
	pub address: u32,
	/// Number of bytes.
	pub length: u32,
}

impl MemoryRange {
	/// One past the last byte, as a 64-bit value so it cannot overflow.
	#[must_use]
	pub fn end(self) -> u64 {
		u64::from(self.address) + u64::from(self.length)
	}

	/// Checks the range alone: non-empty, within the per-range cap and
	/// inside the 32-bit address space.
	///
	/// # Errors
	///
	/// [`OracleError::Setup`] or [`OracleError::Limit`].
	pub fn validate(&self) -> Result<(), OracleError> {
		if self.length == 0 {
			return Err(OracleError::Setup("a range must not be empty".into()));
		}
		if self.length > MAX_RANGE_LENGTH {
			return Err(OracleError::Limit("range length exceeds the cap".into()));
		}
		if self.end() > u64::from(u32::MAX) + 1 {
			return Err(OracleError::Setup(
				"range leaves the 32-bit address space".into(),
			));
		}
		Ok(())
	}
}

/// A named list of memory ranges compared at one point of the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
	/// Name, 1 to 64 printable ASCII characters.
	pub name: String,
	/// Ranges, non-overlapping.
	pub ranges: Vec<MemoryRange>,
}

impl Checkpoint {
	/// Checks the name, every range, overlaps and the caps.
	///
	/// # Errors
	///
	/// [`OracleError::Setup`] for an empty or unprintable name, no ranges,
	/// bad or overlapping ranges; [`OracleError::Limit`] above a cap.
	pub fn validate(&self) -> Result<(), OracleError> {
		validate_name(&self.name)?;
		if self.ranges.is_empty() {
			return Err(OracleError::Setup("a checkpoint needs a range".into()));
		}
		if self.ranges.len() > MAX_RANGES_PER_CHECKPOINT {
			return Err(OracleError::Limit("too many ranges in a checkpoint".into()));
		}
		let mut total: u64 = 0;
		for r in &self.ranges {
			r.validate()?;
			total += u64::from(r.length);
		}
		if total > MAX_CHECKPOINT_BYTES {
			return Err(OracleError::Limit("checkpoint exceeds the byte cap".into()));
		}
		let mut sorted = self.ranges.clone();
		sorted.sort_by_key(|r| r.address);
		for pair in sorted.windows(2) {
			if let [a, b] = pair
				&& a.end() > u64::from(b.address)
			{
				return Err(OracleError::Setup(
					"ranges of one checkpoint overlap".into(),
				));
			}
		}
		Ok(())
	}

	/// Total number of bytes over all ranges.
	#[must_use]
	pub fn total_bytes(&self) -> u64 {
		self.ranges.iter().map(|r| u64::from(r.length)).sum()
	}
}

/// Checks that a name is 1 to 64 printable ASCII characters and not blank.
///
/// # Errors
///
/// [`OracleError::Setup`] or [`OracleError::Limit`].
pub fn validate_name(name: &str) -> Result<(), OracleError> {
	if name.trim().is_empty() {
		return Err(OracleError::Setup(
			"a checkpoint name must not be empty".into(),
		));
	}
	if name.chars().count() > MAX_NAME_LEN {
		return Err(OracleError::Limit("checkpoint name is too long".into()));
	}
	if !name.chars().all(|c| (' '..='~').contains(&c)) {
		return Err(OracleError::Setup(
			"a checkpoint name must be printable ASCII".into(),
		));
	}
	Ok(())
}

/// The content of a checkpoint file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckpointFile {
	/// Checkpoints in comparison order.
	pub checkpoints: Vec<Checkpoint>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
	#[serde(default)]
	checkpoint: Vec<Checkpoint>,
}

impl CheckpointFile {
	/// Parses and validates a checkpoint file.
	///
	/// # Errors
	///
	/// [`OracleError::Limit`] for text above [`MAX_FILE_BYTES`] or too many
	/// checkpoints; [`OracleError::Setup`] for TOML errors (the message keeps
	/// no input text), an empty file, duplicate names or an invalid
	/// checkpoint.
	pub fn from_toml(text: &str) -> Result<Self, OracleError> {
		if text.len() > MAX_FILE_BYTES {
			return Err(OracleError::Limit("checkpoint file is too large".into()));
		}
		let raw: RawFile = toml::from_str(text)
			.map_err(|_| OracleError::Setup("checkpoint file is not valid".into()))?;
		let file = Self {
			checkpoints: raw.checkpoint,
		};
		file.validate()?;
		Ok(file)
	}

	/// Checks the whole file: not empty, within [`MAX_CHECKPOINTS`], unique
	/// names and every checkpoint valid. Fields are public, so the harness
	/// calls this again before it runs.
	///
	/// # Errors
	///
	/// [`OracleError::Limit`] for too many checkpoints; [`OracleError::Setup`]
	/// for an empty file, duplicate names or an invalid checkpoint.
	pub fn validate(&self) -> Result<(), OracleError> {
		if self.checkpoints.is_empty() {
			return Err(OracleError::Setup("the file has no checkpoint".into()));
		}
		if self.checkpoints.len() > MAX_CHECKPOINTS {
			return Err(OracleError::Limit("too many checkpoints".into()));
		}
		let mut names = std::collections::HashSet::new();
		for c in &self.checkpoints {
			c.validate()?;
			if !names.insert(c.name.as_str()) {
				return Err(OracleError::Setup("duplicate checkpoint name".into()));
			}
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn one(name: &str, ranges: &str) -> String {
		format!("[[checkpoint]]\nname = \"{name}\"\nranges = [{ranges}]\n")
	}

	fn rg(address: u32, length: u32) -> String {
		format!("{{ address = {address}, length = {length} }}")
	}

	fn kind(text: &str) -> Option<&'static str> {
		CheckpointFile::from_toml(text).err().map(|e| e.kind())
	}

	#[test]
	fn valid_file_parses_in_order() {
		let text = "[[checkpoint]]\nname = \"boot\"\nranges = [{ address = 0x100000, length = 4096 }, { address = 0x200000, length = 16 }]\n\n[[checkpoint]]\nname = \"menu\"\nranges = [{ address = 0, length = 1 }]\n";
		let f = CheckpointFile::from_toml(text).expect("valid file");
		assert_eq!(f.checkpoints.len(), 2);
		assert_eq!(f.checkpoints[0].name, "boot");
		assert_eq!(
			f.checkpoints[0].ranges[0],
			MemoryRange {
				address: 0x0010_0000,
				length: 4096
			}
		);
		assert_eq!(f.checkpoints[0].total_bytes(), 4112);
	}

	#[test]
	fn empty_missing_and_unknown_content_is_rejected() {
		assert_eq!(kind(""), Some("setup"));
		assert_eq!(kind("checkpoint = 3"), Some("setup"));
		assert_eq!(kind("[[checkpoint]]\nname = \"a\""), Some("setup"));
		assert_eq!(kind(&one("a", "")), Some("setup"));
		let extra = format!("{}extra = 1\n", one("a", &rg(0, 1)));
		assert_eq!(kind(&extra), Some("setup"));
		assert_eq!(kind("not toml ["), Some("setup"));
	}

	#[test]
	fn names_are_checked() {
		assert_eq!(kind(&one("", &rg(0, 1))), Some("setup"));
		assert_eq!(kind(&one("   ", &rg(0, 1))), Some("setup"));
		assert_eq!(kind(&one("tab\\there", &rg(0, 1))), Some("setup"));
		assert_eq!(kind(&one("caf\\u00e9", &rg(0, 1))), Some("setup"));
		assert_eq!(kind(&one(&"n".repeat(64), &rg(0, 1))), None);
		assert_eq!(kind(&one(&"n".repeat(65), &rg(0, 1))), Some("limit"));
	}

	#[test]
	fn duplicate_names_are_rejected() {
		let text = format!("{}{}", one("a", &rg(0, 1)), one("a", &rg(8, 1)));
		assert_eq!(kind(&text), Some("setup"));
		let ok = format!("{}{}", one("a", &rg(0, 1)), one("b", &rg(0, 1)));
		assert_eq!(kind(&ok), None);
	}

	#[test]
	fn range_length_cap_boundary() {
		assert_eq!(kind(&one("a", &rg(0, MAX_RANGE_LENGTH))), None);
		assert_eq!(kind(&one("a", &rg(0, MAX_RANGE_LENGTH + 1))), Some("limit"));
		assert_eq!(kind(&one("a", &rg(0, 0))), Some("setup"));
	}

	#[test]
	fn range_count_cap_boundary() {
		let make = |n: u32| {
			(0..n)
				.map(|i| rg(i * 16, 16))
				.collect::<Vec<_>>()
				.join(", ")
		};
		assert_eq!(kind(&one("a", &make(64))), None);
		assert_eq!(kind(&one("a", &make(65))), Some("limit"));
	}

	#[test]
	fn checkpoint_byte_cap_boundary() {
		let four = (0..4)
			.map(|i| rg(i * MAX_RANGE_LENGTH, MAX_RANGE_LENGTH))
			.collect::<Vec<_>>()
			.join(", ");
		assert_eq!(kind(&one("a", &four)), None);
		let five = format!("{four}, {}", rg(4 * MAX_RANGE_LENGTH, 1));
		assert_eq!(kind(&one("a", &five)), Some("limit"));
	}

	#[test]
	fn overlap_is_rejected_but_touching_is_fine() {
		let overlap = format!("{}, {}", rg(0x100, 0x10), rg(0x108, 0x10));
		assert_eq!(kind(&one("a", &overlap)), Some("setup"));
		let nested = format!("{}, {}", rg(0x100, 0x100), rg(0x120, 4));
		assert_eq!(kind(&one("a", &nested)), Some("setup"));
		let touching = format!("{}, {}", rg(0x110, 0x10), rg(0x100, 0x10));
		assert_eq!(kind(&one("a", &touching)), None);
	}

	#[test]
	fn address_overflow_is_rejected() {
		assert_eq!(kind(&one("a", &rg(u32::MAX, 1))), None);
		assert_eq!(kind(&one("a", &rg(u32::MAX, 2))), Some("setup"));
		assert_eq!(kind(&one("a", &rg(u32::MAX - 15, 17))), Some("setup"));
		let out_of_u32 = one("a", "{ address = 4294967296, length = 1 }");
		assert_eq!(kind(&out_of_u32), Some("setup"));
		let negative = one("a", "{ address = -1, length = 1 }");
		assert_eq!(kind(&negative), Some("setup"));
	}

	#[test]
	fn file_and_checkpoint_count_caps() {
		let big = " ".repeat(MAX_FILE_BYTES + 1);
		assert_eq!(kind(&big), Some("limit"));
		let many: String = (0..=MAX_CHECKPOINTS)
			.map(|i| one(&format!("c{i}"), &rg(0, 1)))
			.collect();
		assert_eq!(kind(&many), Some("limit"));
	}

	#[test]
	fn parse_errors_do_not_echo_the_input() {
		let err = CheckpointFile::from_toml("name = \"SECRET-TOKEN\" ===").expect_err("bad");
		assert!(!err.to_string().contains("SECRET-TOKEN"));
	}
}
