//! The opened disc image.

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::error::DiscError;
use crate::iso9660::{Pvd, read_pvd};
use crate::limits::DiscLimits;
use crate::source::{Detected, IsoSource, SECTOR, SectorSource, detect_format};

/// Container format of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
	/// Plain ISO 9660 with 2048-byte sectors.
	Iso,
	/// MAME compressed hunks of data.
	Chd,
}

/// A disc image opened read-only.
pub struct DiscImage {
	#[expect(dead_code, reason = "used by hashing and export in later tasks")]
	path: PathBuf,
	#[expect(dead_code, reason = "used by directory walking in a later task")]
	limits: DiscLimits,
	format: ImageFormat,
	file_size: u64,
	#[expect(dead_code, reason = "used by export in a later task")]
	modified: Option<SystemTime>,
	#[cfg_attr(not(test), expect(dead_code, reason = "read by TASK-014"))]
	pvd: Pvd,
	source: RefCell<Box<dyn SectorSource>>,
}

/// Opens read-only; on Windows asks to deny concurrent writers and falls back silently.
pub(crate) fn open_read_only(path: &Path) -> Result<File, DiscError> {
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		const FILE_SHARE_READ: u32 = 1;
		if let Ok(f) = OpenOptions::new()
			.read(true)
			.share_mode(FILE_SHARE_READ)
			.open(path)
		{
			return Ok(f);
		}
	}
	OpenOptions::new()
		.read(true)
		.open(path)
		.map_err(|e| DiscError::io(&e, "opening the image"))
}

impl DiscImage {
	/// Opens `path` read-only and detects its format by content.
	///
	/// # Errors
	///
	/// `RF-DISC-001` if the file cannot be read, `RF-DISC-002` for unsupported content,
	/// `RF-DISC-007` if the image exceeds `limits.max_logical_bytes`.
	pub fn open(path: &Path, limits: &DiscLimits) -> Result<Self, DiscError> {
		let mut file = open_read_only(path)?;
		let meta = file
			.metadata()
			.map_err(|e| DiscError::io(&e, "reading image metadata"))?;
		let file_size = meta.len();
		let (format, mut source): (ImageFormat, Box<dyn SectorSource>) =
			match detect_format(&mut file)? {
				Detected::Iso => {
					if file_size > limits.max_logical_bytes {
						return Err(DiscError::LimitExceeded("image exceeds the size limit"));
					}
					(ImageFormat::Iso, Box::new(IsoSource::new(file, file_size)))
				}
				Detected::Chd => {
					return Err(DiscError::UnsupportedFormat(
						"CHD images are not supported yet",
					));
				}
			};
		let pvd = read_pvd(source.as_mut(), limits)?;
		Ok(Self {
			path: path.to_owned(),
			limits: limits.clone(),
			format,
			file_size,
			modified: meta.modified().ok(),
			pvd,
			source: RefCell::new(source),
		})
	}

	/// Container format.
	#[must_use]
	pub fn format(&self) -> ImageFormat {
		self.format
	}

	/// Size of the image file on disk.
	#[must_use]
	pub fn file_size(&self) -> u64 {
		self.file_size
	}

	/// Number of 2048-byte sectors visible to ISO 9660.
	#[must_use]
	pub fn logical_sectors(&self) -> u64 {
		self.source.borrow().logical_sectors()
	}

	/// Reads one logical sector.
	#[expect(dead_code, reason = "first caller is the ISO 9660 parser (TASK-013)")]
	pub(crate) fn read_sector(&self, lba: u64) -> Result<Box<[u8; SECTOR]>, DiscError> {
		let mut buf = Box::new([0u8; SECTOR]);
		self.source.borrow_mut().read_sector(lba, &mut buf)?;
		Ok(buf)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_support::IsoBuilder;
	use std::io::Write;

	fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
		let p = dir.join(name);
		std::fs::write(&p, bytes).unwrap();
		p
	}

	#[test]
	fn open_reads_iso_regardless_of_extension() {
		let dir = tempfile::tempdir().unwrap();
		let img = IsoBuilder::new().build();
		let p = write(dir.path(), "disc.bin", &img);
		let d = DiscImage::open(&p, &DiscLimits::default()).unwrap();
		assert_eq!(d.format(), ImageFormat::Iso);
		assert_eq!(d.file_size(), img.len() as u64);
		assert_eq!(d.logical_sectors(), (img.len() / 2048) as u64);
	}

	#[test]
	fn open_missing_file_is_rf_disc_001() {
		let dir = tempfile::tempdir().unwrap();
		let e = DiscImage::open(&dir.path().join("none.iso"), &DiscLimits::default())
			.err()
			.unwrap();
		assert_eq!(e.code(), Some("RF-DISC-001"));
		assert!(!e.to_string().contains("none.iso"));
	}

	#[test]
	fn open_chd_named_iso_is_detected_as_chd() {
		let dir = tempfile::tempdir().unwrap();
		let p = write(dir.path(), "disc.iso", b"MComprHD\0\0\0\0\0\0\0\0");
		let e = DiscImage::open(&p, &DiscLimits::default()).err().unwrap();
		assert_eq!(e.code(), Some("RF-DISC-002"));
		assert!(e.to_string().contains("CHD"));
	}

	#[test]
	fn open_raw_dump_is_rf_disc_002() {
		let dir = tempfile::tempdir().unwrap();
		let mut raw = vec![0u8; 17 * 2352 + 64];
		raw[1..11].fill(255);
		raw[16 * 2352 + 17..16 * 2352 + 22].copy_from_slice(b"CD001");
		let p = write(dir.path(), "disc.iso", &raw);
		let e = DiscImage::open(&p, &DiscLimits::default()).err().unwrap();
		assert_eq!(e.code(), Some("RF-DISC-002"));
	}

	#[test]
	fn open_oversized_sparse_file_is_rf_disc_007() {
		let dir = tempfile::tempdir().unwrap();
		let p = dir.path().join("big.iso");
		let mut f = File::create(&p).unwrap();
		f.write_all(&IsoBuilder::new().build()).unwrap();
		f.set_len(64 * 1024 * 1024).unwrap();
		drop(f);
		let limits = DiscLimits {
			max_logical_bytes: 32 * 1024 * 1024,
			..DiscLimits::default()
		};
		let e = DiscImage::open(&p, &limits).err().unwrap();
		assert_eq!(e.code(), Some("RF-DISC-007"));
		let ok = DiscLimits {
			max_logical_bytes: 64 * 1024 * 1024,
			..DiscLimits::default()
		};
		assert!(DiscImage::open(&p, &ok).is_ok());
	}

	#[test]
	fn open_parses_the_primary_volume_descriptor() {
		let dir = tempfile::tempdir().unwrap();
		let p = write(
			dir.path(),
			"v.iso",
			&IsoBuilder::new().volume_id("VOL1").build(),
		);
		let d = DiscImage::open(&p, &DiscLimits::default()).unwrap();
		assert_eq!(d.pvd.volume_id, "VOL1");
		let bad = IsoBuilder::new().corrupt(crate::test_support::Corruption::NoPrimaryVolume);
		let p = write(dir.path(), "b.iso", &bad.build());
		let e = DiscImage::open(&p, &DiscLimits::default()).err().unwrap();
		assert_eq!(e.code(), Some("RF-DISC-003"));
	}
}
