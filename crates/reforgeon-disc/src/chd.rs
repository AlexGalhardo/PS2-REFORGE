//! CHD container: logical 2048-byte sectors decoded from hunks.
//!
//! The pinned `chd` crate does the decoding; this module bounds what it is allowed to do
//! (header checks before any hunk is decoded, bounded cache) and maps its errors.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use chd::Chd;
use chd::header::{Header, Version};
use chd::map::{CompressionTypeV5, MapEntry};
use chd::metadata::KnownMetadata;

use crate::error::DiscError;
use crate::limits::DiscLimits;
use crate::source::{SECTOR, SECTOR_BYTES, SectorSource};

const DVD_UNIT: u32 = 2048;
const CD_FRAME: u32 = 2448;
const MAX_METADATA_ENTRIES: usize = 256;

/// Where the 2048 data bytes of a logical sector sit inside a stored unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Geometry {
	/// Bytes per stored unit: 2048 for DVD-style, 2448 for CD-style frames.
	unit_bytes: usize,
	/// Offset of the 2048 data bytes inside a unit.
	data_offset: usize,
	/// Number of logical sectors.
	sectors: u64,
	hunk_bytes: usize,
}

/// Bounded least-recently-used cache of decoded hunks.
struct HunkCache {
	entries: HashMap<u32, (u64, Vec<u8>)>,
	capacity: usize,
	clock: u64,
	#[cfg(test)]
	peak: usize,
}

impl HunkCache {
	fn new(cache_bytes: u64, hunk_bytes: usize) -> Self {
		let capacity = usize::try_from(cache_bytes / (hunk_bytes.max(1) as u64)).unwrap_or(0);
		Self {
			entries: HashMap::new(),
			capacity,
			clock: 0,
			#[cfg(test)]
			peak: 0,
		}
	}

	fn get(&mut self, hunk: u32) -> Option<&[u8]> {
		self.clock += 1;
		let stamp = self.clock;
		let entry = self.entries.get_mut(&hunk)?;
		entry.0 = stamp;
		Some(entry.1.as_slice())
	}

	fn insert(&mut self, hunk: u32, data: Vec<u8>) {
		if self.capacity == 0 {
			return;
		}
		if self.entries.len() >= self.capacity {
			let oldest = self
				.entries
				.iter()
				.min_by_key(|(_, (stamp, _))| *stamp)
				.map(|(k, _)| *k);
			if let Some(k) = oldest {
				self.entries.remove(&k);
			}
		}
		self.clock += 1;
		self.entries.insert(hunk, (self.clock, data));
		#[cfg(test)]
		{
			self.peak = self.peak.max(self.entries.len());
		}
	}
}

/// A CHD file seen as logical 2048-byte sectors.
pub struct ChdSource {
	chd: Chd<File>,
	geometry: Geometry,
	cache: HunkCache,
	compressed: Vec<u8>,
	file_size: u64,
	#[cfg(test)]
	decodes: usize,
}

fn decode_error(err: &chd::Error) -> DiscError {
	match err {
		chd::Error::UnsupportedFormat | chd::Error::RequiresParent | chd::Error::InvalidParent => {
			DiscError::UnsupportedFormat("CHD version, codec or parent is not supported")
		}
		_ => DiscError::ChdDecode("the CHD could not be decoded"),
	}
}

/// Value of `KEY:` in a CD track metadata text, for example `TYPE:MODE1_RAW`.
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
	text.split_whitespace()
		.find_map(|w| w.strip_prefix(key)?.strip_prefix(':'))
}

fn cd_geometry(text: &str, hunk_bytes: usize) -> Result<Geometry, DiscError> {
	if field(text, "TRACK") != Some("1") {
		return Err(DiscError::UnsupportedFormat(
			"the first CD track is not described",
		));
	}
	let data_offset = match field(text, "TYPE") {
		Some("MODE1" | "MODE2_FORM1") => 0,
		Some("MODE1_RAW") => 16,
		Some("MODE2_RAW") => 24,
		_ => {
			return Err(DiscError::UnsupportedFormat(
				"the first CD track is not a data track",
			));
		}
	};
	let frames = field(text, "FRAMES")
		.and_then(|f| f.parse::<u64>().ok())
		.ok_or(DiscError::ChdDecode("CD track metadata has no frame count"))?;
	Ok(Geometry {
		unit_bytes: CD_FRAME as usize,
		data_offset,
		sectors: frames,
		hunk_bytes,
	})
}

