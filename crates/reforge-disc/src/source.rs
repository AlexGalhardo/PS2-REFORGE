//! Sector sources: where logical 2048-byte sectors come from.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::error::DiscError;

/// Size of a logical sector.
pub(crate) const SECTOR: usize = 2048;
const SECTOR_U64: u64 = 2048;
const CHD_MAGIC: &[u8; 8] = b"MComprHD";
const RAW_SECTOR: u64 = 2352;
const SYNC: [u8; 12] = [0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0];

/// Container recognised by content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Detected {
	Iso,
	Chd,
}

/// Random access to logical sectors of an image.
pub(crate) trait SectorSource: Send {
	/// Number of logical sectors the source can address.
	fn logical_sectors(&self) -> u64;
	/// Reads one sector into `buf`.
	fn read_sector(&mut self, lba: u64, buf: &mut [u8; SECTOR]) -> Result<(), DiscError>;
}

fn read_at(file: &mut File, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
	file.seek(SeekFrom::Start(offset))?;
	let mut filled = 0;
	while filled < buf.len() {
		let Some(rest) = buf.get_mut(filled..) else {
			break;
		};
		match file.read(rest) {
			Ok(0) => break,
			Ok(n) => filled += n,
			Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
			Err(e) => return Err(e),
		}
	}
	Ok(filled)
}

fn probe(file: &mut File, offset: u64, len: usize) -> Result<Vec<u8>, DiscError> {
	let mut buf = vec![0u8; len];
	let n = read_at(file, offset, &mut buf).map_err(|e| DiscError::io(&e, "probing the image"))?;
	buf.truncate(n);
	Ok(buf)
}

/// Decides the container by content; the file name is never consulted.
pub(crate) fn detect_format(file: &mut File) -> Result<Detected, DiscError> {
	if probe(file, 0, CHD_MAGIC.len())?.as_slice() == CHD_MAGIC {
		return Ok(Detected::Chd);
	}
	if probe(file, 16 * SECTOR_U64 + 1, 5)?.as_slice() == b"CD001" {
		return Ok(Detected::Iso);
	}
	if probe(file, 0, SYNC.len())?.as_slice() == SYNC {
		for extra in [17, 25] {
			if probe(file, 16 * RAW_SECTOR + extra, 5)?.as_slice() == b"CD001" {
				return Err(DiscError::UnsupportedFormat(
					"raw 2352-byte sector dumps are not supported",
				));
			}
		}
	}
	Err(DiscError::UnsupportedFormat(
		"no ISO 9660 or CHD structure found",
	))
}

/// Plain ISO file with 2048-byte sectors.
pub(crate) struct IsoSource {
	file: File,
	sectors: u64,
}

impl IsoSource {
	pub(crate) fn new(file: File, size: u64) -> Self {
		Self {
			file,
			sectors: size.div_ceil(SECTOR_U64),
		}
	}
}

impl SectorSource for IsoSource {
	fn logical_sectors(&self) -> u64 {
		self.sectors
	}

	fn read_sector(&mut self, lba: u64, buf: &mut [u8; SECTOR]) -> Result<(), DiscError> {
		if lba >= self.sectors {
			return Err(DiscError::MalformedIso(
				"extent beyond the end of the image",
			));
		}
		let offset = lba.saturating_mul(SECTOR_U64);
		let n = read_at(&mut self.file, offset, buf)
			.map_err(|e| DiscError::io(&e, "reading a sector"))?;
		if n < SECTOR {
			return Err(DiscError::MalformedIso("image is truncated"));
		}
		Ok(())
	}
}

/// Reads the logical sectors of a source in order as a byte stream.
///
/// A failing sector keeps its [`DiscError`] in `error` so the caller can report the real code.
pub(crate) struct SectorReader<'a> {
	source: &'a mut dyn SectorSource,
	next: u64,
	end: u64,
	buf: [u8; SECTOR],
	pos: usize,
	pub(crate) error: Option<DiscError>,
}

