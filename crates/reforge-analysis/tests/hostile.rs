//! Hostile-input matrix and limit boundaries, through the public API.

use std::sync::atomic::AtomicBool;

use reforge_analysis::test_support::{
	ElfBuilder, HostileElf, IopModuleBuilder, PF_R, SHT_PROGBITS, asm, offsets, patch_u16,
	rich_fixture,
};
use reforge_analysis::{
	Analysis, AnalysisInput, AnalysisLimits, ElfError, ModuleFile, analyze_boot_executable,
	parse_elf,
};

fn run_with(
	exe: &[u8],
	modules: &[ModuleFile<'_>],
	limits: &AnalysisLimits,
) -> Result<Analysis, ElfError> {
	analyze_boot_executable(
		&AnalysisInput {
			boot_name: "BOOT.ELF",
			executable: exe,
			modules,
		},
		limits,
		&AtomicBool::new(false),
	)
}

fn run(exe: &[u8]) -> Result<Analysis, ElfError> {
	run_with(exe, &[], &AnalysisLimits::default())
}

#[test]
fn every_hostile_case_gets_its_registered_code() {
	for case in HostileElf::ALL {
		let bytes = case.build();
		match (run(&bytes), case.expected_code()) {
			(Err(e), Some(code)) => assert_eq!(e.code(), Some(code), "{case:?}: {e}"),
			(Ok(a), None) => {
				assert!(!a.evidence.satisfied, "{case:?}");
				assert_eq!(a.warnings[0].code, "RF-ELF-W01", "{case:?}");
			}
			(other, expected) => panic!("{case:?}: got {other:?}, expected {expected:?}"),
		}
	}
}

#[test]
fn no_prefix_of_any_hostile_case_panics() {
	for case in HostileElf::ALL {
		let bytes = case.build();
		for len in 0..=bytes.len() {
			let _ = run(bytes.get(..len).unwrap_or_default());
		}
	}
}

#[test]
fn zero_length_and_one_byte_inputs() {
	assert_eq!(run(&[]).unwrap_err().code(), Some("RF-ELF-003"));
	assert_eq!(run(&[0x7f]).unwrap_err().code(), Some("RF-ELF-003"));
	assert_eq!(run(&[0x00]).unwrap_err().code(), Some("RF-ELF-001"));
	assert_eq!(run(&[0xff]).unwrap_err().code(), Some("RF-ELF-001"));
	let valid = ElfBuilder::new().build();
	for len in 0..52 {
		let e = run(valid.get(..len).unwrap_or_default()).unwrap_err();
		assert_eq!(e.code(), Some("RF-ELF-003"), "len {len}");
	}
}

#[test]
fn max_elf_bytes_boundary_with_a_sparse_64_mib_file() {
	const CAP: usize = 64 * 1024 * 1024;
	let header = ElfBuilder::new()
		.exec_segment(0x0010_0000, &[asm::nop(); 4])
		.build();
	// calloc-backed: only pages that are written or scanned are touched, and
	// only one of the two vectors exists at a time (peak under 66 MiB).
	let mut big = vec![0u8; CAP];
	big[..header.len()].copy_from_slice(&header);
	let a = run(&big).unwrap();
	assert_eq!(a.input.size_bytes, CAP as u64);
	drop(big);
	let mut over = vec![0u8; CAP + 1];
	over[..header.len()].copy_from_slice(&header);
	let e = run(&over).unwrap_err();
	assert_eq!(
		e,
		ElfError::LimitExceeded {
			limit: "max_elf_bytes"
		}
	);
	assert_eq!(e.code(), Some("RF-ELF-004"));
}

#[test]
fn max_program_headers_boundary() {
	let mut b = ElfBuilder::new();
	for i in 0..4u32 {
		b = b.segment(0x0010_0000 + i * 16, vec![0; 4], 0, PF_R);
	}
	let exe = b.build();
	let at = AnalysisLimits {
		max_program_headers: 4,
		..AnalysisLimits::default()
	};
	assert!(run_with(&exe, &[], &at).is_ok());
	let below = AnalysisLimits {
		max_program_headers: 3,
		..AnalysisLimits::default()
	};
	let e = run_with(&exe, &[], &below).unwrap_err();
	assert_eq!(e.code(), Some("RF-ELF-004"));
	assert_eq!(
		e,
		ElfError::LimitExceeded {
			limit: "max_program_headers"
		}
	);
}

#[test]
fn max_section_headers_boundary() {
	// Two named sections plus the null entry and the string table: 4 headers.
	let exe = ElfBuilder::new()
		.section(".a", SHT_PROGBITS, 0, 0, &[0; 4])
		.section(".b", SHT_PROGBITS, 0, 0, &[0; 4])
		.build();
	let at = AnalysisLimits {
		max_section_headers: 4,
		..AnalysisLimits::default()
	};
	assert!(run_with(&exe, &[], &at).is_ok());
	let below = AnalysisLimits {
		max_section_headers: 3,
		..AnalysisLimits::default()
	};
	assert_eq!(
		run_with(&exe, &[], &below).unwrap_err(),
		ElfError::LimitExceeded {
			limit: "max_section_headers"
		}
	);
}

#[test]
fn max_name_len_boundary_truncates_without_failing() {
	let exe = ElfBuilder::new()
		.section("abcdef", SHT_PROGBITS, 0, 0, &[0; 4])
		.build();
	let names_with = |max_name_len| -> Vec<String> {
		let l = AnalysisLimits {
			max_name_len,
			..AnalysisLimits::default()
		};
		run_with(&exe, &[], &l)
			.unwrap()
			.sections
			.into_iter()
			.map(|s| s.name)
			.collect()
	};
	assert!(names_with(6).contains(&"abcdef".to_owned()));
	assert!(names_with(5).contains(&"abcde".to_owned()));
}

#[test]
fn max_embedded_modules_boundary_names_the_limit() {
	let m = IopModuleBuilder::new("m", 0).text(&[0; 2]).build();
	let exe = ElfBuilder::new()
		.exec_segment(0x0010_0000, &[0; 2])
		.blob(&m)
		.blob(&m)
		.build();
	let at = AnalysisLimits {
		max_embedded_modules: 2,
		..AnalysisLimits::default()
	};
	let a = run_with(&exe, &[], &at).unwrap();
	assert_eq!((a.iop_modules.len(), a.limits_hit.len()), (2, 0));
	let below = AnalysisLimits {
		max_embedded_modules: 1,
		..AnalysisLimits::default()
	};
	let a = run_with(&exe, &[], &below).unwrap();
	assert_eq!(a.iop_modules.len(), 1);
	assert_eq!(a.limits_hit, ["max_embedded_modules"]);
}

#[test]
fn max_module_bytes_boundary_names_the_limit() {
	let m = IopModuleBuilder::new("m", 0).text(&[0; 4]).build();
	let exe = ElfBuilder::new()
		.exec_segment(0x0010_0000, &[0; 2])
		.blob(&m)
		.build();
	let size = m.len() as u64;
	let at = AnalysisLimits {
		max_module_bytes: size,
		..AnalysisLimits::default()
	};
	let a = run_with(&exe, &[], &at).unwrap();
	assert_eq!((a.iop_modules.len(), a.limits_hit.len()), (1, 0));
	let below = AnalysisLimits {
		max_module_bytes: size - 1,
		..AnalysisLimits::default()
	};
	let a = run_with(&exe, &[], &below).unwrap();
	assert_eq!(a.iop_modules.len(), 0);
	assert_eq!(a.limits_hit, ["max_module_bytes"]);
	// The same cap applies to a supplied file.
	let files = [ModuleFile {
		name: "M.IRX",
		bytes: &m,
	}];
	let a = run_with(&exe, &files, &below).unwrap();
	assert_eq!(a.iop_modules.len(), 0);
	let a = run_with(&exe, &files, &at).unwrap();
	assert_eq!(a.iop_modules.len(), 2);
}

#[test]
fn max_syscall_stubs_and_max_vu_candidates_boundaries() {
	let f = rich_fixture();
	let full = run_with(&f.executable, &[], &AnalysisLimits::default()).unwrap();
	let stubs = u32::try_from(full.syscall_stubs.items.len()).unwrap();
	let vus = u32::try_from(full.vu_candidates.len()).unwrap();
	assert!(stubs >= 2 && vus >= 2);
	let at = AnalysisLimits {
		max_syscall_stubs: stubs,
		max_vu_candidates: vus,
		..AnalysisLimits::default()
	};
	assert_eq!(
		run_with(&f.executable, &[], &at).unwrap().limits_hit.len(),
		0
	);
	let below = AnalysisLimits {
		max_syscall_stubs: stubs - 1,
		max_vu_candidates: vus - 1,
		..AnalysisLimits::default()
	};
	let a = run_with(&f.executable, &[], &below).unwrap();
	assert_eq!(a.limits_hit, ["max_syscall_stubs", "max_vu_candidates"]);
	assert_eq!(a.syscall_stubs.count, u64::from(stubs));
}

#[test]
fn max_warnings_boundary_names_the_limit() {
	let mut b = ElfBuilder::new().exec_segment(0x0010_0000, &[0; 2]);
	for i in 0..3u32 {
		b = b.segment(0x0300_0000 + i * 16, vec![0; 4], 0, PF_R);
	}
	let exe = b.build();
	let at = AnalysisLimits {
		max_warnings: 3,
		..AnalysisLimits::default()
	};
	let a = run_with(&exe, &[], &at).unwrap();
	assert_eq!((a.warnings.len(), a.limits_hit.len()), (3, 0));
	let below = AnalysisLimits {
		max_warnings: 2,
		..AnalysisLimits::default()
	};
	let a = run_with(&exe, &[], &below).unwrap();
	assert_eq!(a.warnings.len(), 2);
	assert_eq!(a.limits_hit, ["max_warnings"]);
	let none = AnalysisLimits {
		max_warnings: 0,
		..AnalysisLimits::default()
	};
	assert_eq!(run_with(&exe, &[], &none).unwrap().warnings.len(), 0);
}

#[test]
fn parse_elf_is_total_on_patched_headers() {
	let base = HostileElf::EntryOutsideSegments.build();
	let limits = AnalysisLimits::default();
	for at in [
		offsets::PHOFF,
		offsets::SHOFF,
		offsets::PHNUM,
		offsets::SHNUM,
		offsets::SHSTRNDX,
	] {
		for v in [0u16, 1, 2, 255, 256, 4097, u16::MAX] {
			let mut b = base.clone();
			patch_u16(&mut b, at, v);
			let _ = parse_elf(&b, &limits);
		}
	}
}

fn two_segments(a: (u32, usize, u32), b: (u32, usize, u32)) -> Vec<u8> {
	ElfBuilder::new()
		.segment(a.0, vec![0; a.1], a.2, PF_R)
		.segment(b.0, vec![0; b.1], b.2, PF_R)
		.build()
}

#[test]
fn overlapping_loadable_segments_are_rejected_naming_both() {
	let e = run(&two_segments((0x0010_0000, 16, 0), (0x0010_0008, 16, 0))).unwrap_err();
	assert_eq!(
		e,
		ElfError::OverlappingSegments {
			first: 0,
			second: 1
		}
	);
	assert_eq!(e.code(), Some("RF-ELF-004"));
	assert!(e.to_string().contains('0') && e.to_string().contains('1'));
	// Overlap created by memory-only (bss) size, and by full containment.
	assert!(run(&two_segments((0x0010_0000, 4, 28), (0x0010_0010, 4, 0))).is_err());
	assert!(run(&two_segments((0x0010_0000, 64, 0), (0x0010_0010, 4, 0))).is_err());
	// Same start address.
	assert!(run(&two_segments((0x0010_0000, 4, 0), (0x0010_0000, 4, 0))).is_err());
}

#[test]
fn adjacent_and_empty_segments_do_not_overlap() {
	assert!(run(&two_segments((0x0010_0000, 16, 0), (0x0010_0010, 16, 0))).is_ok());
	assert!(run(&two_segments((0x0010_0010, 16, 0), (0x0010_0000, 16, 0))).is_ok());
	// A zero-size segment inside another one occupies nothing.
	assert!(run(&two_segments((0x0010_0000, 16, 0), (0x0010_0008, 0, 0))).is_ok());
	assert!(run(&two_segments((0x0010_0008, 0, 0), (0x0010_0000, 16, 0))).is_ok());
}
