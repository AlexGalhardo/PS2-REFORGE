//! IOP module inspection.
//!
//! Layout assumed here (decision D-9 of EPIC-003, from the public PS2
//! developer documentation of the IOP relocatable module format): the file is
//! an ELF32 little-endian MIPS file whose `e_type` is `0xFF80`; a section of
//! type `0x70000080` (named `.iopmod`) holds, little-endian,
//! `moduleinfo u32, entry u32, gp u32, text_size u32, data_size u32,
//! bss_size u32, version u16`, then the module name, NUL-terminated. The
//! version is `major << 8 | minor`. Everything about that layout lives in
//! [`layout`]; the test builder uses the same constants.

use crate::elf::{ElfInfo, SegmentInfo, parse_elf, sanitise_name};
use crate::error::ElfError;
use crate::limits::AnalysisLimits;
use crate::reader::Reader;

/// Constants of the module information layout, shared with the test builder.
pub(crate) mod layout {
	/// `e_type` of IOP relocatable modules.
	pub(crate) const ET_IOPMOD: u16 = 0xff80;
	/// Section type of the module information section.
	pub(crate) const SHT_IOPMOD: u32 = 0x7000_0080;
	/// Conventional section name (used by the builder only).
	#[cfg(any(test, feature = "test-support"))]
	pub(crate) const SECTION_NAME: &str = ".iopmod";
	/// Offset of the version field inside the section.
	pub(crate) const VERSION_OFFSET: usize = 24;
	/// Offset of the name inside the section.
	pub(crate) const NAME_OFFSET: usize = 26;
}

/// Facts about one IOP module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IopModuleInfo {
	/// Module name, printable ASCII, capped at `max_name_len`.
	pub name: String,
	/// Version as `major.minor`.
	pub version: String,
	/// Size computed from the module's own tables, in bytes.
	pub size_bytes: u64,
	/// Loadable segment layout.
	pub segments: Vec<SegmentInfo>,
}

/// Highest file offset any table or data range of the module reaches.
fn extent(bytes_len: usize, elf: &ElfInfo) -> u64 {
	let h = &elf.header;
	let mut end = 52u64;
	let mut grow = |to: u64| end = end.max(to);
	if h.program_header_count > 0 {
		grow(u64::from(h.program_header_offset) + u64::from(h.program_header_count) * 32);
	}
	if h.section_header_count > 0 {
		grow(u64::from(h.section_header_offset) + u64::from(h.section_header_count) * 40);
	}
	for s in &elf.segments {
		grow(u64::from(s.file_offset) + u64::from(s.file_size));
	}
	for s in &elf.sections {
		if s.section_type != 8 {
			grow(u64::from(s.offset) + u64::from(s.size));
		}
	}
	end.min(bytes_len as u64)
}

/// Inspects `bytes` as an IOP module whose first byte is the ELF header.
/// Trailing bytes after the module's own extent are ignored.
///
/// # Errors
///
/// ELF-level failures pass through (`RF-ELF-001` to `RF-ELF-004`); a file that
/// parses but is not an IOP module, or lacks or truncates the module
/// information section, is [`ElfError::IopModule`] (`RF-ELF-005`); a module
/// larger than `max_module_bytes` is [`ElfError::LimitExceeded`].
pub fn inspect_iop_module(
	bytes: &[u8],
	limits: &AnalysisLimits,
) -> Result<IopModuleInfo, ElfError> {
	let elf = parse_elf(bytes, limits)?;
	if elf.header.file_type != layout::ET_IOPMOD {
		return Err(ElfError::IopModule {
			reason: "not an IOP module type",
		});
	}
	let info = elf
		.sections
		.iter()
		.find(|s| s.section_type == layout::SHT_IOPMOD)
		.ok_or(ElfError::IopModule {
			reason: "module information section missing",
		})?;
	let truncated = ElfError::IopModule {
		reason: "module information truncated",
	};
	let start = usize::try_from(info.offset).map_err(|_| truncated)?;
	let size = usize::try_from(info.size).map_err(|_| truncated)?;
	let data = start
		.checked_add(size)
		.and_then(|end| bytes.get(start..end))
		.ok_or(truncated)?;
	let mut r = Reader::at(data, layout::VERSION_OFFSET).map_err(|_| truncated)?;
	let version = r.u16().map_err(|_| truncated)?;
	let name_bytes = data.get(layout::NAME_OFFSET..).ok_or(truncated)?;
	let name_len = name_bytes
		.iter()
		.position(|&b| b == 0)
		.unwrap_or(name_bytes.len());
	let name = sanitise_name(
		name_bytes.get(..name_len).unwrap_or_default(),
		limits.max_name_len,
	);
	let size_bytes = extent(bytes.len(), &elf);
	if size_bytes > limits.max_module_bytes {
		return Err(ElfError::LimitExceeded {
			limit: "max_module_bytes",
		});
	}
	Ok(IopModuleInfo {
		name,
		version: format!("{}.{}", version >> 8, version & 0xff),
		size_bytes,
		segments: elf.segments,
	})
}

