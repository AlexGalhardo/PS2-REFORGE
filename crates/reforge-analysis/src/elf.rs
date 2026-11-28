use crate::error::ElfError;
use crate::limits::AnalysisLimits;
use crate::reader::Reader;
use crate::warning::{
	AnalysisWarning, W02_SEGMENT_OUTSIDE_MEMORY, W03_EXTENDED_SECTION_COUNT, WarningSink,
};

/// `e_machine` value for MIPS.
pub const EM_MIPS: u16 = 8;

const HEADER_LEN: usize = 52;
const MAGIC: &[u8; 4] = b"\x7fELF";
const CLASS_32: u8 = 1;
const DATA_LITTLE_ENDIAN: u8 = 1;

/// Fields of an ELF32 little-endian MIPS file header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElfHeader {
	/// Object file type (`e_type`).
	pub file_type: u16,
	/// Entry point address.
	pub entry: u32,
	/// Program header table offset.
	pub program_header_offset: u32,
	/// Section header table offset.
	pub section_header_offset: u32,
	/// Processor flags.
	pub flags: u32,
	/// Size of one program header entry.
	pub program_header_entry_size: u16,
	/// Number of program headers.
	pub program_header_count: u16,
	/// Size of one section header entry.
	pub section_header_entry_size: u16,
	/// Number of section headers.
	pub section_header_count: u16,
	/// Section name string table index.
	pub section_name_index: u16,
}

impl ElfHeader {
	/// Reads the header from the start of `bytes`.
	///
	/// # Errors
	///
	/// Returns [`ElfError`] if the input is truncated or is not an ELF32
	/// little-endian MIPS file.
	pub fn parse(bytes: &[u8]) -> Result<Self, ElfError> {
		let truncated = ElfError::Truncated {
			needed: HEADER_LEN,
			got: bytes.len(),
		};
		let prefix = bytes.get(..MAGIC.len()).unwrap_or(bytes);
		if MAGIC.get(..prefix.len()) != Some(prefix) {
			return Err(ElfError::BadMagic);
		}
		if bytes.len() < HEADER_LEN {
			return Err(truncated);
		}
		let mut r = Reader::new(bytes);
		let header = (|| -> Result<Self, ElfError> {
			r.skip(4)?;
			let class = r.u8()?;
			if class != CLASS_32 {
				return Err(ElfError::UnsupportedClass(class));
			}
			let data = r.u8()?;
			if data != DATA_LITTLE_ENDIAN {
				return Err(ElfError::UnsupportedEndianness(data));
			}
			r.skip(10)?;
			let file_type = r.u16()?;
			let machine = r.u16()?;
			if machine != EM_MIPS {
				return Err(ElfError::UnsupportedMachine(machine));
			}
			r.skip(4)?;
			let entry = r.u32()?;
			let program_header_offset = r.u32()?;
			let section_header_offset = r.u32()?;
			let flags = r.u32()?;
			r.skip(2)?;
			Ok(Self {
				file_type,
				entry,
				program_header_offset,
				section_header_offset,
				flags,
				program_header_entry_size: r.u16()?,
				program_header_count: r.u16()?,
				section_header_entry_size: r.u16()?,
				section_header_count: r.u16()?,
				section_name_index: r.u16()?,
			})
		})();
		header.map_err(|e| match e {
			ElfError::OutOfRange { .. } => truncated,
			other => other,
		})
	}
}

const PT_LOAD: u32 = 1;
const PF_X: u32 = 1;
const SHT_NULL: u32 = 0;
const SHT_NOBITS: u32 = 8;
const PHDR_LEN: usize = 32;
const SHDR_LEN: usize = 40;
/// Size of the main-memory window of the console.
const MAIN_MEMORY_BYTES: u64 = 32 * 1024 * 1024;

/// A loadable segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentInfo {
	/// Index in the program header table.
	pub index: u32,
	/// Virtual address.
	pub vaddr: u32,
	/// Offset of the data in the file.
	pub file_offset: u32,
	/// Bytes present in the file.
	pub file_size: u32,
	/// Bytes in memory.
	pub mem_size: u32,
	/// Permission flags (`PF_*`).
	pub flags: u32,
}

