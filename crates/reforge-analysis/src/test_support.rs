//! Synthetic fixtures for tests: an ELF32 little-endian MIPS builder and
//! small instruction encoders. Nothing here comes from retail software.

const ELF_HEADER_LEN: u32 = 52;
const PHDR_LEN: u32 = 32;
const SHDR_LEN: u32 = 40;
const BLOB_ALIGN: usize = 16;

/// `p_flags` execute bit.
pub const PF_X: u32 = 1;
/// `p_flags` write bit.
pub const PF_W: u32 = 2;
/// `p_flags` read bit.
pub const PF_R: u32 = 4;
/// `PT_LOAD`.
pub const PT_LOAD: u32 = 1;
/// `SHT_PROGBITS`.
pub const SHT_PROGBITS: u32 = 1;
/// `ET_EXEC`.
pub const ET_EXEC: u16 = 2;

/// Byte offsets of ELF header fields, for tests that corrupt a file.
pub mod offsets {
	/// `e_type`.
	pub const TYPE: usize = 16;
	/// `e_machine`.
	pub const MACHINE: usize = 18;
	/// `e_entry`.
	pub const ENTRY: usize = 24;
	/// `e_phoff`.
	pub const PHOFF: usize = 28;
	/// `e_shoff`.
	pub const SHOFF: usize = 32;
	/// `e_phentsize`.
	pub const PHENTSIZE: usize = 42;
	/// `e_phnum`.
	pub const PHNUM: usize = 44;
	/// `e_shentsize`.
	pub const SHENTSIZE: usize = 46;
	/// `e_shnum`.
	pub const SHNUM: usize = 48;
	/// `e_shstrndx`.
	pub const SHSTRNDX: usize = 50;
}

/// Overwrites four bytes at `at` with `value` (little-endian); returns false
/// when out of range. Used to build hostile files.
pub fn patch_u32(bytes: &mut [u8], at: usize, value: u32) -> bool {
	patch(bytes, at, &value.to_le_bytes())
}

/// Overwrites two bytes at `at` with `value` (little-endian).
pub fn patch_u16(bytes: &mut [u8], at: usize, value: u16) -> bool {
	patch(bytes, at, &value.to_le_bytes())
}

fn patch(bytes: &mut [u8], at: usize, data: &[u8]) -> bool {
	let Some(end) = at.checked_add(data.len()) else {
		return false;
	};
	match bytes.get_mut(at..end) {
		Some(dst) => {
			dst.copy_from_slice(data);
			true
		}
		None => false,
	}
}

/// MIPS instruction encoders for building synthetic code.
pub mod asm {
	/// `$zero`.
	pub const ZERO: u32 = 0;
	/// `$v0`.
	pub const V0: u32 = 2;
	/// `$v1`, the kernel-call number register.
	pub const V1: u32 = 3;
	/// `$a0`.
	pub const A0: u32 = 4;
	/// `$ra`.
	pub const RA: u32 = 31;

	/// `nop` (`sll $zero, $zero, 0`).
	#[must_use]
	pub fn nop() -> u32 {
		0
	}

	fn itype(op: u32, rs: u32, rt: u32, imm: i16) -> u32 {
		(op << 26) | (rs << 21) | (rt << 16) | u32::from(imm.cast_unsigned())
	}

	/// `addiu rt, rs, imm`.
	#[must_use]
	pub fn addiu(rt: u32, rs: u32, imm: i16) -> u32 {
		itype(0x09, rs, rt, imm)
	}

	/// `ori rt, rs, imm`.
	#[must_use]
	pub fn ori(rt: u32, rs: u32, imm: u16) -> u32 {
		itype(0x0d, rs, rt, imm.cast_signed())
	}

	/// `lw rt, imm(base)`.
	#[must_use]
	pub fn lw(rt: u32, base: u32, imm: i16) -> u32 {
		itype(0x23, base, rt, imm)
	}