const CHD_V5_HEADER: usize = 124;
const CHD_MAP_HEADER: u64 = 16;

fn be32(raw: &[u8], at: usize) -> Option<u32> {
	Some(u32::from_be_bytes(raw.get(at..at + 4)?.try_into().ok()?))
}

fn be64(raw: &[u8], at: usize) -> Option<u64> {
	Some(u64::from_be_bytes(raw.get(at..at + 8)?.try_into().ok()?))
}

/// Validates the raw V5 header and map header from a fixed-size buffer.
///
/// The `chd` crate sizes allocations from these fields (`map length`) and adds to them
/// without overflow checks (`logical_bytes + hunk_bytes`), so everything it would trust is
/// bounded here, before it sees the file.
fn preflight(file: &mut File, file_size: u64, limits: &DiscLimits) -> Result<(), DiscError> {
	const MAP_BEYOND: DiscError = DiscError::ChdDecode("the CHD map extends beyond the file");
	const SHORT: DiscError = DiscError::ChdDecode("the CHD header is truncated");
	let mut raw = [0u8; CHD_V5_HEADER];
	file.seek(SeekFrom::Start(0))
		.map_err(|e| DiscError::io(&e, "reading the CHD header"))?;
	let mut filled = 0;
	while filled < raw.len() {
		let n = file
			.read(&mut raw[filled..])
			.map_err(|e| DiscError::io(&e, "reading the CHD header"))?;
		if n == 0 {
			break;
		}
		filled += n;
	}
	let raw = &raw[..filled];
	if raw.get(..8) != Some(b"MComprHD") {
		return Err(DiscError::ChdDecode("the CHD magic is missing"));
	}
	match be32(raw, 12).ok_or(SHORT)? {
		5 => {}
		1..=4 => {
			return Err(DiscError::UnsupportedFormat(
				"only CHD version 5 is supported",
			));
		}
		_ => return Err(DiscError::ChdDecode("the CHD version is unknown")),
	}
	if raw.len() < CHD_V5_HEADER || be32(raw, 8) != Some(124) {
		return Err(DiscError::ChdDecode("the CHD header length is wrong"));
	}
	let compressor = be32(raw, 16).ok_or(SHORT)?;
	let logical = be64(raw, 32).ok_or(SHORT)?;
	let map_offset = be64(raw, 40).ok_or(SHORT)?;
	let hunk_bytes = be32(raw, 56).ok_or(SHORT)?;
	let unit_bytes = be32(raw, 60).ok_or(SHORT)?;
	if hunk_bytes > limits.max_chd_hunk_bytes {
		return Err(DiscError::LimitExceeded("CHD hunk size exceeds the limit"));
	}
	if logical > limits.max_logical_bytes {
		return Err(DiscError::LimitExceeded(
			"CHD logical size exceeds the limit",
		));
	}
	if hunk_bytes < DVD_UNIT || unit_bytes == 0 || hunk_bytes % unit_bytes != 0 {
		return Err(DiscError::ChdDecode("the CHD geometry is impossible"));
	}
	let hunk_count = logical.div_ceil(u64::from(hunk_bytes));
	if hunk_count > file_size || map_offset > file_size {
		return Err(DiscError::ChdDecode("the CHD geometry is impossible"));
	}
	if compressor == 0 {
		let need = hunk_count.checked_mul(4).ok_or(MAP_BEYOND)?;
		if need > file_size - map_offset {
			return Err(MAP_BEYOND);
		}
	} else {
		let start_end = map_offset.checked_add(CHD_MAP_HEADER).ok_or(MAP_BEYOND)?;
		if start_end > file_size {
			return Err(MAP_BEYOND);
		}
		let mut head = [0u8; 4];
		file.seek(SeekFrom::Start(map_offset))
			.and_then(|_| file.read_exact(&mut head))
			.map_err(|e| DiscError::io(&e, "reading the CHD map header"))?;
		let end = start_end
			.checked_add(u64::from(u32::from_be_bytes(head)))
			.ok_or(MAP_BEYOND)?;
		if end > file_size {
			return Err(MAP_BEYOND);
		}
	}
	file.seek(SeekFrom::Start(0))
		.map_err(|e| DiscError::io(&e, "reading the CHD header"))?;
	Ok(())
}

