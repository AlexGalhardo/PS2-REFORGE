//! IOP module inspection.
//!
//! Layout assumed here (decision D-9 of EPIC-003). Source: the IRX module
//! format as publicly documented for the open-source PS2SDK (the `.iopmod`
//! section of type `0x70000080`, `e_type` `0xFF80`); only these layout facts
//! are used, no SDK code was read or copied, and no document revision is
//! pinned (the layout is unverified against real modules until calibrated
//! locally, see the risk register of the plan). The file is
//! an ELF32 little-endian MIPS file whose `e_type` is `0xFF80`; a section of
//! type `0x70000080` (named `.iopmod`) holds, little-endian,
//! `moduleinfo u32, entry u32, gp u32, text_size u32, data_size u32,
//! bss_size u32, version u16`, then the module name, NUL-terminated. The
//! version is `major << 8 | minor`. Everything about that layout lives in
//! [`layout`]; the test builder uses the same constants.

use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::elf::{ElfHeader, ElfInfo, SegmentInfo, name_len, parse_elf, sanitise_name};
use crate::error::ElfError;
use crate::limits::AnalysisLimits;
use crate::reader::Reader;
use crate::warning::{AnalysisWarning, W04_IOP_MODULE_MALFORMED, WarningSink};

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

/// Where a module came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IopSource {
	/// Inspected directly through [`inspect_iop_module`].
	Standalone,
	/// Found inside the boot executable at this file offset.
	Embedded {
		/// Offset of the module's ELF header in the executable.
		offset: u64,
	},
	/// A module file supplied by the caller.
	DiscFile {
		/// File name as supplied, sanitised and capped.
		name: String,
	},
}

/// A module file supplied by the caller.
#[derive(Debug, Clone, Copy)]
pub struct ModuleFile<'a> {
	/// File name on the disc.
	pub name: &'a str,
	/// File contents.
	pub bytes: &'a [u8],
}

/// Facts about one IOP module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IopModuleInfo {
	/// Where the module was found.
	pub source: IopSource,
	/// Module name, printable ASCII, capped at `max_name_len`.
	pub name: String,
	/// Version as `major.minor`.
	pub version: String,
	/// Size computed from the module's own tables, in bytes.
	pub size_bytes: u64,
	/// SHA-256 of the module image (the first `size_bytes` bytes), lower-case hex.
	pub sha256: String,
	/// Loadable segment layout.
	pub segments: Vec<SegmentInfo>,
}

fn sha256_hex(bytes: &[u8]) -> String {
	let mut out = String::with_capacity(64);
	for b in Sha256::digest(bytes) {
		out.extend(char::from_digit(u32::from(b >> 4), 16));
		out.extend(char::from_digit(u32::from(b & 0xf), 16));
	}
	out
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
	let size_bytes = extent(bytes.len(), &elf);
	if size_bytes > limits.max_module_bytes {
		return Err(ElfError::LimitExceeded {
			limit: "max_module_bytes",
		});
	}
	let name_bytes = data.get(layout::NAME_OFFSET..).ok_or(truncated)?;
	// An unterminated name is accepted up to the end of the section.
	let name_len = name_len(name_bytes, limits.max_name_len).unwrap_or(name_bytes.len());
	let name = sanitise_name(
		name_bytes.get(..name_len).unwrap_or_default(),
		limits.max_name_len,
	);
	let image = usize::try_from(size_bytes)
		.ok()
		.and_then(|n| bytes.get(..n))
		.ok_or(truncated)?;
	Ok(IopModuleInfo {
		source: IopSource::Standalone,
		sha256: sha256_hex(image),
		name,
		version: format!("{}.{}", version >> 8, version & 0xff),
		size_bytes,
		segments: elf.segments,
	})
}

/// Most header-valid candidates examined per executable, so that overlapping
/// hostile headers cannot multiply the work.
const MAX_SCAN_CANDIDATES: u32 = 4096;
const MAGIC: &[u8; 4] = b"ELF";
const SCAN_BLOCK: usize = 64 * 1024;

/// Result of [`collect_iop_modules`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct IopInventory {
	/// Embedded modules by offset, then disc files in input order.
	pub(crate) modules: Vec<IopModuleInfo>,
	pub(crate) warnings: Vec<AnalysisWarning>,
	pub(crate) limits_hit: Vec<&'static str>,
}

fn note_limit(inv: &mut IopInventory, name: &'static str) {
	if !inv.limits_hit.contains(&name) {
		inv.limits_hit.push(name);
	}
}