	/// `sw rt, imm(base)`.
	#[must_use]
	pub fn sw(rt: u32, base: u32, imm: i16) -> u32 {
		itype(0x2b, base, rt, imm)
	}

	/// `beq rs, rt, offset` (offset in words).
	#[must_use]
	pub fn beq(rs: u32, rt: u32, offset: i16) -> u32 {
		itype(0x04, rs, rt, offset)
	}

	/// `j target` (absolute byte address).
	#[must_use]
	pub fn j(target: u32) -> u32 {
		(0x02 << 26) | ((target >> 2) & 0x03ff_ffff)
	}

	/// `jal target` (absolute byte address).
	#[must_use]
	pub fn jal(target: u32) -> u32 {
		(0x03 << 26) | ((target >> 2) & 0x03ff_ffff)
	}

	/// `jr rs`.
	#[must_use]
	pub fn jr(rs: u32) -> u32 {
		(rs << 21) | 0x08
	}

	/// `jalr rd, rs`.
	#[must_use]
	pub fn jalr(rd: u32, rs: u32) -> u32 {
		(rs << 21) | (rd << 11) | 0x09
	}

	/// `syscall`.
	#[must_use]
	pub fn syscall() -> u32 {
		0x0c
	}

	/// `addu rd, rs, rt`.
	#[must_use]
	pub fn addu(rd: u32, rs: u32, rt: u32) -> u32 {
		(rs << 21) | (rt << 16) | (rd << 11) | 0x21
	}
}

/// Length of `bytes` as `u32` (saturating), for patching offsets.
#[must_use]
pub fn len32(bytes: &[u8]) -> u32 {
	u32::try_from(bytes.len()).unwrap_or(u32::MAX)
}

/// Little-endian bytes of `words`.
#[must_use]
pub fn words_to_bytes(words: &[u32]) -> Vec<u8> {
	words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

#[derive(Debug, Clone)]
struct SegmentSpec {
	vaddr: u32,
	data: Vec<u8>,
	mem_size: u32,
	flags: u32,
}

#[derive(Debug, Clone)]
struct SectionSpec {
	name: String,
	sh_type: u32,
	flags: u32,
	addr: u32,
	data: Vec<u8>,
}

/// A built file plus where its parts landed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltElf {
	/// The file bytes.
	pub bytes: Vec<u8>,
	/// File offset of each segment's data, in insertion order.
	pub segment_offsets: Vec<u32>,
	/// File offset of each section's data, in insertion order.
	pub section_offsets: Vec<u32>,
	/// File offset of each raw blob, in insertion order.
	pub blob_offsets: Vec<u32>,
}

/// Builds a valid ELF32 little-endian MIPS file.
#[derive(Debug, Clone)]
pub struct ElfBuilder {
	file_type: u16,
	flags: u32,
	entry: Option<u32>,
	segments: Vec<SegmentSpec>,
	sections: Vec<SectionSpec>,
	blobs: Vec<Vec<u8>>,
}

impl Default for ElfBuilder {
	fn default() -> Self {
		Self::new()
	}
}

impl ElfBuilder {
	/// Empty executable: no segments, no sections, entry 0.
	#[must_use]
	pub fn new() -> Self {
		Self {
			file_type: ET_EXEC,
			flags: 0x2092_4001,
			entry: None,
			segments: Vec::new(),
			sections: Vec::new(),
			blobs: Vec::new(),
		}
	}

	/// Sets `e_type`.
	#[must_use]
	pub fn file_type(mut self, file_type: u16) -> Self {
		self.file_type = file_type;
		self
	}

	/// Sets the entry point. Without it the entry is the first executable
	/// segment's address, or 0 when there is none.
	#[must_use]
	pub fn entry(mut self, entry: u32) -> Self {
		self.entry = Some(entry);
		self
	}