#[cfg(test)]
mod iop_module_tests {
	use super::*;
	use crate::test_support::{ElfBuilder, IopModuleBuilder, SHT_PROGBITS, asm, patch_u32};

	fn limits() -> AnalysisLimits {
		AnalysisLimits::default()
	}

	fn module() -> Vec<u8> {
		IopModuleBuilder::new("example_mod", 0x0102)
			.text(&[asm::nop(); 16])
			.data(&[1, 2, 3, 4])
			.bss(64)
			.build()
	}

	#[test]
	fn valid_module_reports_name_version_size_and_layout() {
		let bytes = module();
		let m = inspect_iop_module(&bytes, &limits()).unwrap();
		assert_eq!(m.name, "example_mod");
		assert_eq!(m.version, "1.2");
		assert_eq!(m.size_bytes, bytes.len() as u64);
		assert_eq!(m.segments.len(), 2);
		assert_eq!(m.segments[0].file_size, 64);
		assert_eq!(m.segments[1].mem_size, 68);
	}

	#[test]
	fn size_comes_from_tables_not_from_trailing_bytes() {
		let mut bytes = module();
		let n = bytes.len();
		bytes.extend_from_slice(&[0xaa; 1000]);
		let m = inspect_iop_module(&bytes, &limits()).unwrap();
		assert_eq!(m.size_bytes, n as u64);
	}

	#[test]
	fn wrong_type_and_missing_section_are_iop_errors() {
		let exe = ElfBuilder::new().exec_segment(0x1000, &[0]).build();
		let e = inspect_iop_module(&exe, &limits()).unwrap_err();
		assert_eq!(e.code(), Some("RF-ELF-005"));
		let no_info = ElfBuilder::new()
			.file_type(0xff80)
			.exec_segment(0, &[0])
			.section(".text", SHT_PROGBITS, 6, 0, &[0; 4])
			.build();
		let e = inspect_iop_module(&no_info, &limits()).unwrap_err();
		assert_eq!(
			e,
			ElfError::IopModule {
				reason: "module information section missing"
			}
		);
	}

	#[test]
	fn short_information_section_is_truncated_error() {
		let b = ElfBuilder::new()
			.file_type(0xff80)
			.section(".iopmod", 0x7000_0080, 0, 0, &[0; 25])
			.build();
		assert_eq!(
			inspect_iop_module(&b, &limits()).unwrap_err(),
			ElfError::IopModule {
				reason: "module information truncated"
			}
		);
		// 26 bytes: empty, unterminated name is accepted as empty.
		let b = ElfBuilder::new()
			.file_type(0xff80)
			.section(".iopmod", 0x7000_0080, 0, 0, &[0; 26])
			.build();
		assert_eq!(inspect_iop_module(&b, &limits()).unwrap().name, "");
	}

	#[test]
	fn truncated_files_fail_cleanly_at_every_length() {
		let bytes = module();
		for len in 0..bytes.len() {
			let _ = inspect_iop_module(&bytes[..len], &limits());
		}
		assert!(inspect_iop_module(&bytes[..bytes.len() - 1], &limits()).is_err());
		assert!(inspect_iop_module(&[], &limits()).is_err());
	}

	#[test]
	fn not_an_elf_passes_the_elf_code_through() {
		let e = inspect_iop_module(b"MZ\x00\x00", &limits()).unwrap_err();
		assert_eq!(e.code(), Some("RF-ELF-001"));
	}

	#[test]
	fn oversize_module_is_a_limit_error_at_the_boundary() {
		let bytes = module();
		let exact = AnalysisLimits {
			max_module_bytes: bytes.len() as u64,
			..limits()
		};
		assert!(inspect_iop_module(&bytes, &exact).is_ok());
		let tight = AnalysisLimits {
			max_module_bytes: bytes.len() as u64 - 1,
			..limits()
		};
		let e = inspect_iop_module(&bytes, &tight).unwrap_err();
		assert_eq!(
			e,
			ElfError::LimitExceeded {
				limit: "max_module_bytes"
			}
		);
		assert_eq!(e.code(), Some("RF-ELF-004"));
	}

	#[test]
	fn name_with_control_bytes_is_sanitised_and_capped() {
		let b = IopModuleBuilder::new("a\u{1}b\u{7f}c", 0).build();
		assert_eq!(inspect_iop_module(&b, &limits()).unwrap().name, "a?b?c");
		let long = IopModuleBuilder::new(&"n".repeat(200), 0).build();
		assert_eq!(inspect_iop_module(&long, &limits()).unwrap().name.len(), 64);
	}

	#[test]
	fn corrupt_section_table_is_rejected_by_the_elf_layer() {
		let mut b = module();
		patch_u32(&mut b, 32, u32::MAX - 4);
		assert_eq!(
			inspect_iop_module(&b, &limits()).unwrap_err().code(),
			Some("RF-ELF-003")
		);
	}
}