fn find_magic(host: &[u8], from: usize, cancel: &AtomicBool) -> Result<Option<usize>, ElfError> {
	let mut pos = from;
	loop {
		if cancel.load(Ordering::Relaxed) {
			return Err(ElfError::Cancelled);
		}
		let end = pos.saturating_add(SCAN_BLOCK + 3).min(host.len());
		let Some(window) = host.get(pos..end) else {
			return Ok(None);
		};
		if let Some(i) = window.windows(4).position(|w| w == MAGIC) {
			return Ok(Some(pos + i));
		}
		if end >= host.len() {
			return Ok(None);
		}
		pos += SCAN_BLOCK;
	}
}

/// Finds IOP modules embedded in `host` and inspects the supplied files.
///
/// Malformed candidates and files become warnings; only cancellation is an
/// error.
pub(crate) fn collect_iop_modules(
	host: &[u8],
	files: &[ModuleFile<'_>],
	limits: &AnalysisLimits,
	cancel: &AtomicBool,
) -> Result<IopInventory, ElfError> {
	let mut inv = IopInventory::default();
	let mut sink = WarningSink::new(limits.max_warnings);
	let max_modules = usize::try_from(limits.max_embedded_modules).unwrap_or(usize::MAX);
	let mut pos = 52usize;
	let mut candidates = 0u32;
	while let Some(at) = find_magic(host, pos, cancel)? {
		pos = at + 4;
		let Some(slice) = host.get(at..) else { break };
		let is_iop_header = ElfHeader::parse(slice).is_ok_and(|h| h.file_type == layout::ET_IOPMOD);
		if !is_iop_header {
			continue;
		}
		if candidates >= MAX_SCAN_CANDIDATES {
			note_limit(&mut inv, "max_scan_candidates");
			break;
		}
		candidates += 1;
		match inspect_iop_module(slice, limits) {
			Ok(mut m) => {
				if inv.modules.len() >= max_modules {
					note_limit(&mut inv, "max_embedded_modules");
					break;
				}
				m.source = IopSource::Embedded { offset: at as u64 };
				pos = at
					.saturating_add(usize::try_from(m.size_bytes).unwrap_or(0))
					.max(pos);
				inv.modules.push(m);
			}
			Err(ElfError::Cancelled) => return Err(ElfError::Cancelled),
			Err(e) => {
				if let ElfError::LimitExceeded { limit } = e {
					note_limit(&mut inv, limit);
				}
				sink.push(
					W04_IOP_MODULE_MALFORMED,
					"truncated or malformed IOP module",
					format!("offset 0x{at:08x}"),
				);
			}
		}
	}
	for f in files {
		if cancel.load(Ordering::Relaxed) {
			return Err(ElfError::Cancelled);
		}
		let name = sanitise_name(f.name.as_bytes(), limits.max_name_len);
		match inspect_iop_module(f.bytes, limits) {
			Ok(mut m) => {
				m.source = IopSource::DiscFile { name };
				inv.modules.push(m);
			}
			Err(e) => {
				if let ElfError::LimitExceeded { limit } = e {
					note_limit(&mut inv, limit);
				}
				sink.push(
					W04_IOP_MODULE_MALFORMED,
					"truncated or malformed IOP module",
					name,
				);
			}
		}
	}
	if sink.dropped {
		note_limit(&mut inv, "max_warnings");
	}
	inv.warnings = sink.items;
	Ok(inv)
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
	fn unterminated_kilobyte_name_is_cut_to_the_cap_without_error() {
		let mut b = IopModuleBuilder::new(&"n".repeat(3000), 0).build();
		// The builder appends the NUL; overwrite it so that the name runs to the
		// end of the section.
		let first = b.windows(3000).position(|w| w.iter().all(|&c| c == b'n'));
		let nul = first.unwrap() + 3000;
		assert_eq!(b[nul], 0);
		b[nul] = b'n';
		let m = inspect_iop_module(&b, &limits()).unwrap();
		assert_eq!(m.name, "n".repeat(limits().max_name_len));
		let tight = AnalysisLimits {
			max_name_len: 5,
			..limits()
		};
		assert_eq!(inspect_iop_module(&b, &tight).unwrap().name, "nnnnn");
	}

	#[test]
	fn unterminated_name_of_cap_plus_one_bytes_is_cut_by_the_sanitiser_alone() {
		// The name scan sees `max_name_len + 1` bytes with no NUL and reaches the
		// end of the section, so it reports no length; only `sanitise_name`'s cap
		// keeps the name at `max_name_len`.
		let mut b = IopModuleBuilder::new("nnnnn", 0).build();
		let first = b.windows(5).position(|w| w == b"nnnnn").unwrap();
		assert_eq!(b[first + 5], 0);
		b[first + 5] = b'n';
		let tight = AnalysisLimits {
			max_name_len: 5,
			..limits()
		};
		assert_eq!(inspect_iop_module(&b, &tight).unwrap().name, "nnnnn");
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

#[cfg(test)]
mod iop_scan_tests {
	use super::*;
	use crate::test_support::{ElfBuilder, IopModuleBuilder, SHT_PROGBITS, asm, patch_u16};

	fn limits() -> AnalysisLimits {
		AnalysisLimits::default()
	}

	fn no_cancel() -> AtomicBool {
		AtomicBool::new(false)
	}

	fn m(name: &str, n_words: usize) -> Vec<u8> {
		IopModuleBuilder::new(name, 0x0203)
			.text(&vec![asm::addiu(2, 0, 1); n_words])
			.build()
	}

	fn host_with(blobs: &[&[u8]]) -> (Vec<u8>, Vec<u32>) {
		let mut b = ElfBuilder::new().exec_segment(0x0010_0000, &[asm::nop(); 4]);
		for blob in blobs {
			b = b.blob(blob);
		}
		let built = b.build_layout();
		(built.bytes, built.blob_offsets)
	}

	#[test]
	fn sha256_matches_known_vectors() {
		assert_eq!(
			sha256_hex(b"abc"),
			"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
		);
		assert_eq!(
			sha256_hex(b""),
			"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
		);
	}

	#[test]
	fn finds_embedded_modules_with_offset_size_and_fingerprint() {
		let a = m("alpha", 8);
		let b = m("beta", 32);
		let (host, offs) = host_with(&[&a, &b]);
		let inv = collect_iop_modules(&host, &[], &limits(), &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 2);
		assert_eq!(inv.modules[0].name, "alpha");
		assert_eq!(
			inv.modules[0].source,
			IopSource::Embedded {
				offset: u64::from(offs[0])
			}
		);
		assert_eq!(inv.modules[0].size_bytes, a.len() as u64);
		assert_eq!(inv.modules[0].sha256, sha256_hex(&a));
		assert_eq!(
			inv.modules[1].source,
			IopSource::Embedded {
				offset: u64::from(offs[1])
			}
		);
		let decoded: Vec<u8> = inv.modules[1]
			.sha256
			.as_bytes()
			.chunks(2)
			.map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
			.collect();
		assert_eq!(decoded.as_slice(), Sha256::digest(&b).as_slice());
		assert_eq!(inv.warnings.len(), 0);
		assert_eq!(inv.limits_hit.len(), 0);
	}

	#[test]
	fn nested_module_inside_an_accepted_module_is_not_double_counted() {
		let inner = m("inner", 4);
		let outer = IopModuleBuilder::new("outer", 0x0100)
			.text(&[asm::nop(); 4])
			.data(&inner)
			.build();
		let (host, _) = host_with(&[&outer]);
		let inv = collect_iop_modules(&host, &[], &limits(), &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 1);
		assert_eq!(inv.modules[0].name, "outer");
	}

	#[test]
	fn truncated_embedded_module_warns_w04() {
		let a = m("alpha", 16);
		let cut = a.get(..a.len() - 10).unwrap();
		let (host, _) = host_with(&[cut]);
		let inv = collect_iop_modules(&host, &[], &limits(), &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 0);
		assert_eq!(inv.warnings.len(), 1);
		assert_eq!(inv.warnings[0].code, "RF-ELF-W04");
	}

	#[test]
	fn other_elf_files_and_stray_magic_are_ignored_silently() {
		let other = ElfBuilder::new().exec_segment(0, &[0, 0]).build();
		let (host, _) = host_with(&[&other, b"\x7fELFxx"]);
		let inv = collect_iop_modules(&host, &[], &limits(), &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 0);
		assert_eq!(inv.warnings.len(), 0);
	}

	#[test]
	fn module_at_the_very_end_of_the_host_is_found() {
		let a = m("tail", 2);
		let mut host = ElfBuilder::new().exec_segment(0x1000, &[0]).build();
		while !host.len().is_multiple_of(16) {
			host.push(0);
		}
		let at = host.len();
		host.extend_from_slice(&a);
		let inv = collect_iop_modules(&host, &[], &limits(), &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 1);
		assert_eq!(
			inv.modules[0].source,
			IopSource::Embedded { offset: at as u64 }
		);
	}

	#[test]
	fn disc_files_are_inspected_and_bad_ones_warn() {
		let good = m("drv", 2);
		let files = [
			ModuleFile {
				name: "GOOD.IRX",
				bytes: &good,
			},
			ModuleFile {
				name: "B\u{1}D.IRX",
				bytes: b"not an elf",
			},
		];
		let inv = collect_iop_modules(&[], &files, &limits(), &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 1);
		assert_eq!(
			inv.modules[0].source,
			IopSource::DiscFile {
				name: "GOOD.IRX".into()
			}
		);
		assert_eq!(inv.warnings.len(), 1);
		assert_eq!(inv.warnings[0].context, "B?D.IRX");
	}

	#[test]
	fn embedded_module_cap_truncates_and_names_the_limit() {
		let a = m("a", 2);
		let b = m("b", 2);
		let (host, _) = host_with(&[&a, &b]);
		let l = AnalysisLimits {
			max_embedded_modules: 1,
			..limits()
		};
		let inv = collect_iop_modules(&host, &[], &l, &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 1);
		assert_eq!(inv.limits_hit, ["max_embedded_modules"]);
		let l = AnalysisLimits {
			max_embedded_modules: 2,
			..limits()
		};
		let inv = collect_iop_modules(&host, &[], &l, &no_cancel()).unwrap();
		assert_eq!((inv.modules.len(), inv.limits_hit.len()), (2, 0));
	}

	#[test]
	fn skipped_module_names_the_limit_that_was_exceeded() {
		let a = m("big", 64);
		let (host, _) = host_with(&[&a]);
		let l = AnalysisLimits {
			max_program_headers: 0,
			..limits()
		};
		let inv = collect_iop_modules(&host, &[], &l, &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 0);
		assert_eq!(inv.limits_hit, ["max_program_headers"]);
		let file = [ModuleFile {
			name: "A.IRX",
			bytes: &a,
		}];
		let inv = collect_iop_modules(&[0u8; 64], &file, &l, &no_cancel()).unwrap();
		assert_eq!(inv.limits_hit, ["max_program_headers"]);
		assert_eq!(inv.warnings[0].code, "RF-ELF-W04");
	}

	#[test]
	fn oversize_embedded_module_is_skipped_with_limit_named() {
		let a = m("big", 64);
		let (host, _) = host_with(&[&a]);
		let l = AnalysisLimits {
			max_module_bytes: 100,
			..limits()
		};
		let inv = collect_iop_modules(&host, &[], &l, &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 0);
		assert_eq!(inv.limits_hit, ["max_module_bytes"]);
		assert_eq!(inv.warnings[0].code, "RF-ELF-W04");
	}

	#[test]
	fn hostile_pile_of_headers_is_bounded() {
		let mut header = ElfBuilder::new().file_type(0xff80).build();
		header.truncate(52);
		let mut host = vec![0u8; 64];
		for _ in 0..5000 {
			host.extend_from_slice(&header);
		}
		let inv = collect_iop_modules(&host, &[], &limits(), &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 0);
		assert_eq!(inv.warnings.len(), 256);
		assert!(inv.limits_hit.contains(&"max_scan_candidates"));
		assert!(inv.limits_hit.contains(&"max_warnings"));
	}

	#[test]
	fn cancel_stops_the_scan() {
		let (host, _) = host_with(&[&m("a", 2)]);
		assert_eq!(
			collect_iop_modules(&host, &[], &limits(), &AtomicBool::new(true)),
			Err(ElfError::Cancelled)
		);
	}

	#[test]
	fn scan_works_across_block_boundaries() {
		let a = m("far", 2);
		let mut host = vec![0u8; SCAN_BLOCK - 2];
		host.extend_from_slice(&a);
		let inv = collect_iop_modules(&host, &[], &limits(), &no_cancel()).unwrap();
		assert_eq!(inv.modules.len(), 1);
		assert_eq!(
			inv.modules[0].source,
			IopSource::Embedded {
				offset: (SCAN_BLOCK - 2) as u64
			}
		);
	}

	#[test]
	fn version_field_edge_values() {
		let b = IopModuleBuilder::new("v", 0xffff).build();
		assert_eq!(
			inspect_iop_module(&b, &limits()).unwrap().version,
			"255.255"
		);
		let mut bad = ElfBuilder::new()
			.section(".x", SHT_PROGBITS, 0, 0, &[0])
			.build();
		patch_u16(&mut bad, 16, 0xff80);
		assert!(inspect_iop_module(&bad, &limits()).is_err());
	}
}
