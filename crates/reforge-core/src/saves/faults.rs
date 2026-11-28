//! Test seams of the saves operations (feature `test-support`): a clock, a failing or racing
//! reader, commit step and writer. Never compiled into a release build.

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::Arc;

use crate::atomic::copy::{CopyOps, RealCopyOps, SyncWrite};

/// Faults a test injects into the saves operations. Every method has a harmless default.
pub trait SavesFaults: Send + Sync {
	/// The current time as RFC 3339 UTC, instead of the system clock.
	fn clock(&self) -> Option<String> {
		None
	}

	/// Called before a source file named `name` is opened; an error fails the operation.
	///
	/// # Errors
	/// Any I/O error the test wants the operation to meet.
	fn before_open(&self, _name: &str) -> io::Result<()> {
		Ok(())
	}

	/// Wraps the reader of the source file `name`, for example to fail after some bytes.
	fn wrap_reader(&self, _name: &str, reader: Box<dyn Read>) -> Box<dyn Read> {
		reader
	}

	/// Called with a directory just after the core created it, for example a new backup
	/// directory.
	fn after_dir_created(&self, _dir: &Path) {}

	/// Called before each commit (rename or link) onto `target`; an error fails that commit.
	/// The hook may also create `target`, as a racing process would.
	///
	/// # Errors
	/// Any I/O error the test wants the commit to meet.
	fn before_commit(&self, _target: &Path) -> io::Result<()> {
		Ok(())
	}

	/// The age after which a backup directory without a manifest counts as stale, instead
	/// of [`crate::STALE_TEMP_AGE`].
	fn stale_age(&self) -> Option<std::time::Duration> {
		None
	}

	/// When `Some(n)`, every temporary file reports a full disk after `n` bytes.
	fn disk_full_after(&self) -> Option<usize> {
		None
	}
}

/// The real file operations with the faults of a [`SavesFaults`] applied.
pub(crate) struct HookedOps(pub(crate) Arc<dyn SavesFaults>);

struct LimitedWriter {
	inner: fs::File,
	left: usize,
}

impl Write for LimitedWriter {
	fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
		if self.left == 0 {
			return Err(io::Error::from(io::ErrorKind::StorageFull));
		}
		let n = buf.len().min(self.left);
		self.left -= n;
		self.inner.write(&buf[..n])
	}

	fn flush(&mut self) -> io::Result<()> {
		self.inner.flush()
	}
}

impl SyncWrite for LimitedWriter {
	fn sync(&mut self) -> io::Result<()> {
		self.inner.sync_all()
	}
}

impl CopyOps for HookedOps {
	fn create_temp(&self, path: &Path) -> io::Result<Box<dyn SyncWrite>> {
		match self.0.disk_full_after() {
			Some(left) => Ok(Box::new(LimitedWriter {
				inner: RealCopyOps.create_new(path)?,
				left,
			})),
			None => RealCopyOps.create_temp(path),
		}
	}

	fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
		self.0.before_commit(to)?;
		RealCopyOps.rename(from, to)
	}

	fn hard_link(&self, from: &Path, to: &Path) -> io::Result<()> {
		self.0.before_commit(to)?;
		RealCopyOps.hard_link(from, to)
	}

	fn create_new(&self, path: &Path) -> io::Result<fs::File> {
		RealCopyOps.create_new(path)
	}

	fn remove_file(&self, path: &Path) -> io::Result<()> {
		RealCopyOps.remove_file(path)
	}

	fn sync_dir(&self, dir: &Path) -> io::Result<()> {
		RealCopyOps.sync_dir(dir)
	}
}