	/// Adds a loadable read+execute segment holding `words`.
	#[must_use]
	pub fn exec_segment(self, vaddr: u32, words: &[u32]) -> Self {
		let data = words_to_bytes(words);
		self.segment(vaddr, data, 0, PF_R | PF_X)
	}

	/// Adds a loadable read+write segment holding `data` plus `bss` zero bytes
	/// of memory-only size.
	#[must_use]
	pub fn data_segment(self, vaddr: u32, data: &[u8], bss: u32) -> Self {
		self.segment(vaddr, data.to_vec(), bss, PF_R | PF_W)
	}

	/// Adds a loadable segment with explicit flags; `extra_mem` is added to the
	/// file size to obtain the memory size.
	#[must_use]
	pub fn segment(mut self, vaddr: u32, data: Vec<u8>, extra_mem: u32, flags: u32) -> Self {
		let mem_size = u32::try_from(data.len())
			.unwrap_or(u32::MAX)
			.saturating_add(extra_mem);
		self.segments.push(SegmentSpec {
			vaddr,
			data,
			mem_size,
			flags,
		});
		self
	}

	/// Adds a named section with content stored in the file.
	#[must_use]
	pub fn section(mut self, name: &str, sh_type: u32, flags: u32, addr: u32, data: &[u8]) -> Self {
		self.sections.push(SectionSpec {
			name: name.to_owned(),
			sh_type,
			flags,
			addr,
			data: data.to_vec(),
		});
		self
	}

	/// Adds bytes that no header refers to (embedded modules, data islands).
	#[must_use]
	pub fn blob(mut self, data: &[u8]) -> Self {
		self.blobs.push(data.to_vec());
		self
	}

	/// Builds the file bytes.
	#[must_use]
	pub fn build(&self) -> Vec<u8> {
		self.build_layout().bytes
	}