impl<'a> SectorReader<'a> {
	pub(crate) fn new(source: &'a mut dyn SectorSource) -> Self {
		let end = source.logical_sectors();
		Self {
			source,
			next: 0,
			end,
			buf: [0; SECTOR],
			pos: SECTOR,
			error: None,
		}
	}
}

impl Read for SectorReader<'_> {
	fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
		if self.pos >= SECTOR {
			if self.next >= self.end {
				return Ok(0);
			}
			if let Err(e) = self.source.read_sector(self.next, &mut self.buf) {
				self.error = Some(e);
				return Err(std::io::Error::other("sector read failed"));
			}
			self.next += 1;
			self.pos = 0;
		}
		let rest = self.buf.get(self.pos..).unwrap_or_default();
		let n = rest.len().min(out.len());
		if let (Some(dst), Some(src)) = (out.get_mut(..n), rest.get(..n)) {
			dst.copy_from_slice(src);
		}
		self.pos += n;
		Ok(n)
	}
}

/// In-memory source for unit tests.
#[cfg(test)]
pub(crate) struct MemSource(Vec<u8>);

#[cfg(test)]
impl MemSource {
	pub(crate) fn new(bytes: Vec<u8>) -> Self {
		Self(bytes)
	}
}

#[cfg(test)]
impl SectorSource for MemSource {
	fn logical_sectors(&self) -> u64 {
		(self.0.len() as u64).div_ceil(SECTOR_U64)
	}

	fn read_sector(&mut self, lba: u64, buf: &mut [u8; SECTOR]) -> Result<(), DiscError> {
		let start = usize::try_from(lba.saturating_mul(SECTOR_U64)).unwrap_or(usize::MAX);
		let chunk = start
			.checked_add(SECTOR)
			.and_then(|end| self.0.get(start..end))
			.ok_or(DiscError::MalformedIso(
				"extent beyond the end of the image",
			))?;
		buf.copy_from_slice(chunk);
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Write;

	fn file_with(bytes: &[u8]) -> File {
		let mut f = tempfile::tempfile().unwrap();
		f.write_all(bytes).unwrap();
		f
	}

	#[test]
	fn open_detects_by_content_not_name() {
		let mut chd = file_with(b"MComprHD\0\0\0\0");
		assert_eq!(detect_format(&mut chd).unwrap(), Detected::Chd);
		let mut iso = vec![0u8; 17 * SECTOR];
		iso[16 * SECTOR + 1..16 * SECTOR + 6].copy_from_slice(b"CD001");
		assert_eq!(detect_format(&mut file_with(&iso)).unwrap(), Detected::Iso);
	}

	#[test]
	fn open_rejects_raw_dump_and_garbage() {
		let mut raw = vec![0u8; 17 * 2352 + 64];
		raw[..12].copy_from_slice(&SYNC);
		raw[16 * 2352 + 25..16 * 2352 + 30].copy_from_slice(b"CD001");
		let e = detect_format(&mut file_with(&raw)).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-002"));
		assert!(e.to_string().contains("raw"));
		let e = detect_format(&mut file_with(b"hello")).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-002"));
	}

	#[test]
	fn open_iso_source_bounds_reads() {
		let mut src = IsoSource::new(file_with(&vec![7u8; SECTOR + 10]), (SECTOR + 10) as u64);
		assert_eq!(src.logical_sectors(), 2);
		let mut buf = [0u8; SECTOR];
		src.read_sector(0, &mut buf).unwrap();
		assert_eq!(buf[0], 7);
		assert_eq!(
			src.read_sector(1, &mut buf).unwrap_err().code(),
			Some("RF-DISC-004")
		);
		assert_eq!(
			src.read_sector(2, &mut buf).unwrap_err().code(),
			Some("RF-DISC-004")
		);
	}
}
