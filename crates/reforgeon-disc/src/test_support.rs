//! Synthetic disc image builders for tests (feature `test-support`).
//!
//! Nothing here reads real discs; every byte is produced from the builder inputs.

use std::io;
use std::path::Path;

use crate::title_id::ConsoleId;

/// Size of a logical sector.
pub const SECTOR: usize = 2048;

/// A console that does not exist and is not registered, for tests that prove the container API
/// and the `Console` trait do not depend on one console.
pub const FAKE_CONSOLE: ConsoleId = ConsoleId::unregistered("fake");
const FIRST_FREE_SECTOR: usize = 18;
const CRLF: &str = "\r\n";

fn u32_of(v: usize) -> u32 {
	u32::try_from(v).unwrap_or(u32::MAX)
}

fn both32(v: u32) -> [u8; 8] {
	let (l, b) = (v.to_le_bytes(), v.to_be_bytes());
	[l[0], l[1], l[2], l[3], b[0], b[1], b[2], b[3]]
}

fn both16(v: u16) -> [u8; 4] {
	let (l, b) = (v.to_le_bytes(), v.to_be_bytes());
	[l[0], l[1], b[0], b[1]]
}

/// Deterministic pseudo-random bytes (xorshift), so fixtures are reproducible.
#[must_use]
pub fn deterministic_bytes(seed: u64, len: usize) -> Vec<u8> {
	let mut state = seed | 1;
	let mut out = Vec::with_capacity(len);
	while out.len() < len {
		state ^= state << 13;
		state ^= state >> 7;
		state ^= state << 17;
		out.extend_from_slice(&state.to_le_bytes());
	}
	out.truncate(len);
	out
}

/// Ways to damage an otherwise valid image, for malformed-input tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corruption {
	/// The big-endian half of the volume space size disagrees with the little-endian half.
	EndianMismatch,
	/// The logical block size is 4096 instead of 2048.
	BlockSize4096,
	/// Volume descriptors run past any sane bound without a terminator.
	MissingTerminator,
	/// The primary volume descriptor is turned into a supplementary one.
	NoPrimaryVolume,
	/// Directories `LOOP` (the root again) and `SUB/BACK` (the root again).
	DirectoryLoop,
	/// The boot file's extent lies beyond the end of the image.
	ExtentBeyondEnd,
	/// Adds this many empty files to the root directory.
	ManyEntries(u32),
	/// Adds root files whose names hold a slash, a backslash, NUL and a control byte, plus `GOOD.TXT`.
	SeparatorNames,
	/// The root directory extent is this many sectors longer, all zero (zero-length records).
	ZeroRecordStorm(u32),
}

#[derive(Debug, Clone, Default)]
struct Node {
	name: String,
	files: Vec<(String, Vec<u8>)>,
	dirs: Vec<Node>,
	/// Names of entries that are directory records pointing back at the root.
	loops: Vec<String>,
}

/// Builds a valid ISO 9660 image holding `SYSTEM.CNF` and a boot file.
#[derive(Debug, Clone)]
pub struct IsoBuilder {
	serial: String,
	version: Option<String>,
	video_mode: Option<String>,
	boot_bytes: Vec<u8>,
	include_boot: bool,
	include_cnf: bool,
	cnf_override: Option<Vec<u8>>,
	volume_id: String,
	sector_count: usize,
	root: Node,
	corruptions: Vec<Corruption>,
}

impl Default for IsoBuilder {
	fn default() -> Self {
		Self::new()
	}
}

impl IsoBuilder {
	/// A builder with serial `SLUS_216.72`, version `1.00`, mode `NTSC` and a 4 KiB boot file.
	#[must_use]
	pub fn new() -> Self {
		Self {
			serial: "SLUS_216.72".to_owned(),
			version: Some("1.00".to_owned()),
			video_mode: Some("NTSC".to_owned()),
			boot_bytes: deterministic_bytes(0x5eed, 4096),
			include_boot: true,
			include_cnf: true,
			cnf_override: None,
			volume_id: "SYNTHETIC".to_owned(),
			sector_count: 0,
			root: Node::default(),
			corruptions: Vec::new(),
		}
	}