	/// Builds the file and reports where each part was placed.
	#[must_use]
	#[expect(
		clippy::too_many_lines,
		reason = "one linear layout pass, clearer unsplit"
	)]
	pub fn build_layout(&self) -> BuiltElf {
		let mut out: Vec<u8> = Vec::new();
		let phnum = u32::try_from(self.segments.len()).unwrap_or(0);
		let has_sections = !self.sections.is_empty();

		let mut names: Vec<u8> = vec![0];
		let mut name_offsets = Vec::new();
		for s in &self.sections {
			name_offsets.push(u32::try_from(names.len()).unwrap_or(0));
			names.extend(s.name.bytes());
			names.push(0);
		}
		let shstrtab_name = u32::try_from(names.len()).unwrap_or(0);
		names.extend_from_slice(b".shstrtab\0");

		let entry = self.entry.unwrap_or_else(|| {
			self.segments
				.iter()
				.find(|s| s.flags & PF_X != 0)
				.map_or(0, |s| s.vaddr)
		});

		// Pass 1: place data after the header and program header table.
		let mut cursor = (ELF_HEADER_LEN + phnum * PHDR_LEN) as usize;
		let place = |cursor: &mut usize, len: usize| -> u32 {
			*cursor = cursor.next_multiple_of(BLOB_ALIGN);
			let at = u32::try_from(*cursor).unwrap_or(u32::MAX);
			*cursor += len;
			at
		};
		let segment_offsets: Vec<u32> = self
			.segments
			.iter()
			.map(|s| place(&mut cursor, s.data.len()))
			.collect();
		let section_offsets: Vec<u32> = self
			.sections
			.iter()
			.map(|s| place(&mut cursor, s.data.len()))
			.collect();
		let blob_offsets: Vec<u32> = self
			.blobs
			.iter()
			.map(|b| place(&mut cursor, b.len()))
			.collect();
		let strtab_offset = if has_sections {
			place(&mut cursor, names.len())
		} else {
			0
		};
		let shoff = if has_sections {
			place(&mut cursor, 0)
		} else {
			0
		};
		let shnum = if has_sections {
			u16::try_from(self.sections.len() + 2).unwrap_or(0)
		} else {
			0
		};

		// Header.
		out.extend_from_slice(b"\x7fELF");
		out.extend_from_slice(&[1, 1, 1, 0]);
		out.extend_from_slice(&[0; 8]);
		out.extend_from_slice(&self.file_type.to_le_bytes());
		out.extend_from_slice(&8u16.to_le_bytes());
		out.extend_from_slice(&1u32.to_le_bytes());
		out.extend_from_slice(&entry.to_le_bytes());
		let phoff = if phnum > 0 { ELF_HEADER_LEN } else { 0 };
		out.extend_from_slice(&phoff.to_le_bytes());
		out.extend_from_slice(&shoff.to_le_bytes());
		out.extend_from_slice(&self.flags.to_le_bytes());
		out.extend_from_slice(&52u16.to_le_bytes());
		out.extend_from_slice(&32u16.to_le_bytes());
		out.extend_from_slice(&u16::try_from(phnum).unwrap_or(0).to_le_bytes());
		out.extend_from_slice(&40u16.to_le_bytes());
		out.extend_from_slice(&shnum.to_le_bytes());
		out.extend_from_slice(&shnum.saturating_sub(1).to_le_bytes());

		for (s, off) in self.segments.iter().zip(&segment_offsets) {
			let filesz = u32::try_from(s.data.len()).unwrap_or(u32::MAX);
			for v in [
				PT_LOAD, *off, s.vaddr, s.vaddr, filesz, s.mem_size, s.flags, 16,
			] {
				out.extend_from_slice(&v.to_le_bytes());
			}
		}

		// Data in placement order, padding with zeros to each offset.
		let pad_to = |out: &mut Vec<u8>, at: u32| {
			out.resize(at as usize, 0);
		};
		for (s, off) in self.segments.iter().zip(&segment_offsets) {
			pad_to(&mut out, *off);
			out.extend_from_slice(&s.data);
		}
		for (s, off) in self.sections.iter().zip(&section_offsets) {
			pad_to(&mut out, *off);
			out.extend_from_slice(&s.data);
		}
		for (b, off) in self.blobs.iter().zip(&blob_offsets) {
			pad_to(&mut out, *off);
			out.extend_from_slice(b);
		}
		if has_sections {
			pad_to(&mut out, strtab_offset);
			out.extend_from_slice(&names);
			pad_to(&mut out, shoff);
			out.extend_from_slice(&[0; SHDR_LEN as usize]);
			for ((s, off), name) in self
				.sections
				.iter()
				.zip(&section_offsets)
				.zip(&name_offsets)
			{
				let size = u32::try_from(s.data.len()).unwrap_or(u32::MAX);
				for v in [*name, s.sh_type, s.flags, s.addr, *off, size, 0, 0, 4, 0] {
					out.extend_from_slice(&v.to_le_bytes());
				}
			}
			let strsize = u32::try_from(names.len()).unwrap_or(u32::MAX);
			for v in [shstrtab_name, 3, 0, 0, strtab_offset, strsize, 0, 0, 1, 0] {
				out.extend_from_slice(&v.to_le_bytes());
			}
		}

		BuiltElf {
			bytes: out,
			segment_offsets,
			section_offsets,
			blob_offsets,
		}
	}
}

/// Builds a synthetic IOP module (see the layout notes in `iop.rs`).
#[derive(Debug, Clone)]
pub struct IopModuleBuilder {
	name: String,
	version: u16,
	text: Vec<u32>,
	data: Vec<u8>,
	bss: u32,
}

impl IopModuleBuilder {
	/// Module with `name` and `version` (`major << 8 | minor`), no code.
	#[must_use]
	pub fn new(name: &str, version: u16) -> Self {
		Self {
			name: name.to_owned(),
			version,
			text: Vec::new(),
			data: Vec::new(),
			bss: 0,
		}
	}

