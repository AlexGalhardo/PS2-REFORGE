//! The `RFSNAP2` snapshot format (epic D-6, TD-027).
//!
//! A snapshot is the memory state of one checkpoint, written by a runner
//! outside this crate and compared against a reference. It carries the name of
//! the checkpoint it belongs to, so a reader can refuse a file that claims a
//! different checkpoint. Layout, all integers little-endian:
//!
//! | Offset | Size | Field |
//! | --- | --- | --- |
//! | 0 | 8 | magic, the bytes `RFSNAP2` followed by a zero byte |
//! | 8 | 1 | `u8` checkpoint name length n, 1 to 64 |
//! | 9 | n | checkpoint name, printable ASCII (the rules of `validate_name`) |
//! | 9 + n | 4 | `u32` range count, 1 to 64 |
//! | 13 + n | ... | per range: `u32` address, `u32` length, then `length` bytes |
//!
//! The same caps as a checkpoint apply: at most 64 ranges, 16 MiB per range,
//! 64 MiB in total, ranges inside the 32-bit address space and not
//! overlapping, no trailing bytes. The magic carries the version; an
//! incompatible change gets a new magic. The `RFSNAP1` format (no name) is
//! retired: no producer of it exists outside this crate's tests, so keeping a
//! second reader would only add an unnamed, unchecked path. It is refused with
//! an error that says to regenerate the file.

use std::io::Read;
use std::path::Path;

use crate::OracleError;
use crate::checkpoint::{
	MAX_CHECKPOINT_BYTES, MAX_NAME_LEN, MAX_RANGE_LENGTH, MAX_RANGES_PER_CHECKPOINT, MemoryRange,
	validate_name,
};

/// First eight bytes of every snapshot file.
pub const MAGIC: [u8; 8] = *b"RFSNAP2\0";

const RETIRED_MAGIC: [u8; 8] = *b"RFSNAP1\0";

/// Largest legal snapshot file: header, range headers and payload at the caps.
pub const MAX_SNAPSHOT_BYTES: u64 =
	9 + MAX_NAME_LEN as u64 + 4 + 8 * MAX_RANGES_PER_CHECKPOINT as u64 + MAX_CHECKPOINT_BYTES;

/// One stored range with its bytes.
pub type SnapshotRange = (MemoryRange, Vec<u8>);

/// A decoded snapshot: the checkpoint it claims and its ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
	/// Name of the checkpoint this snapshot belongs to.
	pub checkpoint: String,
	/// The stored ranges with their bytes.
	pub ranges: Vec<SnapshotRange>,
}

fn bad(msg: &str) -> OracleError {
	OracleError::Source(msg.to_owned())
}

fn validate(ranges: &[SnapshotRange]) -> Result<(), OracleError> {
	if ranges.is_empty() {
		return Err(bad("a snapshot needs at least one range"));
	}
	if ranges.len() > MAX_RANGES_PER_CHECKPOINT {
		return Err(OracleError::Limit("too many ranges in a snapshot".into()));
	}
	let mut total: u64 = 0;
	for (range, bytes) in ranges {
		range.validate()?;
		if u64::try_from(bytes.len()).ok() != Some(u64::from(range.length)) {
			return Err(bad("range bytes do not match the range length"));
		}
		total += u64::from(range.length);
	}
	if total > MAX_CHECKPOINT_BYTES {
		return Err(OracleError::Limit("snapshot exceeds the byte cap".into()));
	}
	let mut spans: Vec<MemoryRange> = ranges.iter().map(|(r, _)| *r).collect();
	spans.sort_by_key(|r| r.address);
	for pair in spans.windows(2) {
		if let [a, b] = pair
			&& a.end() > u64::from(b.address)
		{
			return Err(bad("snapshot ranges overlap"));
		}
	}
	Ok(())
}

