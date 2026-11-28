//! Synthetic disc image builders for tests (feature `test-support`).
//!
//! Nothing here reads real discs; every byte is produced from the builder inputs.

use std::io;
use std::path::Path;

/// Size of a logical sector.
pub const SECTOR: usize = 2048;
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
		for dir in &mut self.dirs {
			dir.sectors = pack(&Self::lens(dir)).1;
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
		| Corruption::SeparatorNames => {}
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
		let dir = std::env::temp_dir().join(format!("reforge-disc-ts-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("fixture.iso");
		b.write_to(&path).unwrap();
		assert_eq!(std::fs::read(&path).unwrap(), img);
		std::fs::remove_dir_all(dir).unwrap();
	}
}