	/// Boot file name as written in `SYSTEM.CNF`, for example `SLES_500.01`.
	#[must_use]
	pub fn serial(mut self, serial: &str) -> Self {
		serial.clone_into(&mut self.serial);
		self
	}

	/// `VER` value, or `None` to omit the line.
	#[must_use]
	pub fn version(mut self, version: Option<&str>) -> Self {
		self.version = version.map(str::to_owned);
		self
	}

	/// `VMODE` value, or `None` to omit the line.
	#[must_use]
	pub fn video_mode(mut self, mode: Option<&str>) -> Self {
		self.video_mode = mode.map(str::to_owned);
		self
	}

	/// Content of the boot executable.
	#[must_use]
	pub fn boot_bytes(mut self, bytes: Vec<u8>) -> Self {
		self.boot_bytes = bytes;
		self
	}

	/// Leaves the boot executable out of the image.
	#[must_use]
	pub fn without_boot_file(mut self) -> Self {
		self.include_boot = false;
		self
	}

	/// Leaves `SYSTEM.CNF` out of the image.
	#[must_use]
	pub fn without_system_cnf(mut self) -> Self {
		self.include_cnf = false;
		self
	}

	/// Replaces the whole `SYSTEM.CNF` content with raw bytes.
	#[must_use]
	pub fn system_cnf_bytes(mut self, bytes: Vec<u8>) -> Self {
		self.cnf_override = Some(bytes);
		self
	}

	/// Volume identifier (written as is, truncated to 32 bytes).
	#[must_use]
	pub fn volume_id(mut self, id: &str) -> Self {
		id.clone_into(&mut self.volume_id);
		self
	}

	/// Minimum image size in sectors; the image is zero-padded up to it.
	#[must_use]
	pub fn sector_count(mut self, sectors: usize) -> Self {
		self.sector_count = sectors;
		self
	}

	/// Applies a corruption after the image is built; may be called repeatedly.
	#[must_use]
	pub fn corrupt(mut self, kind: Corruption) -> Self {
		self.corruptions.push(kind);
		self
	}

	/// Adds a file to the root directory. The name is stored as given plus `;1`.
	#[must_use]
	pub fn file(self, name: &str, bytes: Vec<u8>) -> Self {
		self.file_in(&[], name, bytes)
	}

	/// Adds a file below the given directory chain, creating directories as needed.
	#[must_use]
	pub fn file_in(mut self, dirs: &[&str], name: &str, bytes: Vec<u8>) -> Self {
		let mut node = &mut self.root;
		for d in dirs {
			let idx = if let Some(i) = node.dirs.iter().position(|n| n.name == *d) {
				i
			} else {
				node.dirs.push(Node {
					name: (*d).to_owned(),
					..Node::default()
				});
				node.dirs.len() - 1
			};
			let Some(next) = node.dirs.get_mut(idx) else {
				return self;
			};
			node = next;
		}
		node.files.push((name.to_owned(), bytes));
		self
	}

	fn system_cnf(&self) -> Vec<u8> {
		if let Some(raw) = &self.cnf_override {
			return raw.clone();
		}
		let mut text = format!("BOOT2 = cdrom0:\\{};1\r\n", self.serial);
		for (key, val) in [("VER", &self.version), ("VMODE", &self.video_mode)] {
			if let Some(v) = val {
				text.extend([key, " = ", v.as_str(), CRLF]);
			}
		}
		text.into_bytes()
	}