impl SegmentInfo {
	/// True when the execute flag is set.
	#[must_use]
	pub fn is_executable(&self) -> bool {
		self.flags & PF_X != 0
	}
}

/// A section; null sections are not listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionInfo {
	/// Name, printable ASCII, at most `max_name_len` bytes.
	pub name: String,
	/// Section type (`SHT_*`).
	pub section_type: u32,
	/// Section flags.
	pub flags: u32,
	/// Virtual address.
	pub addr: u32,
	/// Offset in the file.
	pub offset: u32,
	/// Size in bytes.
	pub size: u32,
}

/// Result of [`parse_elf`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfInfo {
	/// The file header.
	pub header: ElfHeader,
	/// Loadable segments in table order.
	pub segments: Vec<SegmentInfo>,
	/// Non-null sections in table order.
	pub sections: Vec<SectionInfo>,
	/// Findings that do not fail parsing.
	pub warnings: Vec<AnalysisWarning>,
	/// Names of limits that dropped information (not errors).
	pub limits_hit: Vec<&'static str>,
}

fn to_usize(v: u64) -> usize {
	usize::try_from(v).unwrap_or(usize::MAX)
}

/// Validates a table `offset + count * entsize` against the file length.
fn check_table(
	table: &'static str,
	offset: u32,
	count: u16,
	entsize: usize,
	len: usize,
) -> Result<usize, ElfError> {
	let bad = ElfError::MalformedTable { table };
	let extent = u64::from(count)
		.checked_mul(entsize as u64)
		.and_then(|b| b.checked_add(u64::from(offset)))
		.ok_or(bad)?;
	if extent > len as u64 {
		return Err(bad);
	}
	Ok(to_usize(u64::from(offset)))
}

/// Length of the NUL-terminated name at the start of `tail`, looking at no
/// more than `max_len + 1` bytes so that the scan is bounded by the name cap
/// and not by the table size. A name longer than the cap yields the cap (the
/// caller truncates anyway); `None` means `tail` ends before any NUL within
/// the window, that is, the name is unterminated.
pub(crate) fn name_len(tail: &[u8], max_len: usize) -> Option<usize> {
	let window = tail.get(..max_len.saturating_add(1)).unwrap_or(tail);
	match window.iter().position(|&b| b == 0) {
		Some(n) => Some(n),
		None if tail.len() > window.len() => Some(max_len),
		None => None,
	}
}

/// Replaces non-printable bytes and caps the length.
pub(crate) fn sanitise_name(raw: &[u8], max_len: usize) -> String {
	raw.iter()
		.take(max_len)
		.map(|&b| {
			if (0x20..0x7f).contains(&b) {
				char::from(b)
			} else {
				'?'
			}
		})
		.collect()
}

fn parse_segments(
	bytes: &[u8],
	header: &ElfHeader,
	limits: &AnalysisLimits,
	sink: &mut WarningSink,
) -> Result<Vec<SegmentInfo>, ElfError> {
	if header.program_header_count == 0 {
		return Ok(Vec::new());
	}
	if usize::from(header.program_header_entry_size) != PHDR_LEN {
		return Err(ElfError::BadEntrySize {
			table: "program headers",
			size: header.program_header_entry_size,
		});
	}
	if header.program_header_count > limits.max_program_headers {
		return Err(ElfError::LimitExceeded {
			limit: "max_program_headers",
		});
	}
	let start = check_table(
		"program headers",
		header.program_header_offset,
		header.program_header_count,
		PHDR_LEN,
		bytes.len(),
	)?;
	let mut r = Reader::at(bytes, start)?;
	let mut out = Vec::new();
	for index in 0..u32::from(header.program_header_count) {
		let p_type = r.u32()?;
		let file_offset = r.u32()?;
		let vaddr = r.u32()?;
		r.skip(4)?;
		let file_size = r.u32()?;
		let mem_size = r.u32()?;
		let flags = r.u32()?;
		r.skip(4)?;
		if p_type != PT_LOAD {
			continue;
		}
		let bad = |reason| ElfError::InvalidSegment { index, reason };
		if file_size > mem_size {
			return Err(bad("file size exceeds memory size"));
		}
		if u64::from(file_offset) + u64::from(file_size) > bytes.len() as u64 {
			return Err(bad("data lies outside the file"));
		}
		let mem_end = u64::from(vaddr) + u64::from(mem_size);
		if mem_end > u64::from(u32::MAX) + 1 {
			return Err(bad("address range overflows"));
		}
		if mem_size > 0 && mem_end > MAIN_MEMORY_BYTES {
			sink.push(
				W02_SEGMENT_OUTSIDE_MEMORY,
				"segment outside main memory window",
				format!("segment {index}"),
			);
		}
		out.push(SegmentInfo {
			index,
			vaddr,
			file_offset,
			file_size,
			mem_size,
			flags,
		});
	}
	check_overlap(&out)?;
	Ok(out)
}