/// Encodes the snapshot of `checkpoint` into the `RFSNAP2` format.
///
/// # Errors
///
/// [`OracleError::Source`], [`OracleError::Setup`] or [`OracleError::Limit`]
/// when the name or the ranges break the format rules.
pub fn encode_snapshot(checkpoint: &str, ranges: &[SnapshotRange]) -> Result<Vec<u8>, OracleError> {
	validate_name(checkpoint)?;
	validate(ranges)?;
	let name_len = u8::try_from(checkpoint.len()).map_err(|_| bad("checkpoint name too long"))?;
	let mut out = Vec::new();
	out.extend_from_slice(&MAGIC);
	out.push(name_len);
	out.extend_from_slice(checkpoint.as_bytes());
	let count = u32::try_from(ranges.len()).map_err(|_| bad("too many ranges"))?;
	out.extend_from_slice(&count.to_le_bytes());
	for (range, bytes) in ranges {
		out.extend_from_slice(&range.address.to_le_bytes());
		out.extend_from_slice(&range.length.to_le_bytes());
		out.extend_from_slice(bytes);
	}
	Ok(out)
}

struct Cursor<'a> {
	buf: &'a [u8],
	pos: usize,
}

impl<'a> Cursor<'a> {
	fn take(&mut self, n: usize) -> Result<&'a [u8], OracleError> {
		let end = self
			.pos
			.checked_add(n)
			.ok_or_else(|| bad("snapshot is truncated"))?;
		let s = self
			.buf
			.get(self.pos..end)
			.ok_or_else(|| bad("snapshot is truncated"))?;
		self.pos = end;
		Ok(s)
	}

	fn u32(&mut self) -> Result<u32, OracleError> {
		let b: [u8; 4] = self
			.take(4)?
			.try_into()
			.map_err(|_| bad("snapshot is truncated"))?;
		Ok(u32::from_le_bytes(b))
	}
}

/// Decodes and validates a snapshot.
///
/// Every count and length is checked against the caps and against the bytes
/// actually present before anything is allocated.
///
/// # Errors
///
/// [`OracleError::Source`] for a bad or retired magic, a name that is not
/// UTF-8, truncation, trailing bytes or overlapping ranges;
/// [`OracleError::Setup`] or [`OracleError::Limit`] for an invalid name;
/// [`OracleError::Limit`] above a cap.
pub fn decode_snapshot(bytes: &[u8]) -> Result<Snapshot, OracleError> {
	let mut c = Cursor { buf: bytes, pos: 0 };
	let magic = c.take(MAGIC.len())?;
	if magic == RETIRED_MAGIC {
		return Err(bad(
			"snapshot uses the retired RFSNAP1 format; regenerate it as RFSNAP2",
		));
	}
	if magic != MAGIC {
		return Err(bad("not a snapshot file"));
	}
	let name_len = usize::from(
		c.take(1)?
			.first()
			.copied()
			.ok_or_else(|| bad("snapshot is truncated"))?,
	);
	if name_len > MAX_NAME_LEN {
		return Err(OracleError::Limit("checkpoint name is too long".into()));
	}
	let checkpoint = std::str::from_utf8(c.take(name_len)?)
		.map_err(|_| bad("checkpoint name is not UTF-8"))?
		.to_owned();
	validate_name(&checkpoint)?;
	let count = usize::try_from(c.u32()?).map_err(|_| bad("range count overflow"))?;
	if count == 0 {
		return Err(bad("a snapshot needs at least one range"));
	}
	if count > MAX_RANGES_PER_CHECKPOINT {
		return Err(OracleError::Limit("too many ranges in a snapshot".into()));
	}
	let mut out = Vec::with_capacity(count);
	let mut total: u64 = 0;
	for _ in 0..count {
		let address = c.u32()?;
		let length = c.u32()?;
		if length > MAX_RANGE_LENGTH {
			return Err(OracleError::Limit("range length exceeds the cap".into()));
		}
		total += u64::from(length);
		if total > MAX_CHECKPOINT_BYTES {
			return Err(OracleError::Limit("snapshot exceeds the byte cap".into()));
		}
		let len = usize::try_from(length).map_err(|_| bad("range length overflow"))?;
		let data = c.take(len)?.to_vec();
		out.push((MemoryRange { address, length }, data));
	}
	if c.pos != bytes.len() {
		return Err(bad("snapshot has trailing bytes"));
	}
	validate(&out)?;
	Ok(Snapshot {
		checkpoint,
		ranges: out,
	})
}