	/// Produces the image bytes.
	#[must_use]
	pub fn build(&self) -> Vec<u8> {
		let mut root = self.root.clone();
		let mut broken_boot = false;
		let mut storm = 0usize;
		for c in &self.corruptions {
			match *c {
				Corruption::DirectoryLoop => {
					root.loops.push("LOOP".to_owned());
					root.dirs.push(Node {
						name: "SUB".to_owned(),
						loops: vec!["BACK".to_owned()],
						..Node::default()
					});
				}
				Corruption::ExtentBeyondEnd => broken_boot = true,
				Corruption::ZeroRecordStorm(n) => storm = n as usize,
				Corruption::ManyEntries(n) => {
					for i in 0..n {
						root.files.push((format!("E{i:07}"), Vec::new()));
					}
				}
				Corruption::SeparatorNames => {
					for name in ["A/B", r"C\D", "E\0F", "G\u{1}H", "GOOD.TXT"] {
						root.files.push((name.to_owned(), vec![1, 2, 3]));
					}
				}
				_ => {}
			}
		}
		if self.include_cnf {
			root.files
				.insert(0, ("SYSTEM.CNF".to_owned(), self.system_cnf()));
		}
		if self.include_boot {
			root.files
				.push((self.serial.clone(), self.boot_bytes.clone()));
		}
		let mut layout = Layout::default();
		layout.flatten(&root, 0);
		layout.root_extra_sectors = storm;
		if broken_boot && self.include_boot {
			layout.broken_file = Some(root.files.len().saturating_sub(1));
		}
		let missing_terminator = self.corruptions.contains(&Corruption::MissingTerminator);
		layout.assign(if missing_terminator {
			80
		} else {
			FIRST_FREE_SECTOR
		});
		let total = layout.end.max(self.sector_count);
		let mut img = vec![0u8; total * SECTOR];
		layout.write(&mut img);
		write_pvd(&mut img, &self.volume_id, total, layout.dirs.first());
		for c in &self.corruptions {
			apply(&mut img, *c);
		}
		img
	}

	/// Builds the image and writes it to `path` with the standard library only.
	///
	/// # Errors
	///
	/// Returns the I/O error of the write.
	pub fn write_to(&self, path: &Path) -> io::Result<()> {
		std::fs::write(path, self.build())
	}
}

enum Entry {
	File(usize),
	Dir(usize),
}

#[derive(Default)]
struct FlatDir {
	parent: usize,
	entries: Vec<(String, Entry)>,
	extent: usize,
	sectors: usize,
}

#[derive(Default)]
struct Layout {
	dirs: Vec<FlatDir>,
	files: Vec<(Vec<u8>, usize)>,
	broken_file: Option<usize>,
	root_extra_sectors: usize,
	end: usize,
}

fn record_len(name_len: usize) -> usize {
	let raw = 33 + name_len;
	raw + raw % 2
}

/// Returns for each record its (sector index, offset in sector) and the sector count.
fn pack(lens: &[usize]) -> (Vec<(usize, usize)>, usize) {
	let (mut sector, mut off) = (0usize, 0usize);
	let mut out = Vec::with_capacity(lens.len());
	for &l in lens {
		if off + l > SECTOR {
			sector += 1;
			off = 0;
		}
		out.push((sector, off));
		off += l;
	}
	(out, sector + 1)
}

fn stored_name(name: &str, is_dir: bool) -> Vec<u8> {
	if is_dir {
		name.as_bytes().to_vec()
	} else {
		format!("{name};1").into_bytes()
	}
}

impl Layout {
	fn flatten(&mut self, node: &Node, parent: usize) -> usize {
		let idx = self.dirs.len();
		self.dirs.push(FlatDir {
			parent: if idx == 0 { 0 } else { parent },
			..FlatDir::default()
		});
		let mut entries = Vec::new();
		for (name, bytes) in &node.files {
			self.files.push((bytes.clone(), 0));
			entries.push((name.clone(), Entry::File(self.files.len() - 1)));
		}
		for d in &node.dirs {
			let child = self.flatten(d, idx);
			entries.push((d.name.clone(), Entry::Dir(child)));
		}
		for name in &node.loops {
			entries.push((name.clone(), Entry::Dir(0)));
		}
		if let Some(dir) = self.dirs.get_mut(idx) {
			dir.entries = entries;
		}
		idx
	}

	fn lens(dir: &FlatDir) -> Vec<usize> {
		let mut lens = vec![34, 34];
		for (name, e) in &dir.entries {
			lens.push(record_len(
				stored_name(name, matches!(e, Entry::Dir(_))).len(),
			));
		}
		lens
	}

	fn assign(&mut self, first_free: usize) {
		let mut next = first_free;
		let mut extra = self.root_extra_sectors;
		for dir in &mut self.dirs {
			dir.sectors = pack(&Self::lens(dir)).1 + extra;
			extra = 0;
			dir.extent = next;
			next += dir.sectors;
		}
		for (bytes, extent) in &mut self.files {
			*extent = next;
			next += bytes.len().div_ceil(SECTOR);
		}
		if let Some(f) = self.broken_file.and_then(|i| self.files.get_mut(i)) {
			f.1 = next + 1000;
		}
		self.end = next;
	}

