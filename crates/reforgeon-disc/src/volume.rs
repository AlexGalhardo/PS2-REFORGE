//! The ISO 9660 volume of any sector source.

use std::cell::RefCell;

use crate::error::DiscError;
use crate::image::DirEntry;
use crate::iso9660::{Pvd, RawEntry, check_extent, read_dir, read_pvd, resolve};
use crate::limits::DiscLimits;
use crate::source::{SECTOR, SectorSource};

fn not_found() -> DiscError {
	DiscError::Io {
		kind: std::io::ErrorKind::NotFound,
		context: "looking up a path on the disc",
	}
}

/// An ISO 9660 volume read from a [`SectorSource`]: the primary volume descriptor, directories
/// and bounded file reads.
///
/// It knows no console and no file system of the host: every byte comes from the source and is
/// treated as hostile. Like [`crate::DiscImage`] it is `Send` but not `Sync`; one volume serves
/// one job.
pub struct Iso9660 {
	limits: DiscLimits,
	pvd: Pvd,
	source: RefCell<Box<dyn SectorSource>>,
}

impl Iso9660 {
	/// Reads the volume descriptors of `source`.
	///
	/// Byte-size limits are first lowered to their hard ceilings (see [`DiscLimits::clamped`]).
	///
	/// # Errors
	///
	/// The error of the source; `RF-DISC-003` when there is no primary volume descriptor,
	/// `RF-DISC-004` for a malformed descriptor, `RF-DISC-007` when the source or the volume
	/// exceeds `limits.max_logical_bytes` (a partial last sector counts as one sector), or the
	/// descriptor sequence has no terminator within `limits.max_volume_descriptors`.
	pub fn open(mut source: Box<dyn SectorSource>, limits: &DiscLimits) -> Result<Self, DiscError> {
		let limits = limits.clamped();
		if source.logical_sectors() > limits.max_logical_bytes.div_ceil(SECTOR as u64) {
			return Err(DiscError::LimitExceeded("image exceeds the size limit"));
		}
		let pvd = read_pvd(source.as_mut(), &limits)?;
		Ok(Self {
			limits,
			pvd,
			source: RefCell::new(source),
		})
	}

	/// The volume identifier: at most 32 printable ASCII characters.
	#[must_use]
	pub fn volume_id(&self) -> &str {
		&self.pvd.volume_id
	}

	/// Number of 2048-byte sectors the source can address.
	#[must_use]
	pub fn logical_sectors(&self) -> u64 {
		self.source.borrow().logical_sectors()
	}

	/// Lists the entries of a directory. Entries with unsafe names are not returned.
	///
	/// # Errors
	///
	/// `RF-DISC-001` when the path is absent or not a directory, `RF-DISC-004` for a
	/// malformed structure, `RF-DISC-007` when a limit is exceeded.
	pub fn list_dir(&self, path: &str) -> Result<Vec<DirEntry>, DiscError> {
		let mut source = self.source.borrow_mut();
		let entry = resolve(source.as_mut(), self.pvd.root, path, &self.limits)?
			.filter(|e| e.is_dir)
			.ok_or_else(not_found)?;
		let mut budget = self.limits.max_entries_visited;
		let entries = read_dir(source.as_mut(), entry.extent, &self.limits, &mut budget)?;
		Ok(entries
			.into_iter()
			.map(|e| DirEntry {
				name: e.name,
				is_dir: e.is_dir,
				size_bytes: u64::from(e.extent.len),
			})
			.collect())
	}

	/// Reads a whole file, refusing before allocation if it exceeds `max_len`
	/// or `limits.max_read_file_bytes`.
	///
	/// # Errors
	///
	/// As [`Iso9660::list_dir`], plus `RF-DISC-007` for oversized files.
	pub fn read_file(&self, path: &str, max_len: u64) -> Result<Vec<u8>, DiscError> {
		let entry = self
			.find(path)?
			.filter(|e| !e.is_dir)
			.ok_or_else(not_found)?;
		self.read_entry(&entry, max_len)
	}

	pub(crate) fn limits(&self) -> &DiscLimits {
		&self.limits
	}

	pub(crate) fn find(&self, path: &str) -> Result<Option<RawEntry>, DiscError> {
		let mut source = self.source.borrow_mut();
		resolve(source.as_mut(), self.pvd.root, path, &self.limits)
	}

	pub(crate) fn read_entry(&self, entry: &RawEntry, max_len: u64) -> Result<Vec<u8>, DiscError> {
		if u64::from(entry.extent.len) > max_len.min(self.limits.max_read_file_bytes) {
			return Err(DiscError::LimitExceeded("file exceeds the read limit"));
		}
		let mut source = self.source.borrow_mut();
		check_extent(entry.extent, source.logical_sectors())?;
		let len = usize::try_from(entry.extent.len)
			.map_err(|_| DiscError::LimitExceeded("file exceeds the read limit"))?;
		let mut out = Vec::with_capacity(len);
		let mut sector = [0u8; SECTOR];
		for s in 0..u64::from(entry.extent.len).div_ceil(SECTOR as u64) {
			source.read_sector(u64::from(entry.extent.lba) + s, &mut sector)?;
			let take = (len - out.len()).min(SECTOR);
			out.extend_from_slice(sector.get(..take).unwrap_or_default());
		}
		Ok(out)
	}

	/// Runs `f` on the source, for whole-image operations such as export.
	pub(crate) fn with_source<R>(&self, f: impl FnOnce(&mut dyn SectorSource) -> R) -> R {
		f(self.source.borrow_mut().as_mut())
	}

	#[cfg(test)]
	pub(crate) fn source_mut(&mut self) -> &mut Box<dyn SectorSource> {
		self.source.get_mut()
	}
}