/// Writes the snapshot file of `checkpoint`.
///
/// # Errors
///
/// Format errors of [`encode_snapshot`]; [`OracleError::Transport`] when the
/// file cannot be written.
pub fn write_snapshot(
	path: &Path,
	checkpoint: &str,
	ranges: &[SnapshotRange],
) -> Result<(), OracleError> {
	let bytes = encode_snapshot(checkpoint, ranges)?;
	std::fs::write(path, bytes)?;
	Ok(())
}

/// Reads and validates a snapshot file, refusing files above
/// [`MAX_SNAPSHOT_BYTES`] without reading them whole.
///
/// # Errors
///
/// [`OracleError::Limit`] for an oversized file, [`OracleError::Transport`]
/// for I/O failures, format errors of [`decode_snapshot`].
pub fn read_snapshot(path: &Path) -> Result<Snapshot, OracleError> {
	let file = std::fs::File::open(path)?;
	let len = file.metadata()?.len();
	if len > MAX_SNAPSHOT_BYTES {
		return Err(OracleError::Limit("snapshot file is too large".into()));
	}
	let mut bytes = Vec::new();
	file.take(MAX_SNAPSHOT_BYTES + 1).read_to_end(&mut bytes)?;
	if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_SNAPSHOT_BYTES {
		return Err(OracleError::Limit("snapshot file is too large".into()));
	}
	decode_snapshot(&bytes)
}

/// Builder for snapshot files, for tests of this and later crates.
#[cfg(feature = "test-support")]
#[derive(Debug, Clone)]
pub struct SnapshotBuilder {
	checkpoint: String,
	ranges: Vec<SnapshotRange>,
}

#[cfg(feature = "test-support")]
impl SnapshotBuilder {
	/// Starts an empty snapshot of the checkpoint `checkpoint`; the name is
	/// validated when the snapshot is encoded.
	#[must_use]
	pub fn new(checkpoint: &str) -> Self {
		Self {
			checkpoint: checkpoint.to_owned(),
			ranges: Vec::new(),
		}
	}

	/// Adds a range holding `bytes` at `address`. A length above `u32::MAX`
	/// is recorded as `u32::MAX` and fails when the snapshot is encoded.
	#[must_use]
	pub fn range(mut self, address: u32, bytes: &[u8]) -> Self {
		let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
		self.ranges
			.push((MemoryRange { address, length }, bytes.to_vec()));
		self
	}

	/// The encoded snapshot.
	///
	/// # Errors
	///
	/// Format errors of [`encode_snapshot`].
	pub fn to_bytes(&self) -> Result<Vec<u8>, OracleError> {
		encode_snapshot(&self.checkpoint, &self.ranges)
	}

