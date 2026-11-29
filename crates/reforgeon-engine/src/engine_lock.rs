//! The lock that serialises `prepare` for one engine folder (BUG-022).
//!
//! `File::try_lock` takes an advisory lock that belongs to the open file description on Unix
//! and to the file object on Windows. A copy of the descriptor made by `fork` (a process that
//! another thread starts holds one until its `exec`) or by a duplicated handle shares that
//! description, so closing our file does not release the lock while a copy lives, and the next
//! `prepare` in the same process finds the folder "locked by another process". The guard
//! therefore unlocks explicitly, which releases the lock for every copy, before the file closes.

use std::fs::{self, File};
use std::path::Path;

use crate::error::EngineError;

/// A held lock. Dropping it unlocks, on every way out: success, error, cancel and unwinding.
pub(crate) struct EngineLock {
	file: File,
}

impl EngineLock {
	/// Creates the lock file and takes the lock without waiting.
	///
	/// # Errors
	///
	/// [`EngineError::Io`] when the file cannot be made or the folder is locked already.
	pub(crate) fn acquire(path: &Path) -> Result<Self, EngineError> {
		let file =
			File::create(path).map_err(|e| EngineError::io("creating the engine lock", &e))?;
		file.try_lock().map_err(|e| match e {
			fs::TryLockError::WouldBlock => EngineError::Io {
				detail: "the engine directory is locked by another process".into(),
				out_of_space: false,
			},
			fs::TryLockError::Error(e) => EngineError::io("locking the engine directory", &e),
		})?;
		#[cfg(feature = "test-support")]
		crate::test_support::keep_copy_of_engine_lock(&file);
		Ok(Self { file })
	}
}

impl Drop for EngineLock {
	fn drop(&mut self) {
		// A failure here cannot be reported from `drop`, and it is safe to ignore: the file is
		// closed right after, which releases the lock as it did before this guard existed, once
		// every copy of the descriptor is closed.
		let _ = self.file.unlock();
	}
}