/// Executable segments must not share file bytes: the sweep then reads each
/// byte at most once and its work is bounded by the file size (D-2 treats the
/// aliasing of code as an illegal overlap). Reported as an invalid segment
/// naming the later index so that the public error type is unchanged.
fn check_executable_file_ranges(segments: &[SegmentInfo]) -> Result<(), ElfError> {
	for (i, a) in segments.iter().enumerate() {
		if !a.is_executable() || a.file_size == 0 {
			continue;
		}
		let a_end = u64::from(a.file_offset) + u64::from(a.file_size);
		for b in segments.iter().skip(i + 1) {
			if !b.is_executable() || b.file_size == 0 {
				continue;
			}
			let b_end = u64::from(b.file_offset) + u64::from(b.file_size);
			if u64::from(a.file_offset) < b_end && u64::from(b.file_offset) < a_end {
				return Err(ElfError::InvalidSegment {
					index: b.index,
					reason: "executable segments share file bytes",
				});
			}
		}
	}
	Ok(())
}

/// Loadable segments must not intersect in memory, and executable ones must
/// not share file bytes; other file overlap is allowed and empty segments
/// occupy no address.
fn check_overlap(segments: &[SegmentInfo]) -> Result<(), ElfError> {
	check_executable_file_ranges(segments)?;
	for (i, a) in segments.iter().enumerate() {
		if a.mem_size == 0 {
			continue;
		}
		let a_end = u64::from(a.vaddr) + u64::from(a.mem_size);
		for b in segments.iter().skip(i + 1) {
			if b.mem_size == 0 {
				continue;
			}
			let b_end = u64::from(b.vaddr) + u64::from(b.mem_size);
			if u64::from(a.vaddr) < b_end && u64::from(b.vaddr) < a_end {
				return Err(ElfError::OverlappingSegments {
					first: a.index,
					second: b.index,
				});
			}
		}
	}
	Ok(())
}

struct RawSection {
	name_offset: u32,
	section_type: u32,
	flags: u32,
	addr: u32,
	offset: u32,
	size: u32,
}

fn read_section(r: &mut Reader<'_>) -> Result<RawSection, ElfError> {
	let name_offset = r.u32()?;
	let section_type = r.u32()?;
	let flags = r.u32()?;
	let addr = r.u32()?;
	let offset = r.u32()?;
	let size = r.u32()?;
	r.skip(16)?;
	Ok(RawSection {
		name_offset,
		section_type,
		flags,
		addr,
		offset,
		size,
	})
}

fn section_bytes<'a>(bytes: &'a [u8], s: &RawSection, i: usize) -> Result<&'a [u8], ElfError> {
	let bad = ElfError::InvalidSection {
		index: u32::try_from(i).unwrap_or(u32::MAX),
		reason: "data lies outside the file",
	};
	let start = to_usize(u64::from(s.offset));
	let end = start.checked_add(to_usize(u64::from(s.size))).ok_or(bad)?;
	bytes.get(start..end).ok_or(bad)
}

