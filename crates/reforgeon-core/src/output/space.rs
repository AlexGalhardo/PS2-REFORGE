//! Free disk space: the probe seam, the estimate and the pre-check (EPIC-025 `TASK-473`,
//! `FR-RECOMP-014`).
//!
//! The only real probe is `fs4::available_space`, which reports the bytes available to the
//! calling user on the volume that holds the path (quota-aware on Windows). The core passes it
//! the resolved output folder, so a link in the text the user typed cannot point it elsewhere.
//! A probe that cannot answer gives `None`: the flow then goes on and relies on the reaction to
//! a full disk (`StorageFull` is `RF-IO-003`, [`CoreError::from_io`]).

use std::path::Path;

use crate::error::{CoreError, ErrorCode};

/// Download cache of the build tools, first run only: about 0.4 GB measured on 2026-11-28
/// (`docs/engine/pin-record.md` section 6). An estimate, not a measurement of this machine.
pub const DOWNLOAD_CACHE_ESTIMATE_BYTES: u64 = 400_000_000;

/// Engine folder with the unpacked build tools, first run only: about 1.75 GB, as above.
pub const ENGINE_FOLDER_ESTIMATE_BYTES: u64 = 1_750_000_000;

/// The build output is not measured yet (`TASK-489` records it per game), so every estimate
/// leaves it out and says "at least".
const ESTIMATE_IS_PARTIAL: bool = true;

/// The margin kept over the sum, as a divisor: 1/32.
const MARGIN_DIVISOR: u64 = 32;

/// Where the number of free bytes comes from. A seam so that tests can say how much room there
/// is.
pub trait SpaceProbe {
	/// Bytes available to the user on the volume that holds `path`, or `None` when unknown.
	fn available(&self, path: &Path) -> Option<u64>;
}

/// The real probe: `fs4::available_space`.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsSpaceProbe;

impl SpaceProbe for FsSpaceProbe {
	fn available(&self, path: &Path) -> Option<u64> {
		fs4::available_space(path).ok()
	}
}

/// What a build is expected to need, from the parts the plan can know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceEstimate {
	/// The build tools are not prepared yet: the download cache and the engine folder follow.
	pub first_run: bool,
	/// Bytes of the sealed disc copy: the logical size of an ISO, the decoded size of a CHD.
	pub image_bytes: u64,
	/// Exact bytes of the copy to the chosen folder, once the selection is known.
	pub copy_bytes: Option<u64>,
}

impl SpaceEstimate {
	/// The sum of the known parts plus a margin of 1/32, rounded up. Saturates instead of
	/// overflowing.
	#[must_use]
	pub fn needed_bytes(&self) -> u64 {
		let mut sum = self.image_bytes;
		if self.first_run {
			sum = sum
				.saturating_add(DOWNLOAD_CACHE_ESTIMATE_BYTES)
				.saturating_add(ENGINE_FOLDER_ESTIMATE_BYTES);
		}
		sum = sum.saturating_add(self.copy_bytes.unwrap_or(0));
		sum.saturating_add(sum.div_ceil(MARGIN_DIVISOR))
	}
}

/// The result of a space check; it is what the plan shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceReport {
	/// Bytes the flow expects to need, with the margin.
	pub needed_bytes: u64,
	/// Bytes free on the volume, `None` when the probe could not tell.
	pub free_bytes: Option<u64>,
	/// The drive as the user knows it (`C:`), empty when the system has no drive letters.
	pub drive: String,
	/// The estimate leaves parts out (the build output) and means "at least".
	pub estimate_is_partial: bool,
}

/// Compares the estimate with the free space of the volume that holds `folder`.
///
/// One call measures one volume. Parts that live on another volume (the download cache, the
/// engine folder and the sealed disc copy are in the data directory) need their own call with
/// the folder of that volume and an estimate of those parts only.
///
/// Free space that equals the need is enough. Unknown free space passes: the report carries
/// `free_bytes: None`. Nothing is created or written.
///
/// # Errors
/// `RF-IO-003` when the free space is known and smaller than the need.
pub fn check_space(
	probe: &dyn SpaceProbe,
	folder: &Path,
	estimate: &SpaceEstimate,
) -> Result<SpaceReport, CoreError> {
	let report = SpaceReport {
		needed_bytes: estimate.needed_bytes(),
		free_bytes: probe.available(folder),
		drive: drive_label(folder),
		estimate_is_partial: ESTIMATE_IS_PARTIAL,
	};
	match report.free_bytes {
		Some(free) if free < report.needed_bytes => Err(CoreError::storage(
			ErrorCode::IO_NO_SPACE,
			"not enough free space",
		)
		.with_detail(format!("needs {} bytes, {free} free", report.needed_bytes))),
		_ => Ok(report),
	}
}

/// `C:` for a path on drive C, an empty string where paths have no drive.
#[cfg(windows)]
#[must_use]
pub fn drive_label(path: &Path) -> String {
	use std::path::{Component, Prefix};
	if let Some(Component::Prefix(prefix)) = path.components().next()
		&& let Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) = prefix.kind()
	{
		return format!("{}:", char::from(letter).to_ascii_uppercase());
	}
	String::new()
}

/// An empty string: paths have no drive letter on this system.
#[cfg(not(windows))]
#[must_use]
pub fn drive_label(_path: &Path) -> String {
	String::new()
}
