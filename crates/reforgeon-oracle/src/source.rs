//! State sources: where the bytes of a checkpoint come from.

use std::path::{Path, PathBuf};

use crate::OracleError;
use crate::checkpoint::MemoryRange;
use crate::client::PineClient;
use crate::snapshot::{Snapshot, read_snapshot};

/// Something that can provide the bytes of a memory range at a checkpoint.
pub trait StateSource {
	/// Reads `range` as it is at `checkpoint`.
	///
	/// # Errors
	///
	/// Any [`OracleError`]; the harness reports it as an error, never as a
	/// divergence.
	fn read(&mut self, checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError>;
}

/// A live PINE endpoint. The checkpoint name is ignored: the emulator is
/// asked for its current memory, so a stepper must have paused it at the
/// right place.
pub struct PineSource {
	client: PineClient,
}

impl PineSource {
	/// Wraps a connected client.
	#[must_use]
	pub const fn new(client: PineClient) -> Self {
		Self { client }
	}
}

impl StateSource for PineSource {
	fn read(&mut self, _checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError> {
		self.client.read_block(range.address, range.length)
	}
}

/// A snapshot file in the `RFSNAP2` format (see [`crate::snapshot`]).
///
/// The format holds the state of a single checkpoint and names it. The file is
/// read again whenever a different checkpoint name is requested, because a
/// runner rewrites the file when it reaches the next checkpoint; if it still
/// names another checkpoint after that, the read fails with a source error.
/// [`SnapshotFileSource::reload`] forces a re-read.
#[derive(Debug)]
pub struct SnapshotFileSource {
	path: PathBuf,
	snapshot: Snapshot,
}

impl SnapshotFileSource {
	/// Opens and validates a snapshot file.
	///
	/// # Errors
	///
	/// Any error of [`read_snapshot`].
	pub fn open(path: &Path) -> Result<Self, OracleError> {
		Ok(Self {
			path: path.to_path_buf(),
			snapshot: read_snapshot(path)?,
		})
	}

	/// Reads the file again.
	///
	/// # Errors
	///
	/// Any error of [`read_snapshot`]; the previous content is kept.
	pub fn reload(&mut self) -> Result<(), OracleError> {
		self.snapshot = read_snapshot(&self.path)?;
		Ok(())
	}
}

impl StateSource for SnapshotFileSource {
	fn read(&mut self, checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError> {
		range.validate()?;
		if self.snapshot.checkpoint != checkpoint {
			self.reload()?;
		}
		if self.snapshot.checkpoint != checkpoint {
			return Err(OracleError::Source(
				"the snapshot belongs to a different checkpoint".into(),
			));
		}
		for (stored, bytes) in &self.snapshot.ranges {
			if range.address >= stored.address && range.end() <= stored.end() {
				let start = usize::try_from(range.address - stored.address)
					.map_err(|_| OracleError::Source("offset overflow".into()))?;
				let len = usize::try_from(range.length)
					.map_err(|_| OracleError::Source("length overflow".into()))?;
				let end = start
					.checked_add(len)
					.ok_or_else(|| OracleError::Source("offset overflow".into()))?;
				return bytes
					.get(start..end)
					.map(<[u8]>::to_vec)
					.ok_or_else(|| OracleError::Source("snapshot range is inconsistent".into()));
			}
		}
		Err(OracleError::Source(
			"the requested range is not in the snapshot".into(),
		))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::snapshot::write_snapshot;

	fn range(address: u32, length: u32) -> MemoryRange {
		MemoryRange { address, length }
	}

	fn snap(path: &Path, name: &str, base: u32, bytes: &[u8]) {
		let r = range(base, u32::try_from(bytes.len()).expect("len"));
		write_snapshot(path, name, &[(r, bytes.to_vec())]).expect("write");
	}

	#[test]
	fn snapshot_source_returns_sub_ranges_and_rejects_outside() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("s.snap");
		snap(&path, "a", 0x100, &[1, 2, 3, 4, 5]);
		let mut s = SnapshotFileSource::open(&path).expect("open");
		assert_eq!(s.read("a", &range(0x100, 5)).expect("all"), [1, 2, 3, 4, 5]);
		assert_eq!(s.read("a", &range(0x102, 2)).expect("mid"), [3, 4]);
		for bad in [
			range(0xFF, 2),
			range(0x104, 2),
			range(0x200, 1),
			range(0, 1),
		] {
			let err = s.read("a", &bad).expect_err("outside");
			assert_eq!(err.kind(), "source", "{bad:?}");
		}
		assert!(s.read("a", &range(0, 0)).is_err());
	}

	#[test]
	fn snapshot_source_rereads_when_the_checkpoint_changes() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("s.snap");
		snap(&path, "one", 0, &[1, 1]);
		let mut s = SnapshotFileSource::open(&path).expect("open");
		assert_eq!(s.read("one", &range(0, 2)).expect("one"), [1, 1]);
		snap(&path, "two", 0, &[2, 2]);
		assert_eq!(s.read("one", &range(0, 2)).expect("cached"), [1, 1]);
		assert_eq!(s.read("two", &range(0, 2)).expect("two"), [2, 2]);
		snap(&path, "two", 0, &[3, 3]);
		s.reload().expect("reload");
		assert_eq!(s.read("two", &range(0, 2)).expect("three"), [3, 3]);
	}

