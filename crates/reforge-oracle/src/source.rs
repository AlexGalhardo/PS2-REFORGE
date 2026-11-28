//! State sources: where the bytes of a checkpoint come from.

use std::path::{Path, PathBuf};

use crate::OracleError;
use crate::checkpoint::MemoryRange;
use crate::client::PineClient;
use crate::snapshot::{SnapshotRange, read_snapshot};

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

/// A snapshot file in the `RFSNAP1` format (see [`crate::snapshot`]).
///
/// The format holds the state of a single checkpoint, so the file is read
/// again whenever a different checkpoint name is requested: a runner rewrites
/// the file when it reaches the next checkpoint. [`SnapshotFileSource::reload`]
/// forces a re-read.
#[derive(Debug)]
pub struct SnapshotFileSource {
	path: PathBuf,
	loaded_for: Option<String>,
	ranges: Vec<SnapshotRange>,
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
			loaded_for: None,
			ranges: read_snapshot(path)?,
		})
	}

	/// Reads the file again.
	///
	/// # Errors
	///
	/// Any error of [`read_snapshot`]; the previous content is kept.
	pub fn reload(&mut self) -> Result<(), OracleError> {
		self.ranges = read_snapshot(&self.path)?;
		Ok(())
	}
}

impl StateSource for SnapshotFileSource {
	fn read(&mut self, checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError> {
		range.validate()?;
		if self.loaded_for.as_deref().is_some_and(|c| c != checkpoint) {
			self.reload()?;
		}
		if self.loaded_for.as_deref() != Some(checkpoint) {
			self.loaded_for = Some(checkpoint.to_owned());
		}
		for (stored, bytes) in &self.ranges {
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

	fn snap(path: &Path, base: u32, bytes: &[u8]) {
		let r = range(base, u32::try_from(bytes.len()).expect("len"));
		write_snapshot(path, &[(r, bytes.to_vec())]).expect("write");
	}

	#[test]
	fn snapshot_source_returns_sub_ranges_and_rejects_outside() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("s.snap");
		snap(&path, 0x100, &[1, 2, 3, 4, 5]);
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
		snap(&path, 0, &[1, 1]);
		let mut s = SnapshotFileSource::open(&path).expect("open");
		assert_eq!(s.read("one", &range(0, 2)).expect("one"), [1, 1]);
		snap(&path, 0, &[2, 2]);
		assert_eq!(s.read("one", &range(0, 2)).expect("cached"), [1, 1]);
		assert_eq!(s.read("two", &range(0, 2)).expect("two"), [2, 2]);
		snap(&path, 0, &[3, 3]);
		s.reload().expect("reload");
		assert_eq!(s.read("two", &range(0, 2)).expect("three"), [3, 3]);
	}

	#[test]
	fn opening_bad_files_fails() {
		let dir = tempfile::tempdir().expect("tempdir");
		let path = dir.path().join("bad.snap");
		std::fs::write(&path, b"RFSNAP1\0\x01\0\0\0").expect("write");
		assert!(SnapshotFileSource::open(&path).is_err());
		assert!(SnapshotFileSource::open(&dir.path().join("none")).is_err());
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
