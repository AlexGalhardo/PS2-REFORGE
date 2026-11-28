//! The opened disc image.

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::error::DiscError;
use crate::iso9660::{Pvd, check_extent, read_dir, read_pvd, resolve};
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

/// One entry of a disc directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
	/// Name without version suffix; never contains separators or control characters.
	pub name: String,
	/// Whether the entry is a directory.
	pub is_dir: bool,
	/// Size of the extent in bytes.
	pub size_bytes: u64,
}

fn not_found() -> DiscError {
	DiscError::Io {
		kind: std::io::ErrorKind::NotFound,
		context: "looking up a path on the disc",
	}
}

/// A disc image opened read-only.
pub struct DiscImage {
	#[expect(dead_code, reason = "used by hashing and export in later tasks")]
	path: PathBuf,
	limits: DiscLimits,
	format: ImageFormat,
	file_size: u64,
	#[expect(dead_code, reason = "used by export in a later task")]
	modified: Option<SystemTime>,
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
	/// As [`DiscImage::list_dir`], plus `RF-DISC-007` for oversized files.
	pub fn read_file(&self, path: &str, max_len: u64) -> Result<Vec<u8>, DiscError> {
		let mut source = self.source.borrow_mut();
		let entry = resolve(source.as_mut(), self.pvd.root, path, &self.limits)?
			.filter(|e| !e.is_dir)
			.ok_or_else(not_found)?;
		if u64::from(entry.extent.len) > max_len.min(self.limits.max_read_file_bytes) {
			return Err(DiscError::LimitExceeded("file exceeds the read limit"));
		}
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

	#[test]
	fn list_dir_and_read_file_walk_the_disc() {
		let dir = tempfile::tempdir().unwrap();
		let b = IsoBuilder::new().file_in(&["MODULES"], "A.IRX", vec![5; 3000]);
		let p = write(dir.path(), "d.iso", &b.build());
		let d = DiscImage::open(&p, &DiscLimits::default()).unwrap();
		let names: Vec<String> = d
			.list_dir("/")
			.unwrap()
			.into_iter()
			.map(|e| e.name)
			.collect();
		assert!(names.contains(&"SYSTEM.CNF".to_owned()) && names.contains(&"MODULES".to_owned()));
		assert_eq!(d.read_file("modules/a.irx", 10_000).unwrap(), vec![5; 3000]);
		assert_eq!(
			d.read_file("modules/a.irx", 100).unwrap_err().code(),
			Some("RF-DISC-007")
		);
		assert_eq!(
			d.read_file("MODULES", 100).unwrap_err().code(),
			Some("RF-DISC-001")
		);
		assert_eq!(
			d.list_dir("SYSTEM.CNF").unwrap_err().code(),
			Some("RF-DISC-001")
		);
		assert_eq!(
			d.read_file("NOPE", 100).unwrap_err().code(),
			Some("RF-DISC-001")
		);
	}

	#[test]
	fn read_file_checks_size_before_allocating() {
		let dir = tempfile::tempdir().unwrap();
		let mut img = IsoBuilder::new().build();
		let at = img
			.windows(13)
			.position(|w| w == b"SLUS_216.72;1".as_slice())
			.unwrap();
		let rec = at - 33;
		img[rec + 10..rec + 14].copy_from_slice(&u32::MAX.to_le_bytes());
		img[rec + 14..rec + 18].copy_from_slice(&u32::MAX.to_be_bytes());
		let p = write(dir.path(), "huge.iso", &img);
		let d = DiscImage::open(&p, &DiscLimits::default()).unwrap();
		let e = d.read_file("SLUS_216.72", u64::MAX).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-007"));
	}
}