	#[test]
	fn a_snapshot_for_another_checkpoint_is_refused() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("s.snap");
		snap(&path, "boot", 0, &[1, 1]);
		let mut s = SnapshotFileSource::open(&path).expect("open");
		assert_eq!(s.read("boot", &range(0, 2)).expect("claimed"), [1, 1]);
		let err = s.read("menu", &range(0, 2)).expect_err("mismatch");
		assert_eq!(err.kind(), "source");
		assert!(err.to_string().contains("different checkpoint"), "{err}");
		// The file is still the one for `boot`, so asking for it works again.
		assert_eq!(s.read("boot", &range(0, 2)).expect("again"), [1, 1]);
		// A runner that rewrites the file for the next checkpoint is followed.
		snap(&path, "menu", 0, &[2, 2]);
		assert_eq!(s.read("menu", &range(0, 2)).expect("menu"), [2, 2]);
	}

	#[test]
	fn opening_bad_files_fails() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("bad.snap");
		// A valid header (magic, name) that promises one range and ends there.
		let mut bytes = crate::snapshot::MAGIC.to_vec();
		bytes.push(4);
		bytes.extend_from_slice(b"boot");
		bytes.extend_from_slice(&1u32.to_le_bytes());
		std::fs::write(&path, &bytes).expect("write");
		let err = SnapshotFileSource::open(&path).expect_err("incomplete range");
		assert_eq!(err.kind(), "source");
		assert!(err.to_string().contains("truncated"), "{err}");
		let err = SnapshotFileSource::open(&dir.path().join("none")).expect_err("missing");
		assert_eq!(err.kind(), "transport");
	}
}

#[cfg(all(test, feature = "test-support"))]
mod pine_tests {
	use super::*;
	use crate::fake::FakePineServer;
	use crate::transport::Timeouts;

	#[test]
	fn pine_source_returns_the_image_bytes() {
		let image: Vec<u8> = (0..=255).collect();
		let server = FakePineServer::builder()
			.memory(0x4000, &image)
			.start()
			.expect("server");
		let client = PineClient::connect(&server.endpoint(), &Timeouts::default()).expect("client");
		let mut source = PineSource::new(client);
		let got = source.read("any", &range_of(0x4010, 100)).expect("read");
		assert_eq!(got, image[0x10..0x10 + 100]);
		let outside = source.read("any", &range_of(0x9000, 4));
		assert!(outside.is_err());
	}

	fn range_of(address: u32, length: u32) -> MemoryRange {
		MemoryRange { address, length }
	}
}