	fn write(&self, img: &mut [u8]) {
		for (bytes, extent) in &self.files {
			put(img, extent * SECTOR, bytes);
		}
		for dir in &self.dirs {
			let (slots, _) = pack(&Self::lens(dir));
			let parent = self.dirs.get(dir.parent);
			let mut recs: Vec<Vec<u8>> = vec![
				record(&[0], dir.extent, dir.sectors * SECTOR, true),
				record(
					&[1],
					parent.map_or(dir.extent, |p| p.extent),
					parent.map_or(dir.sectors, |p| p.sectors) * SECTOR,
					true,
				),
			];
			for (name, e) in &dir.entries {
				let (extent, len, is_dir) = match e {
					Entry::File(i) => self
						.files
						.get(*i)
						.map_or((0, 0, false), |(b, x)| (*x, b.len(), false)),
					Entry::Dir(i) => self
						.dirs
						.get(*i)
						.map_or((0, 0, true), |d| (d.extent, d.sectors * SECTOR, true)),
				};
				recs.push(record(&stored_name(name, is_dir), extent, len, is_dir));
			}
			for (rec, (sector, off)) in recs.iter().zip(slots) {
				put(img, (dir.extent + sector) * SECTOR + off, rec);
			}
		}
	}
}

fn put(img: &mut [u8], offset: usize, bytes: &[u8]) {
	if let Some(dst) = img.get_mut(offset..offset + bytes.len()) {
		dst.copy_from_slice(bytes);
	}
}

fn record(name: &[u8], extent: usize, len: usize, is_dir: bool) -> Vec<u8> {
	let rl = record_len(name.len());
	let mut r = vec![0u8; rl];
	put(&mut r, 0, &[u8::try_from(rl).unwrap_or(u8::MAX)]);
	put(&mut r, 2, &both32(u32_of(extent)));
	put(&mut r, 10, &both32(u32_of(len)));
	put(&mut r, 25, &[if is_dir { 2 } else { 0 }]);
	put(&mut r, 28, &both16(1));
	put(&mut r, 32, &[u8::try_from(name.len()).unwrap_or(u8::MAX)]);
	put(&mut r, 33, name);
	r
}

fn write_pvd(img: &mut [u8], volume_id: &str, total: usize, root: Option<&FlatDir>) {
	let mut pvd = vec![0u8; SECTOR];
	put(&mut pvd, 0, &[1]);
	put(&mut pvd, 1, b"CD001");
	put(&mut pvd, 6, &[1]);
	put(&mut pvd, 8, &[b' '; 32]);
	let mut vol = [b' '; 32];
	for (d, s) in vol.iter_mut().zip(volume_id.bytes()) {
		*d = s;
	}
	put(&mut pvd, 40, &vol);
	put(&mut pvd, 80, &both32(u32_of(total)));
	put(&mut pvd, 120, &both16(1));
	put(&mut pvd, 124, &both16(1));
	put(&mut pvd, 128, &both16(2048));
	let (extent, sectors) = root.map_or((0, 0), |d| (d.extent, d.sectors));
	let mut root_rec = record(&[0], extent, sectors * SECTOR, true);
	root_rec.truncate(34);
	put(&mut pvd, 156, &root_rec);
	put(&mut pvd, 881, &[1]);
	put(img, 16 * SECTOR, &pvd);
	let mut term = vec![0u8; SECTOR];
	put(&mut term, 0, &[255]);
	put(&mut term, 1, b"CD001");
	put(&mut term, 6, &[1]);
	put(img, 17 * SECTOR, &term);
}