	/// Writes the snapshot to `path`.
	///
	/// # Errors
	///
	/// Errors of [`write_snapshot`].
	pub fn write(&self, path: &Path) -> Result<(), OracleError> {
		write_snapshot(path, &self.checkpoint, &self.ranges)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Magic and name field, the part before the range count.
	fn header(name: &str) -> Vec<u8> {
		let mut out = MAGIC.to_vec();
		out.push(u8::try_from(name.len()).expect("short name"));
		out.extend_from_slice(name.as_bytes());
		out
	}

	fn sample() -> Vec<SnapshotRange> {
		vec![
			(
				MemoryRange {
					address: 0x100,
					length: 3,
				},
				vec![1, 2, 3],
			),
			(
				MemoryRange {
					address: 0x200,
					length: 2,
				},
				vec![9, 8],
			),
		]
	}

	#[test]
	fn round_trip_and_literal_bytes() {
		let bytes = encode_snapshot("boot", &sample()).expect("encode");
		let mut expected = b"RFSNAP2\0".to_vec();
		expected.push(4);
		expected.extend_from_slice(b"boot");
		expected.extend_from_slice(&[2, 0, 0, 0]);
		expected.extend_from_slice(&[0, 1, 0, 0, 3, 0, 0, 0, 1, 2, 3]);
		expected.extend_from_slice(&[0, 2, 0, 0, 2, 0, 0, 0, 9, 8]);
		assert_eq!(bytes, expected);
		let snap = decode_snapshot(&bytes).expect("decode");
		assert_eq!(snap.checkpoint, "boot");
		assert_eq!(snap.ranges, sample());
	}

	#[test]
	fn every_truncation_is_rejected() {
		let bytes = encode_snapshot("boot", &sample()).expect("encode");
		for n in 0..bytes.len() {
			assert!(decode_snapshot(&bytes[..n]).is_err(), "prefix {n}");
		}
	}

	#[test]
	fn bad_magic_trailing_bytes_and_empty_are_rejected() {
		let mut bytes = encode_snapshot("boot", &sample()).expect("encode");
		let mut wrong = bytes.clone();
		wrong[0] = b'X';
		assert!(decode_snapshot(&wrong).is_err());
		bytes.push(0);
		assert!(decode_snapshot(&bytes).is_err());
		let mut zero = header("boot");
		zero.extend_from_slice(&0_u32.to_le_bytes());
		assert!(decode_snapshot(&zero).is_err());
	}

	#[test]
	fn hostile_counts_and_lengths_are_rejected_without_allocating() {
		let mut huge_count = header("boot");
		huge_count.extend_from_slice(&u32::MAX.to_le_bytes());
		assert_eq!(decode_snapshot(&huge_count).unwrap_err().kind(), "limit");
		let mut count65 = header("boot");
		count65.extend_from_slice(&65_u32.to_le_bytes());
		assert_eq!(decode_snapshot(&count65).unwrap_err().kind(), "limit");

		let mut huge_len = header("boot");
		huge_len.extend_from_slice(&1_u32.to_le_bytes());
		huge_len.extend_from_slice(&0_u32.to_le_bytes());
		huge_len.extend_from_slice(&u32::MAX.to_le_bytes());
		assert_eq!(decode_snapshot(&huge_len).unwrap_err().kind(), "limit");

		let mut lying = header("boot");
		lying.extend_from_slice(&1_u32.to_le_bytes());
		lying.extend_from_slice(&0_u32.to_le_bytes());
		lying.extend_from_slice(&MAX_RANGE_LENGTH.to_le_bytes());
		assert_eq!(decode_snapshot(&lying).unwrap_err().kind(), "source");

		let mut over_total = header("boot");
		over_total.extend_from_slice(&5_u32.to_le_bytes());
		let payload = vec![0_u8; MAX_RANGE_LENGTH as usize];
		for i in 0..4_u32 {
			over_total.extend_from_slice(&(i * MAX_RANGE_LENGTH).to_le_bytes());
			over_total.extend_from_slice(&MAX_RANGE_LENGTH.to_le_bytes());
			over_total.extend_from_slice(&payload);
		}
		// Four full ranges sit exactly at the cap; one more byte exceeds it.
		over_total.extend_from_slice(&(4 * MAX_RANGE_LENGTH).to_le_bytes());
		over_total.extend_from_slice(&1_u32.to_le_bytes());
		assert_eq!(decode_snapshot(&over_total).unwrap_err().kind(), "limit");
	}

	#[test]
	fn overlap_and_address_space_overflow_are_rejected() {
		let overlap = vec![
			(
				MemoryRange {
					address: 0,
					length: 4,
				},
				vec![0; 4],
			),
			(
				MemoryRange {
					address: 2,
					length: 4,
				},
				vec![0; 4],
			),
		];
		assert!(encode_snapshot("boot", &overlap).is_err());
		let off_end = vec![(
			MemoryRange {
				address: u32::MAX,
				length: 2,
			},
			vec![0; 2],
		)];
		assert!(encode_snapshot("boot", &off_end).is_err());
		let mismatch = vec![(
			MemoryRange {
				address: 0,
				length: 4,
			},
			vec![0; 3],
		)];
		assert!(encode_snapshot("boot", &mismatch).is_err());
	}

	#[test]
	fn files_round_trip_and_a_missing_file_is_a_transport_error() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("a.snap");
		write_snapshot(&path, "boot", &sample()).expect("write");
		let snap = read_snapshot(&path).expect("read");
		assert_eq!(snap.checkpoint, "boot");
		assert_eq!(snap.ranges, sample());

		let missing = dir.path().join("none.snap");
		let err = read_snapshot(&missing).unwrap_err();
		assert_eq!(err.kind(), "transport");
		assert!(!err.to_string().contains("none.snap"));
	}