fn parse_sections(
	bytes: &[u8],
	header: &ElfHeader,
	limits: &AnalysisLimits,
	sink: &mut WarningSink,
) -> Result<Vec<SectionInfo>, ElfError> {
	if header.section_header_count == 0 {
		if header.section_header_offset != 0 {
			sink.push(
				W03_EXTENDED_SECTION_COUNT,
				"extended section count not followed",
				String::new(),
			);
		}
		return Ok(Vec::new());
	}
	if usize::from(header.section_header_entry_size) != SHDR_LEN {
		return Err(ElfError::BadEntrySize {
			table: "section headers",
			size: header.section_header_entry_size,
		});
	}
	if header.section_header_count > limits.max_section_headers {
		return Err(ElfError::LimitExceeded {
			limit: "max_section_headers",
		});
	}
	let start = check_table(
		"section headers",
		header.section_header_offset,
		header.section_header_count,
		SHDR_LEN,
		bytes.len(),
	)?;
	let mut r = Reader::at(bytes, start)?;
	let mut raw = Vec::new();
	for _ in 0..header.section_header_count {
		raw.push(read_section(&mut r)?);
	}
	let name_index = usize::from(header.section_name_index);
	let strtab: &[u8] = if name_index == 0 {
		&[]
	} else {
		let st = raw.get(name_index).ok_or(ElfError::InvalidSection {
			index: u32::from(header.section_name_index),
			reason: "name table index out of range",
		})?;
		// NOBITS occupies no file space (ELF gABI), so such a table is empty.
		let table: &[u8] = if st.section_type == SHT_NOBITS {
			&[]
		} else {
			section_bytes(bytes, st, name_index)?
		};
		// The per-name scan is bounded by the name cap, so it cannot see that a
		// name longer than the cap has no NUL; a table whose last byte is not NUL
		// has an unterminated final name, so it is refused once, here.
		if table.last().is_some_and(|&b| b != 0) {
			return Err(ElfError::InvalidSection {
				index: u32::from(header.section_name_index),
				reason: "section name table not terminated",
			});
		}
		table
	};
	let mut out = Vec::new();
	for (i, s) in raw.iter().enumerate() {
		let index = u32::try_from(i).unwrap_or(u32::MAX);
		if s.section_type == SHT_NULL {
			continue;
		}
		if s.section_type != SHT_NOBITS {
			section_bytes(bytes, s, i)?;
		}
		let name = if strtab.is_empty() {
			String::new()
		} else {
			let tail = strtab.get(to_usize(u64::from(s.name_offset))..).ok_or(
				ElfError::InvalidSection {
					index,
					reason: "name offset outside string table",
				},
			)?;
			let n = name_len(tail, limits.max_name_len).ok_or(ElfError::InvalidSection {
				index,
				reason: "section name not terminated",
			})?;
			sanitise_name(tail.get(..n).unwrap_or_default(), limits.max_name_len)
		};
		out.push(SectionInfo {
			name,
			section_type: s.section_type,
			flags: s.flags,
			addr: s.addr,
			offset: s.offset,
			size: s.size,
		});
	}
	Ok(out)
}

/// Parses an ELF32 little-endian MIPS file: header, loadable segments and
/// sections, with every offset and count validated against `limits` and the
/// input length.
///
/// # Errors
///
/// Returns [`ElfError`] for a malformed or oversized file; see
/// [`ElfError::code`] for the registered code of each case.
pub fn parse_elf(bytes: &[u8], limits: &AnalysisLimits) -> Result<ElfInfo, ElfError> {
	if bytes.len() as u64 > limits.max_elf_bytes {
		return Err(ElfError::LimitExceeded {
			limit: "max_elf_bytes",
		});
	}
	let header = ElfHeader::parse(bytes)?;
	let mut sink = WarningSink::new(limits.max_warnings);
	let segments = parse_segments(bytes, &header, limits, &mut sink)?;
	let sections = parse_sections(bytes, &header, limits, &mut sink)?;
	let limits_hit = if sink.dropped {
		vec!["max_warnings"]
	} else {
		Vec::new()
	};
	Ok(ElfInfo {
		header,
		segments,
		sections,
		warnings: sink.items,
		limits_hit,
	})
}

#[cfg(test)]
mod parse_tests {
	use super::*;
	use crate::test_support::{
		ElfBuilder, PF_R, SHT_PROGBITS, asm, len32, offsets, patch_u16, patch_u32,
	};

	fn limits() -> AnalysisLimits {
		AnalysisLimits::default()
	}

	fn base() -> Vec<u8> {
		ElfBuilder::new()
			.exec_segment(0x0010_0000, &[asm::nop(); 8])
			.data_segment(0x0020_0000, &[1, 2, 3, 4], 28)
			.section(".text", SHT_PROGBITS, 6, 0x0010_0000, &[0; 32])
			.section(".data", SHT_PROGBITS, 3, 0x0020_0000, &[1; 4])
			.build()
	}