fn apply(img: &mut [u8], c: Corruption) {
	let pvd = 16 * SECTOR;
	match c {
		Corruption::EndianMismatch => put(img, pvd + 84, &[0xde, 0xad, 0xbe, 0xef]),
		Corruption::BlockSize4096 => put(img, pvd + 128, &both16(4096)),
		Corruption::NoPrimaryVolume => put(img, pvd, &[2]),
		Corruption::DirectoryLoop
		| Corruption::ExtentBeyondEnd
		| Corruption::ManyEntries(_)
		| Corruption::SeparatorNames
		| Corruption::ZeroRecordStorm(_) => {}
		Corruption::MissingTerminator => {
			for lba in 17..80 {
				let at = lba * SECTOR;
				put(img, at, &[2]);
				put(img, at + 1, b"CD001");
				put(img, at + 6, &[1]);
			}
		}
	}
}

/// Ways to damage a CHD built by [`ChdWriter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChdCorruption {
	/// The header declares a hunk of 16 MiB.
	OversizeHunk,
	/// The map entry of the hunk holding sector 16 points far beyond the end of the file.
	ImpossibleMap,
	/// The header declares a parent CHD.
	Parent,
	/// The file ends in the middle of the last hunk.
	TruncatedHunks,
	/// A zlib-compressed map whose length field is `0xFFFF_FFF0`, far beyond the file.
	HugeCompressedMap,
	/// The header declares `u64::MAX` logical bytes.
	HugeLogicalBytes,
}

/// Track layout of a CD-style CHD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CdTrack {
	/// Mode 1, 2352-byte sectors: data at offset 16.
	Mode1Raw,
	/// Mode 2 form 1, 2352-byte sectors: data at offset 24.
	Mode2Raw,
}

/// Wraps an ISO image in a minimal CHD version 5 with uncompressed hunks and no parent.
///
/// Uncompressed hunks carry no checksum, so the file needs none beyond the header fields.
/// [`ChdWriter::self_reference`] switches to a compressed map (the only map that can express
/// SELF entries) in which every other hunk is stored uncompressed.
#[derive(Debug, Clone)]
pub struct ChdWriter {
	iso: Vec<u8>,
	units_per_hunk: usize,
	cd: Option<CdTrack>,
	corruptions: Vec<ChdCorruption>,
	self_refs: Vec<(usize, usize)>,
}

/// CRC-16/IBM-3740, the checksum CHD keeps for every hunk and for the decoded map.
fn crc16(data: &[u8]) -> u16 {
	let mut crc = 0xffffu16;
	for &b in data {
		crc ^= u16::from(b) << 8;
		for _ in 0..8 {
			crc = if crc & 0x8000 != 0 {
				(crc << 1) ^ 0x1021
			} else {
				crc << 1
			};
		}
	}
	crc
}

/// MSB-first bit packer for the compressed map.
#[derive(Default)]
struct Bits {
	bytes: Vec<u8>,
	used: usize,
}

impl Bits {
	fn put(&mut self, value: u64, width: usize) {
		for i in (0..width).rev() {
			if self.used.is_multiple_of(8) {
				self.bytes.push(0);
			}
			if (value >> i) & 1 == 1
				&& let Some(last) = self.bytes.last_mut()
			{
				*last |= 0x80 >> (self.used % 8);
			}
			self.used += 1;
		}
	}
}

const CHD_HEADER_BYTES: usize = 124;
const CD_FRAME_BYTES: usize = 2448;

impl ChdWriter {
	/// DVD-style by default: 2048-byte units, two per hunk.
	#[must_use]
	pub fn new(iso: Vec<u8>) -> Self {
		Self {
			iso,
			units_per_hunk: 2,
			cd: None,
			corruptions: Vec::new(),
			self_refs: Vec::new(),
		}
	}

	/// Makes hunk `hunk` a SELF reference to hunk `target` in a compressed map. May be called
	/// repeatedly; the stored data of a referencing hunk is dropped from the file.
	#[must_use]
	pub fn self_reference(mut self, hunk: usize, target: usize) -> Self {
		self.self_refs.push((hunk, target));
		self
	}

	/// Units (sectors or frames) per hunk.
	#[must_use]
	pub fn units_per_hunk(mut self, n: usize) -> Self {
		self.units_per_hunk = n.max(1);
		self
	}

	/// CD-style: 2448-byte frames (2352 data plus 96 subcode) and track metadata.
	#[must_use]
	pub fn cd_style(mut self, track: CdTrack) -> Self {
		self.cd = Some(track);
		if self.units_per_hunk == 2 {
			self.units_per_hunk = 8;
		}
		self
	}