	/// `MAX_SNAPSHOT_BYTES` is a constant the check reads directly, so the file
	/// cannot be smaller than the limit (about 64 MiB, allocated for real on
	/// NTFS). It is removed as soon as the assertion has run, even on failure.
	#[test]
	fn an_oversized_snapshot_file_is_refused() {
		struct Remove(std::path::PathBuf);
		impl Drop for Remove {
			fn drop(&mut self) {
				let _ = std::fs::remove_file(&self.0);
			}
		}
		let dir = tempfile::tempdir().expect("tempdir");
		let big = dir.path().join("big.snap");
		let _guard = Remove(big.clone());
		let f = std::fs::File::create(&big).expect("create");
		f.set_len(MAX_SNAPSHOT_BYTES + 1).expect("set_len");
		drop(f);
		assert_eq!(read_snapshot(&big).unwrap_err().kind(), "limit");
		std::fs::remove_file(&big).expect("remove");
	}

	#[test]
	fn the_checkpoint_name_is_validated_on_both_sides() {
		let long = "x".repeat(65);
		assert_eq!(
			encode_snapshot(&long, &sample()).unwrap_err().kind(),
			"limit"
		);
		assert_eq!(encode_snapshot("", &sample()).unwrap_err().kind(), "setup");
		assert_eq!(
			encode_snapshot("bad\nname", &sample()).unwrap_err().kind(),
			"setup"
		);
		let exact = "y".repeat(64);
		let bytes = encode_snapshot(&exact, &sample()).expect("64 is allowed");
		assert_eq!(decode_snapshot(&bytes).expect("decode").checkpoint, exact);

		let mut over = MAGIC.to_vec();
		over.push(65);
		over.extend_from_slice(&[b'x'; 65]);
		over.extend_from_slice(&1_u32.to_le_bytes());
		assert_eq!(decode_snapshot(&over).unwrap_err().kind(), "limit");

		let mut empty = MAGIC.to_vec();
		empty.push(0);
		empty.extend_from_slice(&1_u32.to_le_bytes());
		assert_eq!(decode_snapshot(&empty).unwrap_err().kind(), "setup");

		let mut unprintable = header("a\u{1}b");
		unprintable.extend_from_slice(&1_u32.to_le_bytes());
		assert_eq!(decode_snapshot(&unprintable).unwrap_err().kind(), "setup");

		let mut not_utf8 = MAGIC.to_vec();
		not_utf8.extend_from_slice(&[2, 0xFF, 0xFE]);
		not_utf8.extend_from_slice(&1_u32.to_le_bytes());
		assert_eq!(decode_snapshot(&not_utf8).unwrap_err().kind(), "source");
	}

	#[test]
	fn the_retired_format_gets_a_clear_error() {
		let mut old = b"RFSNAP1\0".to_vec();
		old.extend_from_slice(&0_u32.to_le_bytes());
		let err = decode_snapshot(&old).unwrap_err();
		assert_eq!(err.kind(), "source");
		assert!(err.to_string().contains("RFSNAP1"), "{err}");
		assert!(err.to_string().contains("RFSNAP2"), "{err}");
	}
}