impl ChdSource {
	/// Opens `file` as a CHD, checking the header against `limits` before decoding anything.
	///
	/// Byte-size limits are first lowered to their hard ceilings (see [`DiscLimits::clamped`]).
	///
	/// # Errors
	///
	/// `RF-DISC-001` when the file cannot be read, `RF-DISC-002` for a CHD version, parent or
	/// codec that is not supported, `RF-DISC-005` for a header, map or hunk that cannot be decoded,
	/// `RF-DISC-007` when a size or hunk limit is exceeded.
	pub fn open(mut file: File, limits: &DiscLimits) -> Result<Self, DiscError> {
		let limits = &limits.clamped();
		let file_size = file
			.metadata()
			.map_err(|e| DiscError::io(&e, "reading image metadata"))?
			.len();
		preflight(&mut file, file_size, limits)?;
		let header = Header::try_read_header(&mut file).map_err(|e| decode_error(&e))?;
		if !matches!(header.version(), Version::ChdV5) {
			return Err(DiscError::UnsupportedFormat(
				"only CHD version 5 is supported",
			));
		}
		if header.has_parent() {
			return Err(DiscError::UnsupportedFormat(
				"CHD files with a parent are not supported",
			));
		}
		let (hunk_bytes, unit_bytes) = (header.hunk_size(), header.unit_bytes());
		if hunk_bytes > limits.max_chd_hunk_bytes {
			return Err(DiscError::LimitExceeded("CHD hunk size exceeds the limit"));
		}
		if header.logical_bytes() > limits.max_logical_bytes {
			return Err(DiscError::LimitExceeded(
				"CHD logical size exceeds the limit",
			));
		}
		if hunk_bytes < DVD_UNIT
			|| unit_bytes == 0
			|| hunk_bytes % unit_bytes != 0
			|| u64::from(header.hunk_count()) > file_size
		{
			return Err(DiscError::ChdDecode("the CHD geometry is impossible"));
		}
		let hunk_len = hunk_bytes as usize;
		let mut chd = Chd::open(file, None).map_err(|e| decode_error(&e))?;
		let refs = chd
			.metadata_refs()
			.take(MAX_METADATA_ENTRIES)
			.collect::<Result<Vec<_>, _>>()
			.map_err(|e| decode_error(&e))?;
		let cd_text = refs
			.iter()
			.find(|m| {
				let tag = chd::metadata::MetadataTag::metatag(*m);
				tag == KnownMetadata::CdRomTrack2 as u32 || tag == KnownMetadata::CdRomTrack as u32
			})
			.map(|m| m.read(chd.inner()));
		let geometry = match cd_text {
			Some(Ok(meta)) => {
				if unit_bytes != CD_FRAME {
					return Err(DiscError::ChdDecode(
						"CD-style CHD with an unexpected unit size",
					));
				}
				let text = String::from_utf8_lossy(&meta.value).into_owned();
				let mut g = cd_geometry(&text, hunk_len)?;
				let stored = u64::from(header.hunk_count()) * u64::from(hunk_bytes / unit_bytes);
				g.sectors = g.sectors.min(stored);
				g
			}
			Some(Err(e)) => return Err(decode_error(&e)),
			None => {
				if unit_bytes != DVD_UNIT {
					return Err(DiscError::ChdDecode(
						"DVD-style CHD with an unexpected unit size",
					));
				}
				Geometry {
					unit_bytes: DVD_UNIT as usize,
					data_offset: 0,
					sectors: header.logical_bytes() / u64::from(DVD_UNIT),
					hunk_bytes: hunk_len,
				}
			}
		};
		Ok(Self {
			chd,
			geometry,
			cache: HunkCache::new(limits.chd_cache_bytes, hunk_len),
			compressed: Vec::new(),
			file_size,
			#[cfg(test)]
			decodes: 0,
		})
	}