	/// Applies a corruption; may be called repeatedly.
	#[must_use]
	pub fn corrupt(mut self, kind: ChdCorruption) -> Self {
		self.corruptions.push(kind);
		self
	}

	fn units(&self) -> Vec<Vec<u8>> {
		self.iso
			.chunks(SECTOR)
			.enumerate()
			.map(|(i, chunk)| {
				let mut sector = chunk.to_vec();
				sector.resize(SECTOR, 0);
				let Some(track) = self.cd else {
					return sector;
				};
				let mut frame = vec![0u8; CD_FRAME_BYTES];
				put(&mut frame, 1, &[0xff; 10]);
				let lba = u8::try_from(i % 75).unwrap_or(0);
				put(&mut frame, 14, &[lba]);
				let offset = match track {
					CdTrack::Mode1Raw => {
						put(&mut frame, 15, &[1]);
						16
					}
					CdTrack::Mode2Raw => {
						put(&mut frame, 15, &[2]);
						put(&mut frame, 16, &[0, 0, 8, 0, 0, 0, 8, 0]);
						24
					}
				};
				put(&mut frame, offset, &sector);
				frame
			})
			.collect()
	}

	fn hunks(&self, units: &[Vec<u8>], hunk_count: usize, unit_bytes: usize) -> Vec<Vec<u8>> {
		(0..hunk_count)
			.map(|hunk| {
				let mut bytes = Vec::with_capacity(self.units_per_hunk * unit_bytes);
				for u in 0..self.units_per_hunk {
					match units.get(hunk * self.units_per_hunk + u) {
						Some(unit) => bytes.extend_from_slice(unit),
						None => bytes.resize(bytes.len() + unit_bytes, 0),
					}
				}
				bytes
			})
			.collect()
	}

	fn map_len(&self, hunks: &[Vec<u8>], hunk_bytes: usize) -> usize {
		if self.self_refs.is_empty() {
			hunks.len() * 4
		} else {
			self.compressed_map(hunks, hunk_bytes, 0).len()
		}
	}

	/// A V5 compressed map: types are Huffman coded with two one-bit codes (uncompressed 0,
	/// SELF 1) and no run-length coding.
	fn compressed_map(&self, hunks: &[Vec<u8>], hunk_bytes: usize, first_offset: u64) -> Vec<u8> {
		let target_of = |i: usize| {
			self.self_refs
				.iter()
				.rev()
				.find(|(h, _)| *h == i)
				.map(|&(_, t)| t)
		};
		let max_self = (0..hunks.len())
			.filter_map(target_of)
			.map(|t| t as u64)
			.max()
			.unwrap_or(0);
		let self_bits = (max_self.bit_width() as usize).max(1);
		let mut bits = Bits::default();
		for node in 0..16 {
			match node {
				4 | 5 => bits.put(0x11, 8),
				_ => bits.put(0, 4),
			}
		}
		for i in 0..hunks.len() {
			bits.put(u64::from(target_of(i).is_some()), 1);
		}
		let mut entries = Vec::new();
		let mut offset = first_offset;
		for (i, data) in hunks.iter().enumerate() {
			let (kind, length, at, crc) = if let Some(t) = target_of(i) {
				bits.put(t as u64, self_bits);
				(5u8, 0u32, t as u64, 0u16)
			} else {
				let crc = crc16(data);
				bits.put(u64::from(crc), 16);
				offset += hunk_bytes as u64;
				(4u8, u32_of(hunk_bytes), offset - hunk_bytes as u64, crc)
			};
			entries.push(kind);
			entries.extend_from_slice(&length.to_be_bytes()[1..]);
			entries.extend_from_slice(&at.to_be_bytes()[2..]);
			entries.extend_from_slice(&crc.to_be_bytes());
		}
		let mut out = Vec::new();
		out.extend_from_slice(&u32_of(bits.bytes.len()).to_be_bytes());
		out.extend_from_slice(&first_offset.to_be_bytes()[2..]);
		out.extend_from_slice(&crc16(&entries).to_be_bytes());
		out.extend_from_slice(&[u8::try_from((hunk_bytes as u64).bit_width()).unwrap_or(0)]);
		out.extend_from_slice(&[u8::try_from(self_bits).unwrap_or(0), 0, 0]);
		out.extend_from_slice(&bits.bytes);
		out
	}