	#[test]
	fn parses_segments_and_sections() {
		let info = parse_elf(&base(), &limits()).unwrap();
		assert_eq!(info.segments.len(), 2);
		let s0 = info.segments[0];
		assert_eq!((s0.vaddr, s0.file_size, s0.mem_size), (0x0010_0000, 32, 32));
		assert!(s0.is_executable());
		let s1 = info.segments[1];
		assert_eq!((s1.file_size, s1.mem_size), (4, 32));
		assert!(!s1.is_executable());
		let names: Vec<_> = info.sections.iter().map(|s| s.name.as_str()).collect();
		assert_eq!(names, [".text", ".data", ".shstrtab"]);
		assert!(info.warnings.is_empty() && info.limits_hit.is_empty());
	}

	#[test]
	fn file_without_tables_is_valid() {
		let bytes = ElfBuilder::new().build();
		let info = parse_elf(&bytes, &limits()).unwrap();
		assert!(info.segments.is_empty() && info.sections.is_empty());
	}

	#[test]
	fn non_load_segments_are_skipped() {
		let mut b = base();
		// First program header: type PT_NOTE with nonsense sizes.
		patch_u32(&mut b, 52, 4);
		patch_u32(&mut b, 52 + 16, 0xffff_ffff);
		let info = parse_elf(&b, &limits()).unwrap();
		assert_eq!(info.segments.len(), 1);
		assert_eq!(info.segments[0].index, 1);
	}