	/// Resolves a SELF entry to the hunk that actually holds the data.
	///
	/// `chd` 0.4.0 resolves a SELF entry by recursing with no depth limit, so a map whose entry
	/// points at itself or at a cycle overflows the stack (BUG-001). Only a single backward hop is
	/// accepted: the target must be an earlier hunk that is not itself a SELF entry. The `chd`
	/// writer and chdman never chain SELF entries, and a chain would cost one map step per hop on
	/// every uncached read (quadratic over a crafted map).
	fn resolve_self(&self, hunk: u32) -> Result<u32, DiscError> {
		const BAD: DiscError = DiscError::ChdDecode("a hunk has an invalid self reference");
		let map = self.chd.map();
		let Some(MapEntry::V5Compressed(e)) = map.get_entry(hunk as usize) else {
			return Ok(hunk);
		};
		match e.hunk_type() {
			Ok(CompressionTypeV5::CompressionSelf) => {
				let target = u32::try_from(e.block_offset()).map_err(|_| BAD)?;
				if target >= hunk {
					return Err(BAD);
				}
				if let Some(MapEntry::V5Compressed(t)) = map.get_entry(target as usize)
					&& matches!(
						t.hunk_type(),
						Ok(CompressionTypeV5::CompressionSelf
							| CompressionTypeV5::CompressionSelf0
							| CompressionTypeV5::CompressionSelf1)
					) {
					return Err(BAD);
				}
				Ok(target)
			}
			// Defensive: chd expands SELF0/SELF1 to SELF while it reads the map, so these should
			// never surface; reject them rather than guess if a variant ever does.
			Ok(CompressionTypeV5::CompressionSelf0 | CompressionTypeV5::CompressionSelf1) => {
				Err(BAD)
			}
			_ => Ok(hunk),
		}
	}

	fn decode_hunk(&mut self, requested: u32) -> Result<Vec<u8>, DiscError> {
		let hunk = self.resolve_self(requested)?;
		let stored_end = match self.chd.map().get_entry(hunk as usize) {
			Some(MapEntry::V5Compressed(e)) => {
				e.block_offset().checked_add(u64::from(e.block_size()))
			}
			Some(MapEntry::V5Uncompressed(e)) => {
				e.block_offset().checked_add(u64::from(e.block_size()))
			}
			_ => None,
		};
		if stored_end.is_none_or(|end| end > self.file_size) {
			return Err(DiscError::ChdDecode("a hunk lies outside the file"));
		}
		#[cfg(test)]
		{
			self.decodes += 1;
		}
		let mut out = vec![0u8; self.geometry.hunk_bytes];
		let mut h = self.chd.hunk(hunk).map_err(|e| decode_error(&e))?;
		h.read_hunk_in(&mut self.compressed, &mut out)
			.map_err(|e| match e {
				chd::Error::ReadError => DiscError::Io {
					kind: std::io::ErrorKind::Other,
					context: "reading a CHD hunk",
				},
				other => decode_error(&other),
			})?;
		Ok(out)
	}
}

#[cfg(test)]
impl ChdSource {
	fn cache_peak(&self) -> usize {
		self.cache.peak
	}

	fn cache_capacity(&self) -> usize {
		self.cache.capacity
	}
}

impl SectorSource for ChdSource {
	fn logical_sectors(&self) -> u64 {
		self.geometry.sectors
	}