	/// Produces the CHD bytes.
	#[must_use]
	pub fn build(&self) -> Vec<u8> {
		let units = self.units();
		let unit_bytes = if self.cd.is_some() {
			CD_FRAME_BYTES
		} else {
			SECTOR
		};
		let hunk_bytes = self.units_per_hunk * unit_bytes;
		let hunk_count = units.len().div_ceil(self.units_per_hunk).max(1);
		let meta = self.cd.map(|track| {
			let kind = match track {
				CdTrack::Mode1Raw => "MODE1_RAW",
				CdTrack::Mode2Raw => "MODE2_RAW",
			};
			let text = format!(
				"TRACK:1 TYPE:{kind} SUBTYPE:NONE FRAMES:{} PREGAP:0 PGTYPE:MODE1 PGSUB:NONE POSTGAP:0\0",
				units.len()
			);
			let mut entry = vec![0u8; 16];
			put(&mut entry, 0, b"CHT2");
			put(
				&mut entry,
				5,
				&u32::try_from(text.len()).unwrap_or(0).to_be_bytes()[1..],
			);
			entry.extend_from_slice(text.as_bytes());
			entry
		});
		let hunks = self.hunks(&units, hunk_count, unit_bytes);
		let compressed = !self.self_refs.is_empty();
		let map_offset = CHD_HEADER_BYTES;
		let map_len = self.map_len(&hunks, hunk_bytes);
		let meta_offset = map_offset + map_len;
		let meta_len = meta.as_ref().map_or(0, Vec::len);
		let data_start = (meta_offset + meta_len).div_ceil(hunk_bytes) * hunk_bytes;

		let mut header = vec![0u8; CHD_HEADER_BYTES];
		put(&mut header, 0, b"MComprHD");
		put(&mut header, 8, &124u32.to_be_bytes());
		put(&mut header, 12, &5u32.to_be_bytes());
		put(
			&mut header,
			32,
			&((units.len() * unit_bytes) as u64).to_be_bytes(),
		);
		if self.corruptions.contains(&ChdCorruption::HugeLogicalBytes) {
			put(&mut header, 32, &u64::MAX.to_be_bytes());
		}
		if compressed || self.corruptions.contains(&ChdCorruption::HugeCompressedMap) {
			put(&mut header, 16, b"zlib");
		}
		put(&mut header, 40, &(map_offset as u64).to_be_bytes());
		let meta_at = if meta.is_some() {
			meta_offset as u64
		} else {
			0
		};
		put(&mut header, 48, &meta_at.to_be_bytes());
		let declared_hunk = if self.corruptions.contains(&ChdCorruption::OversizeHunk) {
			16 * 1024 * 1024
		} else {
			hunk_bytes
		};
		put(&mut header, 56, &u32_of(declared_hunk).to_be_bytes());
		put(&mut header, 60, &u32_of(unit_bytes).to_be_bytes());
		if self.corruptions.contains(&ChdCorruption::Parent) {
			put(&mut header, 104, &[1; 20]);
		}

		let first = u32_of(data_start / hunk_bytes);
		let mut out = header;
		if compressed {
			out.extend_from_slice(&self.compressed_map(&hunks, hunk_bytes, data_start as u64));
		} else {
			for i in 0..hunk_count {
				let entry = if i == 16 / self.units_per_hunk
					&& self.corruptions.contains(&ChdCorruption::ImpossibleMap)
				{
					u32::MAX
				} else {
					first + u32_of(i)
				};
				out.extend_from_slice(&entry.to_be_bytes());
			}
		}
		if self.corruptions.contains(&ChdCorruption::HugeCompressedMap) {
			put(&mut out, map_offset, &0xFFFF_FFF0u32.to_be_bytes());
		}
		if let Some(entry) = meta {
			out.extend_from_slice(&entry);
		}
		out.resize(data_start, 0);
		for (hunk, bytes) in hunks.iter().enumerate() {
			if !self.self_refs.iter().any(|(h, _)| *h == hunk) {
				out.extend_from_slice(bytes);
			}
		}
		if self.corruptions.contains(&ChdCorruption::TruncatedHunks) {
			out.truncate(out.len() - hunk_bytes / 2);
		}
		out
	}