	/// Sets the code words.
	#[must_use]
	pub fn text(mut self, words: &[u32]) -> Self {
		self.text = words.to_vec();
		self
	}

	/// Sets the initialised data.
	#[must_use]
	pub fn data(mut self, data: &[u8]) -> Self {
		self.data = data.to_vec();
		self
	}

	/// Sets the zero-initialised size.
	#[must_use]
	pub fn bss(mut self, bss: u32) -> Self {
		self.bss = bss;
		self
	}

	/// Builds the module file.
	#[must_use]
	pub fn build(&self) -> Vec<u8> {
		let text_len = len32(&words_to_bytes(&self.text));
		let mut info = Vec::new();
		for v in [0, 0, 0, text_len, len32(&self.data), self.bss] {
			info.extend_from_slice(&u32::to_le_bytes(v));
		}
		info.extend_from_slice(&self.version.to_le_bytes());
		info.extend_from_slice(self.name.as_bytes());
		info.push(0);
		let mut b = ElfBuilder::new()
			.file_type(crate::iop::layout::ET_IOPMOD)
			.entry(0)
			.exec_segment(0, &self.text);
		if !self.data.is_empty() || self.bss > 0 {
			b = b.data_segment(text_len, &self.data, self.bss);
		}
		b.section(
			crate::iop::layout::SECTION_NAME,
			crate::iop::layout::SHT_IOPMOD,
			0,
			0,
			&info,
		)
		.build()
	}
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
	bytes
		.get(at..at.saturating_add(4))
		.and_then(|s| <[u8; 4]>::try_from(s).ok())
		.map_or(0, u32::from_le_bytes)
}

/// Malformed variants of a valid executable, each with the error code the
/// analysis must report (or none when the file is valid but unusual).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostileElf {
	/// Program header table starts near the end of the file.
	PhTableBeyondFile,
	/// Section header table starts near the end of the file.
	ShTableBeyondFile,
	/// Program header offset is `u32::MAX`.
	PhOffsetOverflow,
	/// Section header count is 65535.
	ShnumHuge,
	/// Program header count is 257.
	PhnumOverLimit,
	/// Program header entry size is zero.
	ZeroPhentsize,
	/// Section header entry size is 39.
	BadShentsize,
	/// A segment has `filesz > memsz`.
	FileSizeGreaterThanMemSize,
	/// A segment's data starts near the end of the file.
	SegmentBeyondFile,
	/// A segment's file offset is `u32::MAX`.
	SegmentOffsetOverflow,
	/// A segment's address range wraps past 4 GiB.
	SegmentAddressOverflow,
	/// A section claims far more bytes than the file has.
	SectionBeyondFile,
	/// The section name string table has no final terminator.
	UnterminatedNames,
	/// The name table index is outside the section table.
	BadShstrndx,
	/// 64-bit class byte.
	WrongClass,
	/// Big-endian data byte.
	WrongEndian,
	/// Machine other than MIPS.
	WrongMachine,
	/// Magic number damaged.
	BadMagic,
	/// File cut inside the header.
	TruncatedHeader,
	/// Entry point outside every segment; valid, yields a warning.
	EntryOutsideSegments,
}

impl HostileElf {
	/// Every case.
	pub const ALL: [HostileElf; 20] = [
		Self::PhTableBeyondFile,
		Self::ShTableBeyondFile,
		Self::PhOffsetOverflow,
		Self::ShnumHuge,
		Self::PhnumOverLimit,
		Self::ZeroPhentsize,
		Self::BadShentsize,
		Self::FileSizeGreaterThanMemSize,
		Self::SegmentBeyondFile,
		Self::SegmentOffsetOverflow,
		Self::SegmentAddressOverflow,
		Self::SectionBeyondFile,
		Self::UnterminatedNames,
		Self::BadShstrndx,
		Self::WrongClass,
		Self::WrongEndian,
		Self::WrongMachine,
		Self::BadMagic,
		Self::TruncatedHeader,
		Self::EntryOutsideSegments,
	];

