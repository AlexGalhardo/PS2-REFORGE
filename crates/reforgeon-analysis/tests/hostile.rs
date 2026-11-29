//! Hostile-input matrix and limit boundaries, through the public API.

use std::sync::atomic::AtomicBool;

use reforgeon_analysis::test_support::{
	ElfBuilder, HostileElf, IopModuleBuilder, PF_R, SHT_PROGBITS, asm, offsets, patch_u16,
	patch_u32, rich_fixture,
};
use reforgeon_analysis::{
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

// Denial-of-service shapes from the security review of 8ce53bd.

const SHDR: usize = 40;

fn put32(bytes: &mut [u8], at: usize, value: u32) {
	bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Writes a section header (name 0, the given type, offset and size).
fn put_shdr(bytes: &mut [u8], at: usize, section_type: u32, offset: u32, size: u32) {
	put32(bytes, at + 4, section_type);
	put32(bytes, at + 16, offset);
	put32(bytes, at + 20, size);
}

/// `count` sections all naming offset 0 of a `table_len`-byte string table
/// whose only NUL is its last byte.
fn many_sections_one_long_name(count: usize, table_len: usize) -> Vec<u8> {
	let mut file = ElfBuilder::new().build();
	file.truncate(52);
	let shoff = 52;
	let table_at = shoff + count * SHDR;
	file.resize(table_at, 0);
	file.resize(table_at + table_len, b'A');
	patch_u16(&mut file, offsets::PHNUM, 0);
	file[table_at + table_len - 1] = 0;
	patch_u32(
		&mut file,
		offsets::SHOFF,
		u32::try_from(shoff).unwrap_or(u32::MAX),
	);
	patch_u16(&mut file, offsets::SHENTSIZE, 40);
	patch_u16(
		&mut file,
		offsets::SHNUM,
		u16::try_from(count).unwrap_or(u16::MAX),
	);
	patch_u16(&mut file, offsets::SHSTRNDX, 1);
	put_shdr(
		&mut file,
		shoff + SHDR,
		3,
		u32::try_from(table_at).unwrap_or(u32::MAX),
		u32::try_from(table_len).unwrap_or(u32::MAX),
	);
	for i in 2..count {
		put_shdr(&mut file, shoff + i * SHDR, SHT_PROGBITS, 0, 0);
	}
	file
}

/// Wall clock of `f`, the fastest of three runs so that a scheduling hiccup
/// does not inflate it.
fn best_of_three<T>(mut f: impl FnMut() -> T) -> (T, std::time::Duration) {
	let mut best = std::time::Duration::MAX;
	let mut last = None;
	for _ in 0..3 {
		let started = std::time::Instant::now();
		let out = f();
		best = best.min(started.elapsed());
		last = Some(out);
	}
	match last {
		Some(out) => (out, best),
		None => unreachable!("three runs were made"),
	}
}

/// The hostile input must cost about what the same shape with a tiny payload
/// costs: work that grew with the payload (the defect these tests guard
/// against) would be orders of magnitude slower. Both sides are measured on
/// the same machine in the same run, which cancels a uniform machine speed,
/// but not a load spike that hits only one side, so the bound keeps a 5x
/// multiplier and a 1 s slack instead of a tight ratio. The slack also absorbs
/// timer noise on a baseline of a few milliseconds.
fn assert_bounded(what: &str, hostile: std::time::Duration, baseline: std::time::Duration) {
	let allowed = baseline * 5 + std::time::Duration::from_secs(1);
	eprintln!("{what}: hostile {hostile:?}, baseline {baseline:?}, allowed {allowed:?}");
	assert!(
		hostile <= allowed,
		"{what} took {hostile:?} against a baseline of {baseline:?}"
	);
}

#[test]
fn section_name_scans_are_bounded_by_the_name_cap() {
	let file = many_sections_one_long_name(4096, 32 * 1024 * 1024);
	let small = many_sections_one_long_name(4096, 1024);
	let (_, baseline) = best_of_three(|| parse_elf(&small, &AnalysisLimits::default()).unwrap());
	let (info, took) = best_of_three(|| parse_elf(&file, &AnalysisLimits::default()).unwrap());
	assert_bounded("parse_elf", took, baseline);
	assert_eq!(info.sections.len(), 4095);
	assert_eq!(info.sections[1].name.len(), 64);
}

/// Guards two things, not a name-scan bound. On the hostile side all
/// `IOP_CANDIDATES` candidates declare a module far larger than
/// `max_module_bytes`, so each is refused by the size limit before its name
/// is read: rejected candidates cost no payload work. On the baseline side
/// the first candidate is accepted and the others are skipped because an
/// accepted module consumes its extent. The two sides therefore do different
/// amounts of per-candidate work; the comparison only shows that the
/// hostile side stays within the bound of one linear magic scan.
#[test]
fn rejected_iop_candidates_cost_no_payload_work() {
	const HOST_TAIL: usize = 32 * 1024 * 1024;
	let host = host_with_candidates(IOP_CANDIDATES, HOST_TAIL, HOST_TAIL);
	// Same host length, so that the one linear magic scan costs the same on
	// both sides; only the section each candidate declares differs.
	let small = host_with_candidates(IOP_CANDIDATES, HOST_TAIL, 1024);
	let (base, baseline) = best_of_three(|| run(&small).unwrap());
	assert_eq!(
		base.iop_modules.len(),
		1,
		"baseline: first accepted, rest consumed"
	);
	let (a, took) = best_of_three(|| run(&host).unwrap());
	assert_bounded("analyze_boot_executable", took, baseline);
	assert_eq!(a.iop_modules.len(), 0);
}

/// Candidates in the IOP test: few enough that the per-candidate cost both
/// sides share stays small next to the 1 s slack.
const IOP_CANDIDATES: usize = 256;

/// A host with `candidates` planted IOP candidates followed by `tail` bytes
/// whose only NUL is the last one; every candidate declares one module
/// information section of `section_len` bytes at the start of the tail. With
/// a large `section_len` every candidate exceeds `max_module_bytes` and is
/// refused; with a small one the first candidate is accepted and its extent
/// covers the others, which are skipped.
fn host_with_candidates(candidates: usize, tail: usize, section_len: usize) -> Vec<u8> {
	const STRIDE: usize = 52 + 2 * SHDR;
	let mut host = ElfBuilder::new()
		.exec_segment(0x0010_0000, &[asm::nop(); 4])
		.build();
	let first = host.len().next_multiple_of(16);
	let data_start = first + candidates * STRIDE;
	let total = data_start + tail;
	host.resize(data_start, 0);
	host.resize(total, b'A');
	host[total - 1] = 0;
	let header = ElfBuilder::new().file_type(0xff80).build();
	for k in 0..candidates {
		let at = first + k * STRIDE;
		host[at..at + 52].copy_from_slice(&header[..52]);
		let rel = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
		patch_u32(&mut host[at..], offsets::SHOFF, 52);
		patch_u16(&mut host[at..], offsets::SHENTSIZE, 40);
		patch_u16(&mut host[at..], offsets::SHNUM, 2);
		patch_u16(&mut host[at..], offsets::PHNUM, 0);
		patch_u16(&mut host[at..], offsets::SHSTRNDX, 0);
		put_shdr(
			&mut host[at..],
			52 + SHDR,
			0x7000_0080,
			rel(data_start - at),
			rel(section_len),
		);
	}
	host
}

/// `count` executable segments of `size` bytes at disjoint addresses, then
/// every program header after the first pointed at the first one's bytes.
fn executable_segments_sharing_bytes(count: u32, size: usize) -> Vec<u8> {
	let mut b = ElfBuilder::new();
	for i in 0..count {
		b = b.segment(0x0010_0000 + i * 0x0100_0000, vec![0; size], 0, PF_R | 1);
	}
	let mut file = b.build();
	let phoff = usize::try_from(u32::from_le_bytes(
		file[offsets::PHOFF..offsets::PHOFF + 4]
			.try_into()
			.unwrap_or_default(),
	))
	.unwrap_or(0);
	let first = u32::from_le_bytes(file[phoff + 4..phoff + 8].try_into().unwrap_or_default());
	for i in 1..count as usize {
		patch_u32(&mut file, phoff + i * 32 + 4, first);
	}
	file
}

#[test]
fn executable_segments_sharing_file_bytes_are_rejected_fast() {
	let file = executable_segments_sharing_bytes(16, 2 * 1024 * 1024);
	let small = executable_segments_sharing_bytes(16, 64);
	let (_, baseline) = best_of_three(|| run(&small).unwrap_err());
	let (e, took) = best_of_three(|| run(&file).unwrap_err());
	assert_bounded("analysis", took, baseline);
	assert_eq!(e.code(), Some("RF-ELF-004"));
	assert!(
		matches!(e, ElfError::InvalidSegment { index: 1, .. }),
		"{e:?}"
	);
	assert!(e.to_string().contains("share file bytes"), "{e}");
}

#[test]
fn partial_file_overlap_of_executable_segments_is_rejected() {
	let mut file = executable_segments_sharing_bytes(2, 64);
	let phoff = usize::try_from(u32::from_le_bytes(
		file[offsets::PHOFF..offsets::PHOFF + 4]
			.try_into()
			.unwrap_or_default(),
	))
	.unwrap_or(0);
	let first = u32::from_le_bytes(file[phoff + 4..phoff + 8].try_into().unwrap_or_default());
	patch_u32(&mut file, phoff + 32 + 4, first + 60);
	assert_eq!(run(&file).unwrap_err().code(), Some("RF-ELF-004"));
	// Exactly adjacent file ranges are fine.
	patch_u32(&mut file, phoff + 32 + 4, first + 64);
	assert!(run(&file).is_ok());
}

#[test]
fn a_data_segment_may_share_file_bytes_with_an_executable_one() {
	let mut file = ElfBuilder::new()
		.exec_segment(0x0010_0000, &[asm::nop(); 4])
		.segment(0x0020_0000, vec![0; 16], 0, PF_R)
		.build();
	let phoff = usize::try_from(u32::from_le_bytes(
		file[offsets::PHOFF..offsets::PHOFF + 4]
			.try_into()
			.unwrap_or_default(),
	))
	.unwrap_or(0);
	let first = u32::from_le_bytes(file[phoff + 4..phoff + 8].try_into().unwrap_or_default());
	patch_u32(&mut file, phoff + 32 + 4, first);
	assert!(run(&file).is_ok());
}