	fn read_sector(&mut self, lba: u64, buf: &mut [u8; SECTOR_BYTES]) -> Result<(), DiscError> {
		if lba >= self.geometry.sectors {
			return Err(DiscError::MalformedIso(
				"extent beyond the end of the image",
			));
		}
		let g = self.geometry;
		let pos = lba
			.checked_mul(g.unit_bytes as u64)
			.and_then(|p| p.checked_add(g.data_offset as u64))
			.ok_or(DiscError::ChdDecode("sector position overflows"))?;
		let hunk = u32::try_from(pos / g.hunk_bytes as u64)
			.map_err(|_| DiscError::ChdDecode("hunk index overflows"))?;
		let within = usize::try_from(pos % g.hunk_bytes as u64)
			.map_err(|_| DiscError::ChdDecode("hunk offset overflows"))?;
		let range = within..within + SECTOR;
		if let Some(data) = self.cache.get(hunk) {
			buf.copy_from_slice(
				data.get(range)
					.ok_or(DiscError::ChdDecode("sector crosses a hunk boundary"))?,
			);
			return Ok(());
		}
		let data = self.decode_hunk(hunk)?;
		buf.copy_from_slice(
			data.get(range)
				.ok_or(DiscError::ChdDecode("sector crosses a hunk boundary"))?,
		);
		self.cache.insert(hunk, data);
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::image::{DiscImage, ImageFormat};
	use crate::test_support::{CdTrack, ChdCorruption, ChdWriter, IsoBuilder};
	use sha2::Digest;
	use std::path::PathBuf;
	use std::sync::atomic::AtomicBool;

	fn open(chd: &ChdWriter, dir: &tempfile::TempDir) -> Result<DiscImage, DiscError> {
		let p: PathBuf = dir.path().join("disc.iso");
		chd.write_to(&p).unwrap();
		DiscImage::open(&p, &DiscLimits::default())
	}

	#[test]
	fn chd_identity_matches_the_plain_iso() {
		let dir = tempfile::tempdir().unwrap();
		let iso = IsoBuilder::new()
			.serial("SLES_500.01")
			.boot_bytes(vec![4; 9000])
			.build();
		let plain = dir.path().join("plain.iso");
		std::fs::write(&plain, &iso).unwrap();
		let want = DiscImage::open(&plain, &DiscLimits::default())
			.unwrap()
			.identify()
			.unwrap();
		for per_hunk in [1, 2, 3, 16] {
			let image = open(&ChdWriter::new(iso.clone()).units_per_hunk(per_hunk), &dir).unwrap();
			assert_eq!(image.format(), ImageFormat::Chd);
			let got = image.identify().unwrap();
			assert_eq!(got.image_format, ImageFormat::Chd);
			assert_ne!(got.image_size_bytes, want.image_size_bytes);
			let strip = |mut i: crate::identity::Identity| {
				i.image_format = ImageFormat::Iso;
				i.image_size_bytes = 0;
				i
			};
			assert_eq!(strip(got), strip(want.clone()), "units per hunk {per_hunk}");
			assert_eq!(
				image.read_file("SLES_500.01", 1 << 20).unwrap(),
				vec![4; 9000]
			);
		}
	}

	#[test]
	fn chd_with_a_parent_is_unsupported() {
		let dir = tempfile::tempdir().unwrap();
		let w = ChdWriter::new(IsoBuilder::new().build()).corrupt(ChdCorruption::Parent);
		assert_eq!(open(&w, &dir).err().unwrap().code(), Some("RF-DISC-002"));
	}

	#[test]
	fn chd_oversize_hunk_is_a_limit_error() {
		let dir = tempfile::tempdir().unwrap();
		let w = ChdWriter::new(IsoBuilder::new().build()).corrupt(ChdCorruption::OversizeHunk);
		assert_eq!(open(&w, &dir).err().unwrap().code(), Some("RF-DISC-007"));
	}

	#[test]
	fn chd_logical_size_limit_is_checked_before_decoding() {
		let dir = tempfile::tempdir().unwrap();
		let p = dir.path().join("big.iso");
		ChdWriter::new(IsoBuilder::new().build())
			.write_to(&p)
			.unwrap();
		let tight = DiscLimits {
			max_logical_bytes: 4096,
			..DiscLimits::default()
		};
		assert_eq!(
			DiscImage::open(&p, &tight).err().unwrap().code(),
			Some("RF-DISC-007")
		);
	}

	#[test]
	fn chd_huge_compressed_map_is_rejected_before_chd_allocates() {
		let dir = tempfile::tempdir().unwrap();
		let w = ChdWriter::new(IsoBuilder::new().build()).corrupt(ChdCorruption::HugeCompressedMap);
		let start = std::time::Instant::now();
		let e = open(&w, &dir).err().unwrap();
		assert!(start.elapsed() < std::time::Duration::from_secs(2));
		assert_eq!(e.code(), Some("RF-DISC-005"));
		assert!(e.to_string().contains("map extends beyond"), "{e}");
	}

	#[test]
	fn chd_overflowing_logical_size_is_a_coded_error() {
		let dir = tempfile::tempdir().unwrap();
		let w = ChdWriter::new(IsoBuilder::new().build()).corrupt(ChdCorruption::HugeLogicalBytes);
		let e = open(&w, &dir).err().unwrap();
		assert_eq!(e.code(), Some("RF-DISC-007"));
	}

	#[test]
	fn chd_impossible_map_is_rf_disc_005() {
		let dir = tempfile::tempdir().unwrap();
		let w = ChdWriter::new(IsoBuilder::new().build()).corrupt(ChdCorruption::ImpossibleMap);
		assert_eq!(open(&w, &dir).err().unwrap().code(), Some("RF-DISC-005"));
	}

	#[test]
	fn chd_truncated_hunk_is_rf_disc_005_when_read() {
		let dir = tempfile::tempdir().unwrap();
		let w = ChdWriter::new(IsoBuilder::new().build()).corrupt(ChdCorruption::TruncatedHunks);
		let image = open(&w, &dir).unwrap();
		let e = image.read_file("SLUS_216.72", 1 << 20).unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-005"));
	}

	fn self_ref_image(refs: &[(usize, usize)]) -> (Vec<u8>, ChdWriter) {
		let iso = IsoBuilder::new().build();
		let mut w = ChdWriter::new(iso.clone());
		for &(h, t) in refs {
			w = w.self_reference(h, t);
		}
		(iso, w)
	}

	// BUG-001: chd 0.4.0 follows SELF entries recursively without a limit, so before the
	// wrapper checked them the first tests below overflowed the stack and aborted the binary.
	#[test]
	fn chd_self_reference_to_itself_is_rf_disc_005() {
		let dir = tempfile::tempdir().unwrap();
		let (_, w) = self_ref_image(&[(8, 8)]);
		assert_eq!(open(&w, &dir).err().unwrap().code(), Some("RF-DISC-005"));
	}

	#[test]
	fn chd_self_reference_cycle_is_rf_disc_005() {
		let dir = tempfile::tempdir().unwrap();
		let (_, w) = self_ref_image(&[(8, 9), (9, 8)]);
		assert_eq!(open(&w, &dir).err().unwrap().code(), Some("RF-DISC-005"));
	}

	#[test]
	fn chd_self_reference_to_a_later_hunk_is_rf_disc_005_on_export() {
		let dir = tempfile::tempdir().unwrap();
		let (_, w) = self_ref_image(&[(2, 3)]);
		let image = open(&w, &dir).unwrap();
		let e = image
			.export_iso(&mut Vec::new(), &mut |_, _| {}, &AtomicBool::new(false))
			.unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-005"));
	}

	#[test]
	fn chd_self_reference_chain_of_two_hops_is_rf_disc_005_on_export() {
		let dir = tempfile::tempdir().unwrap();
		let (_, w) = self_ref_image(&[(1, 0), (2, 1)]);
		let image = open(&w, &dir).unwrap();
		let e = image
			.export_iso(&mut Vec::new(), &mut |_, _| {}, &AtomicBool::new(false))
			.unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-005"));
	}

	#[test]
	fn chd_several_self_references_to_one_stored_hunk_still_read() {
		let dir = tempfile::tempdir().unwrap();
		let (iso, w) = self_ref_image(&[(1, 0), (2, 0), (3, 0)]);
		let image = open(&w, &dir).unwrap();
		let mut out = Vec::new();
		image
			.export_iso(&mut out, &mut |_, _| {}, &AtomicBool::new(false))
			.unwrap();
		assert_eq!(out, iso);
	}

	#[test]
	fn chd_sha256_covers_the_chd_file() {
		let dir = tempfile::tempdir().unwrap();
		let w = ChdWriter::new(IsoBuilder::new().build());
		let image = open(&w, &dir).unwrap();
		let got = image
			.sha256(&mut |_, _| {}, &std::sync::atomic::AtomicBool::new(false))
			.unwrap();
		let mut h = sha2::Sha256::new();
		h.update(w.build());
		assert_eq!(got, crate::hash::Sha256Hex::from_digest(&h.finalize()));
	}

	#[test]
	fn chd_cd_identifies_both_track_layouts_like_the_plain_iso() {
		let dir = tempfile::tempdir().unwrap();
		let iso = IsoBuilder::new().boot_bytes(vec![6; 7000]).build();
		let plain = dir.path().join("plain.iso");
		std::fs::write(&plain, &iso).unwrap();
		let want = DiscImage::open(&plain, &DiscLimits::default())
			.unwrap()
			.identify()
			.unwrap();
		for track in [CdTrack::Mode1Raw, CdTrack::Mode2Raw] {
			let image = open(&ChdWriter::new(iso.clone()).cd_style(track), &dir).unwrap();
			assert_eq!(image.logical_sectors(), (iso.len() / 2048) as u64);
			let mut got = image.identify().unwrap();
			got.image_format = ImageFormat::Iso;
			got.image_size_bytes = want.image_size_bytes;
			assert_eq!(got, want, "{track:?}");
			assert_eq!(
				image.read_file("SLUS_216.72", 1 << 20).unwrap(),
				vec![6; 7000]
			);
		}
	}

	#[test]
	fn chd_cd_export_equals_the_source_iso() {
		let dir = tempfile::tempdir().unwrap();
		let iso = IsoBuilder::new().file("A.BIN", vec![9; 50_000]).build();
		for w in [
			ChdWriter::new(iso.clone()).cd_style(CdTrack::Mode2Raw),
			ChdWriter::new(iso.clone())
				.cd_style(CdTrack::Mode1Raw)
				.units_per_hunk(3),
			ChdWriter::new(iso.clone()),
		] {
			let image = open(&w, &dir).unwrap();
			let mut out = Vec::new();
			let mut last = (0, 0);
			let report = image
				.export_iso(&mut out, &mut |a, b| last = (a, b), &AtomicBool::new(false))
				.unwrap();
			assert_eq!(out, iso);
			assert_eq!(report.bytes_written, iso.len() as u64);
			assert_eq!(last, (iso.len() as u64, iso.len() as u64));
			let mut h = sha2::Sha256::new();
			h.update(&iso);
			assert_eq!(
				report.sha256,
				crate::hash::Sha256Hex::from_digest(&h.finalize())
			);
		}
	}

	#[test]
	fn chd_export_reports_decode_errors_with_their_own_code() {
		let dir = tempfile::tempdir().unwrap();
		let w = ChdWriter::new(IsoBuilder::new().build()).corrupt(ChdCorruption::TruncatedHunks);
		let image = open(&w, &dir).unwrap();
		let e = image
			.export_iso(&mut Vec::new(), &mut |_, _| {}, &AtomicBool::new(false))
			.unwrap_err();
		assert_eq!(e.code(), Some("RF-DISC-005"));
	}

	#[test]
	fn chd_cd_rejects_non_data_tracks_and_bad_metadata() {
		assert!(cd_geometry("TRACK:1 TYPE:AUDIO FRAMES:10", 19584).is_err());
		assert!(cd_geometry("TRACK:2 TYPE:MODE1_RAW FRAMES:10", 19584).is_err());
		assert!(cd_geometry("TRACK:1 TYPE:MODE1_RAW", 19584).is_err());
		let g = cd_geometry("TRACK:1 TYPE:MODE2_RAW SUBTYPE:NONE FRAMES:42", 19584).unwrap();
		assert_eq!((g.data_offset, g.sectors, g.unit_bytes), (24, 42, 2448));
	}

	#[test]
	fn chd_cd_cache_never_exceeds_its_bound_and_serves_repeats() {
		let dir = tempfile::tempdir().unwrap();
		let iso = IsoBuilder::new().boot_bytes(vec![1; 200_000]).build();
		let p = dir.path().join("c.chd");
		ChdWriter::new(iso.clone()).write_to(&p).unwrap();
		let limits = DiscLimits {
			chd_cache_bytes: 3 * 4096,
			..DiscLimits::default()
		};
		let mut src = ChdSource::open(std::fs::File::open(&p).unwrap(), &limits).unwrap();
		assert_eq!(src.cache_capacity(), 3);
		let mut buf = [0u8; SECTOR];
		for lba in (0..src.logical_sectors()).chain(0..src.logical_sectors()) {
			src.read_sector(lba, &mut buf).unwrap();
			let start = usize::try_from(lba).unwrap() * SECTOR;
			assert_eq!(&buf[..], &iso[start..start + SECTOR], "sector {lba}");
			assert!(src.cache_peak() <= src.cache_capacity());
		}
		assert_eq!(src.cache_peak(), 3);
		let before = src.decodes;
		src.read_sector(src.logical_sectors() - 1, &mut buf)
			.unwrap();
		src.read_sector(src.logical_sectors() - 1, &mut buf)
			.unwrap();
		assert_eq!(
			src.decodes, before,
			"most recent hunk is served from the cache"
		);
		let zero = DiscLimits {
			chd_cache_bytes: 0,
			..DiscLimits::default()
		};
		let mut src = ChdSource::open(std::fs::File::open(&p).unwrap(), &zero).unwrap();
		src.read_sector(16, &mut buf).unwrap();
		src.read_sector(16, &mut buf).unwrap();
		assert_eq!(src.cache_peak(), 0);
	}
}