	fn code(bytes: &[u8]) -> Option<&'static str> {
		parse_elf(bytes, &limits()).unwrap_err().code()
	}

	#[test]
	fn rejects_zero_and_wrong_entry_sizes() {
		let mut b = base();
		patch_u16(&mut b, offsets::PHENTSIZE, 0);
		assert_eq!(code(&b), Some("RF-ELF-003"));
		let mut b = base();
		patch_u16(&mut b, offsets::SHENTSIZE, 39);
		assert_eq!(code(&b), Some("RF-ELF-003"));
	}

	#[test]
	fn rejects_tables_beyond_the_file() {
		let mut b = base();
		let n = len32(&b) - 8;
		patch_u32(&mut b, offsets::PHOFF, n);
		assert_eq!(code(&b), Some("RF-ELF-003"));
		let mut b = base();
		let n = len32(&b) - 8;
		patch_u32(&mut b, offsets::SHOFF, n);
		assert_eq!(code(&b), Some("RF-ELF-003"));
	}

	#[test]
	fn rejects_overflowing_table_extent() {
		let mut b = base();
		patch_u32(&mut b, offsets::PHOFF, u32::MAX);
		assert_eq!(code(&b), Some("RF-ELF-003"));
		let mut b = base();
		patch_u32(&mut b, offsets::SHOFF, u32::MAX - 10);
		assert_eq!(code(&b), Some("RF-ELF-003"));
	}

	#[test]
	fn huge_counts_are_limit_errors() {
		let mut b = base();
		patch_u16(&mut b, offsets::SHNUM, u16::MAX);
		let e = parse_elf(&b, &limits()).unwrap_err();
		assert_eq!(
			e,
			ElfError::LimitExceeded {
				limit: "max_section_headers"
			}
		);
		assert_eq!(e.code(), Some("RF-ELF-004"));
		let mut b = base();
		patch_u16(&mut b, offsets::PHNUM, 257);
		assert_eq!(
			parse_elf(&b, &limits()).unwrap_err(),
			ElfError::LimitExceeded {
				limit: "max_program_headers"
			}
		);
	}

	#[test]
	fn file_size_limit_applies_before_parsing() {
		let l = AnalysisLimits {
			max_elf_bytes: 10,
			..limits()
		};
		assert_eq!(
			parse_elf(&base(), &l).unwrap_err(),
			ElfError::LimitExceeded {
				limit: "max_elf_bytes"
			}
		);
		let b = base();
		let exact = AnalysisLimits {
			max_elf_bytes: b.len() as u64,
			..limits()
		};
		assert!(parse_elf(&b, &exact).is_ok());
	}

	#[test]
	fn rejects_inconsistent_segments() {
		// filesz > memsz
		let mut b = base();
		patch_u32(&mut b, 52 + 16, 64);
		patch_u32(&mut b, 52 + 20, 32);
		assert_eq!(code(&b), Some("RF-ELF-004"));
		// data outside the file
		let mut b = base();
		let n = len32(&b) - 8;
		patch_u32(&mut b, 52 + 4, n);
		assert_eq!(code(&b), Some("RF-ELF-004"));
		// address overflow
		let mut b = base();
		patch_u32(&mut b, 52 + 8, 0xffff_fff0);
		patch_u32(&mut b, 52 + 20, 0x20);
		assert_eq!(code(&b), Some("RF-ELF-004"));
		// offset + size overflowing u32
		let mut b = base();
		patch_u32(&mut b, 52 + 4, u32::MAX);
		assert_eq!(code(&b), Some("RF-ELF-004"));
	}

	#[test]
	fn segment_ending_exactly_at_4_gib_is_accepted_with_warning() {
		let mut b = base();
		patch_u32(&mut b, 52 + 8, 0xffff_ffe0);
		let info = parse_elf(&b, &limits()).unwrap();
		assert_eq!(info.warnings[0].code, "RF-ELF-W02");
		assert_eq!(info.warnings[0].context, "segment 0");
	}

	#[test]
	fn segment_outside_main_memory_warns_only_when_non_empty() {
		let b = ElfBuilder::new()
			.exec_segment(0x0200_0000, &[0])
			.segment(0x0300_0000, Vec::new(), 0, PF_R | PF_X)
			.build();
		let info = parse_elf(&b, &limits()).unwrap();
		assert_eq!(info.warnings.len(), 1);
		assert_eq!(info.warnings[0].context, "segment 0");
		let edge = ElfBuilder::new()
			.segment(0x01ff_fffc, vec![0; 4], 0, PF_R)
			.build();
		assert_eq!(parse_elf(&edge, &limits()).unwrap().warnings.len(), 0);
	}

	#[test]
	fn extended_section_count_warns_and_yields_no_sections() {
		let mut b = base();
		patch_u16(&mut b, offsets::SHNUM, 0);
		let info = parse_elf(&b, &limits()).unwrap();
		assert_eq!(info.sections.len(), 0);
		assert_eq!(info.warnings[0].code, "RF-ELF-W03");
	}

	#[test]
	fn section_data_outside_file_is_rejected() {
		let mut b = base();
		let shoff = u32::from_le_bytes(b[32..36].try_into().unwrap()) as usize;
		// first real section: offset field at +16, size at +20
		patch_u32(&mut b, shoff + 40 + 20, 0x10_0000);
		assert_eq!(code(&b), Some("RF-ELF-004"));
	}

	#[test]
	fn bad_name_table_index_and_unterminated_names() {
		let mut b = base();
		patch_u16(&mut b, offsets::SHSTRNDX, 40);
		assert_eq!(code(&b), Some("RF-ELF-004"));

		// Unterminated: make the last byte of the string table non-zero and
		// point the last name at it.
		let built = ElfBuilder::new()
			.section(".text", SHT_PROGBITS, 6, 0, &[0; 4])
			.build_layout();
		let mut b = built.bytes.clone();
		let shoff = u32::from_le_bytes(b[32..36].try_into().unwrap()) as usize;
		let stroff =
			u32::from_le_bytes(b[shoff + 80 + 16..shoff + 80 + 20].try_into().unwrap()) as usize;
		let strsize =
			u32::from_le_bytes(b[shoff + 80 + 20..shoff + 80 + 24].try_into().unwrap()) as usize;
		b[stroff + strsize - 1] = b'x';
		let err = parse_elf(&b, &limits()).unwrap_err();
		assert_eq!(err.code(), Some("RF-ELF-004"));
		assert!(err.to_string().starts_with("section 2:"), "{err}");
	}

	#[test]
	fn long_unterminated_name_table_is_malformed() {
		let long = "a".repeat(100);
		let built = ElfBuilder::new()
			.section(&long, SHT_PROGBITS, 0, 0, &[0; 4])
			.build_layout();
		let mut b = built.bytes.clone();
		let shoff = u32::from_le_bytes(b[32..36].try_into().unwrap()) as usize;
		let strsize =
			u32::from_le_bytes(b[shoff + 80 + 20..shoff + 80 + 24].try_into().unwrap()) as usize;
		assert!(strsize > 101);
		// Point the table's own name at the long name, so that the long name is
		// the only kind of name referenced.
		let first = b[shoff + 40..shoff + 44].to_vec();
		b[shoff + 80..shoff + 84].copy_from_slice(&first);
		let long_offset = u32::from_le_bytes(first.try_into().unwrap());
		// Cover the long name and its NUL: accepted.
		patch_u32(&mut b, shoff + 80 + 20, long_offset + 101);
		assert!(parse_elf(&b, &limits()).is_ok());
		// Cut the table inside the long name (70 bytes, past the 64-byte cap,
		// no NUL): the bounded scan alone would accept it truncated.
		patch_u32(&mut b, shoff + 80 + 20, long_offset + 70);
		let err = parse_elf(&b, &limits()).unwrap_err();
		assert_eq!(err.code(), Some("RF-ELF-004"));
		assert!(err.to_string().starts_with("section 2:"), "{err}");
	}

	#[test]
	fn names_are_sanitised_and_capped() {
		let long = "a".repeat(100);
		let b = ElfBuilder::new()
			.section("a\u{1}b\u{7f}", SHT_PROGBITS, 0, 0, &[])
			.section(&long, SHT_PROGBITS, 0, 0, &[])
			.build();
		let info = parse_elf(&b, &limits()).unwrap();
		assert_eq!(info.sections[0].name, "a?b?");
		assert_eq!(info.sections[1].name.len(), 64);
		let tight = AnalysisLimits {
			max_name_len: 2,
			..limits()
		};
		assert_eq!(parse_elf(&b, &tight).unwrap().sections[0].name, "a?");
	}

	#[test]
	fn empty_or_nobits_name_table_gives_empty_names_without_warning() {
		// Current behaviour, documented: SDD-020 registers no warning for it.
		// A zero-size table leaves every name empty, silently.
		let built = ElfBuilder::new()
			.section(".text", SHT_PROGBITS, 6, 0, &[0; 4])
			.build_layout();
		let shoff = u32::from_le_bytes(built.bytes[32..36].try_into().unwrap()) as usize;
		let table = shoff + 80;
		assert_eq!(
			parse_elf(&built.bytes, &limits()).unwrap().sections[0].name,
			".text"
		);

		let mut empty = built.bytes.clone();
		patch_u32(&mut empty, table + 20, 0);
		let info = parse_elf(&empty, &limits()).unwrap();
		assert_eq!(info.sections[0].name, "");
		assert_eq!(info.warnings.len(), 0);

		// A NOBITS table occupies no file space, so it is empty too, whatever
		// its size field says.
		let mut nobits = built.bytes.clone();
		patch_u32(&mut nobits, table + 4, SHT_NOBITS);
		let info = parse_elf(&nobits, &limits()).unwrap();
		assert_eq!(info.sections[0].name, "");
		assert_eq!(info.warnings.len(), 0);
		patch_u32(&mut nobits, table + 20, u32::MAX);
		let info = parse_elf(&nobits, &limits()).unwrap();
		assert_eq!(info.sections[0].name, "");
		assert_eq!(info.warnings.len(), 0);

		// SDD-020 is silent on name offsets, so an empty table accepts any
		// `sh_name` (empty name), unlike a non-empty table, which rejects an
		// offset outside it with RF-ELF-004.
		let mut off = empty.clone();
		patch_u32(&mut off, shoff + 40, 999);
		assert_eq!(parse_elf(&off, &limits()).unwrap().sections[0].name, "");
	}

	#[test]
	fn warnings_are_capped_and_reported() {
		let mut b = ElfBuilder::new();
		for i in 0..3u32 {
			b = b.segment(0x0300_0000 + i * 16, vec![0; 4], 0, PF_R);
		}
		let l = AnalysisLimits {
			max_warnings: 2,
			..limits()
		};
		let info = parse_elf(&b.build(), &l).unwrap();
		assert_eq!(info.warnings.len(), 2);
		assert_eq!(info.limits_hit, ["max_warnings"]);
	}

	#[test]
	fn every_truncation_of_a_valid_file_is_an_error_or_ok_never_a_panic() {
		let b = base();
		for len in 0..b.len() {
			let _ = parse_elf(&b[..len], &limits());
		}
	}

	#[test]
	fn header_errors_pass_through() {
		assert_eq!(code(b"MZ\x00\x00"), Some("RF-ELF-001"));
		assert_eq!(code(&[]), Some("RF-ELF-003"));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sample() -> Vec<u8> {
		let mut b = vec![0u8; HEADER_LEN];
		b[..4].copy_from_slice(MAGIC);
		b[4] = 1;
		b[5] = 1;
		b[6] = 1;
		b[16..18].copy_from_slice(&2u16.to_le_bytes());
		b[18..20].copy_from_slice(&EM_MIPS.to_le_bytes());
		b[24..28].copy_from_slice(&0x0010_0008u32.to_le_bytes());
		b[28..32].copy_from_slice(&52u32.to_le_bytes());
		b[32..36].copy_from_slice(&0x1234u32.to_le_bytes());
		b[36..40].copy_from_slice(&0x2000_0000u32.to_le_bytes());
		b[42..44].copy_from_slice(&32u16.to_le_bytes());
		b[44..46].copy_from_slice(&3u16.to_le_bytes());
		b[46..48].copy_from_slice(&40u16.to_le_bytes());
		b[48..50].copy_from_slice(&7u16.to_le_bytes());
		b[50..52].copy_from_slice(&6u16.to_le_bytes());
		b
	}

	#[test]
	fn parses_valid_header() {
		let h = ElfHeader::parse(&sample()).unwrap();
		assert_eq!(h.file_type, 2);
		assert_eq!(h.entry, 0x0010_0008);
		assert_eq!(h.program_header_offset, 52);
		assert_eq!(h.section_header_offset, 0x1234);
		assert_eq!(h.flags, 0x2000_0000);
		assert_eq!(h.program_header_entry_size, 32);
		assert_eq!(h.program_header_count, 3);
		assert_eq!(h.section_header_entry_size, 40);
		assert_eq!(h.section_header_count, 7);
		assert_eq!(h.section_name_index, 6);
	}

	#[test]
	fn every_truncation_is_an_error_not_a_panic() {
		let full = sample();
		for len in 0..HEADER_LEN {
			assert!(ElfHeader::parse(&full[..len]).is_err(), "len {len}");
		}
		assert_eq!(
			ElfHeader::parse(&full[..10]),
			Err(ElfError::Truncated {
				needed: 52,
				got: 10
			})
		);
		assert_eq!(
			ElfHeader::parse(&[]),
			Err(ElfError::Truncated { needed: 52, got: 0 })
		);
	}

	#[test]
	fn rejects_wrong_files() {
		let mut b = sample();
		b[0] = 0;
		assert_eq!(ElfHeader::parse(&b), Err(ElfError::BadMagic));
		let mut b = sample();
		b[4] = 2;
		assert_eq!(ElfHeader::parse(&b), Err(ElfError::UnsupportedClass(2)));
		let mut b = sample();
		b[5] = 2;
		assert_eq!(
			ElfHeader::parse(&b),
			Err(ElfError::UnsupportedEndianness(2))
		);
		let mut b = sample();
		b[18..20].copy_from_slice(&62u16.to_le_bytes());
		assert_eq!(ElfHeader::parse(&b), Err(ElfError::UnsupportedMachine(62)));
		assert_eq!(ElfHeader::parse(b"MZ"), Err(ElfError::BadMagic));
	}
}

#[cfg(test)]
mod name_len_tests {
	use super::name_len;

	#[test]
	fn finds_a_nul_inside_the_window() {
		assert_eq!(name_len(b"abc\0def", 8), Some(3));
		assert_eq!(name_len(b"\0abc", 8), Some(0));
		assert_eq!(name_len(b"abcd\0", 4), Some(4));
	}

	#[test]
	fn long_names_are_capped_without_scanning_further() {
		let mut tail = vec![b'a'; 1000];
		tail.push(0);
		assert_eq!(name_len(&tail, 4), Some(4));
		assert_eq!(name_len(b"abcdef", 4), Some(4));
	}

	#[test]
	fn short_unterminated_tails_are_rejected() {
		assert_eq!(name_len(b"abcde", 4), None);
		assert_eq!(name_len(b"", 4), None);
		assert_eq!(name_len(b"abc", 4), None);
	}
}