	/// Error code the analysis must return, `None` when it must succeed.
	#[must_use]
	pub fn expected_code(self) -> Option<&'static str> {
		match self {
			Self::BadMagic => Some("RF-ELF-001"),
			Self::WrongClass | Self::WrongEndian | Self::WrongMachine => Some("RF-ELF-002"),
			Self::PhTableBeyondFile
			| Self::ShTableBeyondFile
			| Self::PhOffsetOverflow
			| Self::ZeroPhentsize
			| Self::BadShentsize
			| Self::TruncatedHeader => Some("RF-ELF-003"),
			Self::ShnumHuge
			| Self::PhnumOverLimit
			| Self::FileSizeGreaterThanMemSize
			| Self::SegmentBeyondFile
			| Self::SegmentOffsetOverflow
			| Self::SegmentAddressOverflow
			| Self::SectionBeyondFile
			| Self::UnterminatedNames
			| Self::BadShstrndx => Some("RF-ELF-004"),
			Self::EntryOutsideSegments => None,
		}
	}

	/// Builds the file.
	#[must_use]
	pub fn build(self) -> Vec<u8> {
		let mut b = ElfBuilder::new()
			.exec_segment(0x0010_0000, &[asm::nop(); 8])
			.data_segment(0x0020_0000, &[1, 2, 3, 4], 12)
			.section(".text", SHT_PROGBITS, 6, 0x0010_0000, &[0; 8])
			.build();
		let len = len32(&b);
		let shoff = read_u32(&b, offsets::SHOFF) as usize;
		let shnum = read_u32(&b, offsets::SHNUM) & 0xffff;
		let strtab_header = shoff + 40 * (shnum as usize - 1);
		let ok = match self {
			Self::PhTableBeyondFile => patch_u32(&mut b, offsets::PHOFF, len - 8),
			Self::ShTableBeyondFile => patch_u32(&mut b, offsets::SHOFF, len - 8),
			Self::PhOffsetOverflow => patch_u32(&mut b, offsets::PHOFF, u32::MAX),
			Self::ShnumHuge => patch_u16(&mut b, offsets::SHNUM, u16::MAX),
			Self::PhnumOverLimit => patch_u16(&mut b, offsets::PHNUM, 257),
			Self::ZeroPhentsize => patch_u16(&mut b, offsets::PHENTSIZE, 0),
			Self::BadShentsize => patch_u16(&mut b, offsets::SHENTSIZE, 39),
			Self::FileSizeGreaterThanMemSize => patch_u32(&mut b, 52 + 16, 0x1000),
			Self::SegmentBeyondFile => patch_u32(&mut b, 52 + 4, len - 4),
			Self::SegmentOffsetOverflow => patch_u32(&mut b, 52 + 4, u32::MAX),
			Self::SegmentAddressOverflow => patch_u32(&mut b, 52 + 8, 0xffff_fff0),
			Self::SectionBeyondFile => patch_u32(&mut b, shoff + 40 + 20, 0x10_0000),
			Self::UnterminatedNames => {
				let off = read_u32(&b, strtab_header + 16) as usize;
				let size = read_u32(&b, strtab_header + 20) as usize;
				b.get_mut(off + size - 1).map(|x| *x = b'x').is_some()
			}
			Self::BadShstrndx => patch_u16(&mut b, offsets::SHSTRNDX, 200),
			Self::WrongClass => b.get_mut(4).map(|x| *x = 2).is_some(),
			Self::WrongEndian => b.get_mut(5).map(|x| *x = 2).is_some(),
			Self::WrongMachine => patch_u16(&mut b, offsets::MACHINE, 62),
			Self::BadMagic => b.get_mut(1).map(|x| *x = b'X').is_some(),
			Self::TruncatedHeader => {
				b.truncate(30);
				true
			}
			Self::EntryOutsideSegments => patch_u32(&mut b, offsets::ENTRY, 0x0900_0000),
		};
		debug_assert!(ok, "hostile patch out of range");
		b
	}
}