	/// Builds the CHD and writes it to `path`.
	///
	/// # Errors
	///
	/// Returns the I/O error of the write.
	pub fn write_to(&self, path: &Path) -> io::Result<()> {
		std::fs::write(path, self.build())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn le32(img: &[u8], at: usize) -> usize {
		let b: [u8; 4] = img[at..at + 4].try_into().unwrap();
		u32::from_le_bytes(b) as usize
	}

	/// Minimal reader: lists (name, extent, len) of a directory extent.
	fn read_dir(img: &[u8], extent: usize, len: usize) -> Vec<(String, usize, usize)> {
		let mut out = Vec::new();
		let base = extent * SECTOR;
		let mut pos = 0;
		while pos < len {
			let rl = img[base + pos] as usize;
			if rl == 0 {
				pos = (pos / SECTOR + 1) * SECTOR;
				continue;
			}
			let nl = img[base + pos + 32] as usize;
			let name = &img[base + pos + 33..base + pos + 33 + nl];
			out.push((
				String::from_utf8_lossy(name).into_owned(),
				le32(img, base + pos + 2),
				le32(img, base + pos + 10),
			));
			pos += rl;
		}
		out
	}

	fn root_of(img: &[u8]) -> (usize, usize) {
		(
			le32(img, 16 * SECTOR + 156 + 2),
			le32(img, 16 * SECTOR + 156 + 10),
		)
	}

	#[test]
	fn builds_a_valid_image() {
		let img = IsoBuilder::new().build();
		assert_eq!(&img[16 * SECTOR + 1..16 * SECTOR + 6], b"CD001");
		assert_eq!(img[17 * SECTOR], 255);
		assert_eq!(img.len() % SECTOR, 0);
		let (extent, len) = root_of(&img);
		let entries = read_dir(&img, extent, len);
		let cnf = entries.iter().find(|e| e.0 == "SYSTEM.CNF;1").unwrap();
		let text = &img[cnf.1 * SECTOR..cnf.1 * SECTOR + cnf.2];
		assert_eq!(
			text,
			b"BOOT2 = cdrom0:\\SLUS_216.72;1\r\nVER = 1.00\r\nVMODE = NTSC\r\n"
		);
		let boot = entries.iter().find(|e| e.0 == "SLUS_216.72;1").unwrap();
		assert_eq!(boot.2, 4096);
		assert_eq!(
			&img[boot.1 * SECTOR..boot.1 * SECTOR + boot.2],
			deterministic_bytes(0x5eed, 4096).as_slice()
		);
	}

	#[test]
	fn builds_nested_files_and_pads_to_sector_count() {
		let img = IsoBuilder::new()
			.file_in(&["MODULES"], "A.IRX", vec![7; 5000])
			.volume_id("VOL")
			.sector_count(100)
			.build();
		assert_eq!(img.len(), 100 * SECTOR);
		let (extent, len) = root_of(&img);
		let root = read_dir(&img, extent, len);
		let dir = root.iter().find(|e| e.0 == "MODULES").unwrap();
		let inner = read_dir(&img, dir.1, dir.2);
		assert!(inner.iter().any(|e| e.0 == "A.IRX;1" && e.2 == 5000));
		assert_eq!(&img[16 * SECTOR + 40..16 * SECTOR + 43], b"VOL");
	}

	#[test]
	fn many_entries_split_across_sectors_and_write_to_matches_build() {
		let mut b = IsoBuilder::new();
		for i in 0..200 {
			b = b.file(&format!("F{i:05}"), vec![]);
		}
		let img = b.build();
		let (extent, len) = root_of(&img);
		assert!(len > SECTOR);
		assert_eq!(read_dir(&img, extent, len).len(), 2 + 202);
		let dir = std::env::temp_dir().join(format!("reforgeon-disc-ts-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("fixture.iso");
		b.write_to(&path).unwrap();
		assert_eq!(std::fs::read(&path).unwrap(), img);
		std::fs::remove_dir_all(dir).unwrap();
	}
}