/// A rich synthetic executable with its module file, for golden, privacy and
/// contract tests.
#[derive(Debug, Clone)]
pub struct RichFixture {
	/// The executable bytes.
	pub executable: Vec<u8>,
	/// Name of the caller-supplied module file.
	pub module_name: &'static str,
	/// Bytes of the caller-supplied module file.
	pub module: Vec<u8>,
}

fn noise_pairs(pairs: usize) -> Vec<u8> {
	let mut state = 0x9e37_79b9_7f4a_7c15u64;
	let mut out = Vec::new();
	for i in 0..pairs {
		let pair = if i % 2 == 0 {
			if (i / 2) % 5 == 4 {
				0x4000_02ff_8000_033c_u64
			} else {
				0x0000_02ff_8000_033c_u64
			}
		} else {
			state ^= state << 13;
			state ^= state >> 7;
			state ^= state << 17;
			state | (1 << 62) | 1
		};
		out.extend_from_slice(&pair.to_le_bytes());
	}
	out
}

/// Builds the rich fixture: sections, stubs of both shapes, call and return
/// words, MMI and coprocessor words, a data island, an embedded IOP module, a
/// vector-unit-like region and a section named as vector-unit data.
#[must_use]
pub fn rich_fixture() -> RichFixture {
	use asm::{A0, RA, V0, V1, ZERO};
	let base = 0x0010_0000;
	let mut code: Vec<u32> = vec![
		asm::nop(),
		asm::addiu(29, 29, -32),
		asm::sw(RA, 29, 28),
		asm::jal(base + 0x80),
		asm::nop(),
		asm::jal(base + 0x80),
		asm::nop(),
		asm::jal(base + 0x90),
		asm::nop(),
		asm::lw(RA, 29, 28),
		asm::addiu(29, 29, 32),
		asm::jr(RA),
		asm::nop(),
		asm::addiu(V1, ZERO, -60),
		asm::syscall(),
		asm::jr(RA),
		asm::nop(),
		asm::ori(V1, ZERO, 0x3c),
		asm::syscall(),
		asm::jr(RA),
		asm::nop(),
		asm::addiu(V1, ZERO, 7),
		asm::jr(RA),
		asm::syscall(),
		asm::syscall(),
		asm::jalr(RA, V0),
		asm::nop(),
		asm::jr(V0),
		asm::nop(),
		asm::beq(A0, ZERO, 2),
		asm::nop(),
		0x7000_0000,
		0x7000_0208,
		0x4002_6000,
		0x4600_0000,
		0x4a00_0000,
		0x7800_0000,
		0x7c00_0000,
		0xd000_0000,
	];
	code.extend([0x7400_0000; 8]);
	while code.len() < 0x90 / 4 + 4 {
		code.push(asm::nop());
	}
	let module = IopModuleBuilder::new("example_drv", 0x0200)
		.text(&[asm::nop(); 8])
		.data(&[9, 8, 7, 6])
		.build();
	let embedded = IopModuleBuilder::new("example_mod", 0x0102)
		.text(&[asm::addiu(V0, ZERO, 1); 16])
		.build();
	let executable = ElfBuilder::new()
		.exec_segment(base, &code)
		.data_segment(0x0020_0000, &[1, 2, 3, 4, 5, 6, 7, 8], 4096)
		.section(".text", SHT_PROGBITS, 6, base, &[0; 16])
		.section(".data", SHT_PROGBITS, 3, 0x0020_0000, &[0; 8])
		.section(".vudata", SHT_PROGBITS, 2, 0, &[0x5a; 64])
		.blob(&embedded)
		.blob(&noise_pairs(128))
		.build();
	RichFixture {
		executable,
		module_name: "EXAMPLE.IRX",
		module,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ElfHeader;

	fn nops(n: usize) -> Vec<u32> {
		vec![asm::nop(); n]
	}

	#[test]
	fn minimal_executable_parses_with_requested_counts() {
		let bytes = ElfBuilder::new()
			.exec_segment(0x0010_0000, &nops(8))
			.data_segment(0x0020_0000, &[1, 2, 3, 4], 12)
			.build();
		let h = ElfHeader::parse(&bytes).unwrap();
		assert_eq!(h.file_type, ET_EXEC);
		assert_eq!(h.entry, 0x0010_0000);
		assert_eq!(h.program_header_count, 2);
		assert_eq!(h.program_header_entry_size, 32);
		assert_eq!(h.section_header_count, 0);
		assert_eq!(h.section_header_offset, 0);
	}

	#[test]
	fn explicit_entry_overrides_default() {
		let bytes = ElfBuilder::new()
			.exec_segment(0x0010_0000, &nops(2))
			.entry(0x0010_0004)
			.build();
		assert_eq!(ElfHeader::parse(&bytes).unwrap().entry, 0x0010_0004);
	}

	#[test]
	fn no_segments_means_zero_program_headers_and_entry() {
		let h = ElfHeader::parse(&ElfBuilder::new().build()).unwrap();
		assert_eq!(h.program_header_count, 0);
		assert_eq!(h.entry, 0);
	}

	#[test]
	fn sections_add_null_and_string_table_entries() {
		let built = ElfBuilder::new()
			.exec_segment(0x0010_0000, &nops(4))
			.section(".text", SHT_PROGBITS, 6, 0x0010_0000, &[0; 16])
			.section(".vudata", SHT_PROGBITS, 2, 0, &[7; 8])
			.build_layout();
		let h = ElfHeader::parse(&built.bytes).unwrap();
		assert_eq!(h.section_header_count, 4);
		assert_eq!(h.section_name_index, 3);
		assert_eq!(h.section_header_entry_size, 40);
		let end = h.section_header_offset as usize + 4 * 40;
		assert_eq!(built.bytes.len(), end);
	}

	#[test]
	fn layout_reports_offsets_of_segments_and_blobs() {
		let built = ElfBuilder::new()
			.exec_segment(0x0010_0000, &[0xdead_beef])
			.blob(b"BLOB")
			.build_layout();
		let so = built.segment_offsets[0] as usize;
		assert_eq!(&built.bytes[so..so + 4], &0xdead_beefu32.to_le_bytes());
		let bo = built.blob_offsets[0] as usize;
		assert_eq!(&built.bytes[bo..bo + 4], b"BLOB");
		assert_eq!(bo % 16, 0);
	}

	#[test]
	fn output_is_deterministic() {
		let b = ElfBuilder::new().exec_segment(0x0010_0000, &nops(3));
		assert_eq!(b.build(), b.build());
	}

	#[test]
	fn patch_helpers_reject_out_of_range() {
		let mut v = vec![0u8; 4];
		assert!(patch_u32(&mut v, 0, 0x0102_0304));
		assert_eq!(v, [4, 3, 2, 1]);
		assert!(!patch_u32(&mut v, 1, 0));
		assert!(!patch_u16(&mut v, usize::MAX, 0));
	}

	#[test]
	fn encoders_match_known_encodings() {
		assert_eq!(asm::addiu(asm::V1, asm::ZERO, -60), 0x2403_ffc4);
		assert_eq!(asm::jr(asm::RA), 0x03e0_0008);
		assert_eq!(asm::syscall(), 0x0000_000c);
		assert_eq!(asm::jal(0x0010_0008), 0x0c04_0002);
		assert_eq!(asm::lw(2, 29, 16), 0x8fa2_0010);
	}
}
