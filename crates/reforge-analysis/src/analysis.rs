//! Assembly of the full analysis.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::elf::{ElfInfo, SectionInfo, SegmentInfo, parse_elf, sanitise_name};
use crate::error::ElfError;
use crate::iop::{IopModuleInfo, IopSource, ModuleFile, collect_iop_modules};
use crate::limits::AnalysisLimits;
use crate::sweep::{InstructionStats, sweep_executable_ranges};
use crate::syscall::SyscallStubs;
use crate::vu::{VuCandidate, find_vu_candidates};
use crate::warning::{
	AnalysisWarning, W01_ENTRY_OUTSIDE_EXECUTABLE, W05_DATA_IN_CODE, W06_NOT_EXECUTABLE_TYPE,
	WarningSink,
};

/// Unknown-word share above which data is assumed to be mixed into code.
const DATA_IN_CODE_SHARE: f64 = 0.5;

/// Bytes handed to [`analyze_boot_executable`].
#[derive(Debug, Clone, Copy)]
pub struct AnalysisInput<'a> {
	/// File name of the boot executable on the disc.
	pub boot_name: &'a str,
	/// The executable bytes.
	pub executable: &'a [u8],
	/// Optional module files supplied by the caller.
	pub modules: &'a [ModuleFile<'a>],
}

/// What was analysed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputInfo {
	/// Sanitised, capped file name.
	pub boot_name: String,
	/// Size of the executable in bytes.
	pub size_bytes: u64,
}

/// Header facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfSummary {
	/// ELF class in bits (always 32 here).
	pub class: u8,
	/// Byte order name (always `little` here).
	pub endian: &'static str,
	/// File type name: `exec`, `rel`, `dyn`, `iop-module` or `other`.
	pub file_type: &'static str,
	/// Machine name (always `mips` here).
	pub machine: &'static str,
	/// Processor flags.
	pub flags: u32,
	/// Entry point address.
	pub entry: u32,
}

/// The C2 criteria.
#[expect(
	clippy::struct_excessive_bools,
	reason = "independent criteria named by SDD-020 section 5.6"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvidenceCriteria {
	/// The ELF headers parsed.
	pub elf_parsed: bool,
	/// At least one executable word range exists.
	pub has_executable_segment: bool,
	/// The entry point lies inside an executable segment.
	pub entry_in_executable_segment: bool,
	/// The ELF type is Executable (2), the boot program type of SDD-020 5.1.
	pub executable_type: bool,
	/// The sweep classified at least one word.
	pub statistics_computed: bool,
}

/// C2 evidence record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Evidence {
	/// Compatibility level this evidence supports.
	pub level: &'static str,
	/// The criteria.
	pub criteria: EvidenceCriteria,
	/// True only when every criterion is true.
	pub satisfied: bool,
}

/// The analysis of one boot executable. Contains counts, addresses and short
/// names only; it has no field that can hold code bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
	/// What was analysed.
	pub input: InputInfo,
	/// Header facts.
	pub elf: ElfSummary,
	/// Loadable segments sorted by address.
	pub segments: Vec<SegmentInfo>,
	/// Sections sorted by address, then offset.
	pub sections: Vec<SectionInfo>,
	/// Class counts and call/return evidence.
	pub instruction_stats: InstructionStats,
	/// Kernel-call stubs.
	pub syscall_stubs: SyscallStubs,
	/// Embedded modules by offset, then supplied files by name.
	pub iop_modules: Vec<IopModuleInfo>,
	/// Candidate vector-unit regions by offset.
	pub vu_candidates: Vec<VuCandidate>,
	/// Non-fatal findings.
	pub warnings: Vec<AnalysisWarning>,
	/// Limits that truncated a listing, sorted.
	pub limits_hit: Vec<String>,
	/// C2 evidence.
	pub evidence: Evidence,
}

/// `e_type` of an executable file.
const ET_EXEC: u16 = 2;

fn file_type_name(t: u16) -> &'static str {
	match t {
		1 => "rel",
		2 => "exec",
		3 => "dyn",
		0xff80 => "iop-module",
		_ => "other",
	}
}

fn entry_in_executable(elf: &ElfInfo) -> bool {
	let entry = u64::from(elf.header.entry);
	if entry % 4 != 0 {
		return false;
	}
	elf.segments.iter().filter(|s| s.is_executable()).any(|s| {
		let start = u64::from(s.vaddr);
		entry >= start && entry < start + u64::from(s.file_size)
	})
}

fn order_modules(modules: Vec<IopModuleInfo>) -> Vec<IopModuleInfo> {
	let (mut embedded, mut files): (Vec<_>, Vec<_>) = modules
		.into_iter()
		.partition(|m| matches!(m.source, IopSource::Embedded { .. }));
	embedded.sort_by_key(|m| match m.source {
		IopSource::Embedded { offset } => offset,
		_ => 0,
	});
	files.sort_by(|a, b| {
		let key = |m: &IopModuleInfo| match &m.source {
			IopSource::DiscFile { name } => name.clone(),
			_ => String::new(),
		};
		(key(a), &a.sha256).cmp(&(key(b), &b.sha256))
	});
	embedded.extend(files);
	embedded
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), ElfError> {
	if cancel.load(Ordering::Relaxed) {
		Err(ElfError::Cancelled)
	} else {
		Ok(())
	}
}

/// Analyses a boot executable and the optional module files.
///
/// Pure over its inputs: the same bytes and limits give an equal result.
/// Nothing is executed. `cancel` is polled between stages and inside them.
///
/// # Errors
///
/// [`ElfError`] when the executable is not a well-formed ELF32 little-endian
/// MIPS file within `limits`, or [`ElfError::Cancelled`]. A missing executable
/// segment or entry point outside executable segments is not an error; it
/// leaves `evidence.satisfied` false. Malformed module files and embedded
/// modules become warnings.
pub fn analyze_boot_executable(
	input: &AnalysisInput<'_>,
	limits: &AnalysisLimits,
	cancel: &AtomicBool,
) -> Result<Analysis, ElfError> {
	check_cancel(cancel)?;
	let bytes = input.executable;
	let elf = parse_elf(bytes, limits)?;
	let sweep = sweep_executable_ranges(bytes, &elf, limits, cancel)?;
	let inventory = collect_iop_modules(bytes, input.modules, limits, cancel)?;
	let vu = find_vu_candidates(bytes, &elf, limits, cancel)?;
	check_cancel(cancel)?;

	let has_exec_segment = elf.segments.iter().any(SegmentInfo::is_executable);
	let entry_ok = entry_in_executable(&elf);
	let mut sink = WarningSink::new(limits.max_warnings);
	for w in &elf.warnings {
		sink.push(w.code, w.message, w.context.clone());
	}
	if has_exec_segment && !entry_ok {
		sink.push(
			W01_ENTRY_OUTSIDE_EXECUTABLE,
			"entry point outside executable segments",
			String::from("entry"),
		);
	}
	if elf.header.file_type != ET_EXEC {
		sink.push(
			W06_NOT_EXECUTABLE_TYPE,
			"ELF type is not Executable",
			String::from("e_type"),
		);
	}
	if sweep.stats.unknown_share() > DATA_IN_CODE_SHARE {
		sink.push(
			W05_DATA_IN_CODE,
			"data appears mixed into executable segments",
			String::from("executable segments"),
		);
	}
	for w in &inventory.warnings {
		sink.push(w.code, w.message, w.context.clone());
	}

	let mut limits_hit: Vec<&'static str> = Vec::new();
	let sources = [
		&elf.limits_hit,
		&sweep.limits_hit,
		&inventory.limits_hit,
		&vu.limits_hit,
	];
	for name in sources.into_iter().flatten().copied() {
		limits_hit.push(name);
	}
	if sink.dropped {
		limits_hit.push("max_warnings");
	}
	limits_hit.sort_unstable();
	limits_hit.dedup();

	let mut segments = elf.segments.clone();
	segments.sort_by_key(|s| (s.vaddr, s.index));
	let mut sections = elf.sections.clone();
	sections.sort_by(|a, b| (a.addr, a.offset, &a.name).cmp(&(b.addr, b.offset, &b.name)));
	let iop_modules = order_modules(inventory.modules);

	let criteria = EvidenceCriteria {
		elf_parsed: true,
		has_executable_segment: has_exec_segment && sweep.stats.words_swept > 0,
		entry_in_executable_segment: entry_ok,
		executable_type: elf.header.file_type == ET_EXEC,
		statistics_computed: sweep.stats.words_swept > 0,
	};
	let satisfied = criteria.elf_parsed
		&& criteria.has_executable_segment
		&& criteria.entry_in_executable_segment
		&& criteria.executable_type
		&& criteria.statistics_computed;

	Ok(Analysis {
		input: InputInfo {
			boot_name: sanitise_name(input.boot_name.as_bytes(), limits.max_name_len),
			size_bytes: bytes.len() as u64,
		},
		elf: ElfSummary {
			class: 32,
			endian: "little",
			file_type: file_type_name(elf.header.file_type),
			machine: "mips",
			flags: elf.header.flags,
			entry: elf.header.entry,
		},
		segments,
		sections,
		instruction_stats: sweep.stats,
		syscall_stubs: sweep.stubs,
		iop_modules,
		vu_candidates: vu.candidates,
		warnings: sink.items,
		limits_hit: limits_hit.into_iter().map(String::from).collect(),
		evidence: Evidence {
			level: "C2",
			criteria,
			satisfied,
		},
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::InstructionClass;
	use crate::test_support::{ElfBuilder, PF_R, PF_X, asm, rich_fixture};

	fn run(bytes: &[u8], modules: &[ModuleFile<'_>]) -> Result<Analysis, ElfError> {
		analyze_boot_executable(
			&AnalysisInput {
				boot_name: "BOOT.ELF",
				executable: bytes,
				modules,
			},
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
	}

	#[test]
	fn rich_executable_is_satisfied_with_expected_facts() {
		let f = rich_fixture();
		let module = [ModuleFile {
			name: f.module_name,
			bytes: &f.module,
		}];
		let a = run(&f.executable, &module).unwrap();
		assert!(a.evidence.satisfied);
		assert_eq!(a.evidence.level, "C2");
		assert_eq!(a.input.boot_name, "BOOT.ELF");
		assert_eq!(a.input.size_bytes, f.executable.len() as u64);
		assert_eq!(a.elf.file_type, "exec");
		assert_eq!(a.elf.entry, 0x0010_0000);
		assert_eq!(a.segments.len(), 2);
		assert_eq!(a.syscall_stubs.count, 3);
		assert_eq!(a.syscall_stubs.histogram, [(-60, 1), (7, 1), (60, 1)]);
		assert_eq!(a.syscall_stubs.unmatched_syscall_words, 1);
		assert_eq!(a.iop_modules.len(), 2);
		assert!(matches!(
			a.iop_modules[0].source,
			IopSource::Embedded { .. }
		));
		assert_eq!(a.iop_modules[0].name, "example_mod");
		assert_eq!(a.iop_modules[1].name, "example_drv");
		assert!(
			a.vu_candidates
				.iter()
				.any(|c| c.confidence == crate::VuConfidence::Heuristic)
		);
		assert!(
			a.vu_candidates
				.iter()
				.any(|c| c.confidence == crate::VuConfidence::Name)
		);
		assert!(a.instruction_stats.count(InstructionClass::Mmi) >= 2);
		assert_eq!(a.warnings.len(), 0);
		assert_eq!(a.limits_hit.len(), 0);
		assert!(a.instruction_stats.unknown_share() < 0.5);
	}

	#[test]
	fn two_runs_are_equal_and_module_order_does_not_matter() {
		let f = rich_fixture();
		let m2 = crate::test_support::IopModuleBuilder::new("aaa", 1).build();
		let one = [
			ModuleFile {
				name: "Z.IRX",
				bytes: &f.module,
			},
			ModuleFile {
				name: "A.IRX",
				bytes: &m2,
			},
		];
		let two = [one[1], one[0]];
		assert_eq!(
			run(&f.executable, &one).unwrap(),
			run(&f.executable, &one).unwrap()
		);
		assert_eq!(
			run(&f.executable, &one).unwrap(),
			run(&f.executable, &two).unwrap()
		);
	}

	#[test]
	fn no_executable_segment_is_not_an_error_but_not_satisfied() {
		let b = ElfBuilder::new()
			.data_segment(0x0020_0000, &[1, 2, 3, 4], 0)
			.build();
		let a = run(&b, &[]).unwrap();
		assert!(!a.evidence.satisfied);
		assert!(!a.evidence.criteria.has_executable_segment);
		assert!(a.evidence.criteria.elf_parsed);
		assert_eq!(a.warnings.len(), 0);
	}

	#[test]
	fn entry_outside_executable_segments_warns_w01() {
		let b = ElfBuilder::new()
			.exec_segment(0x0010_0000, &[asm::nop(); 4])
			.entry(0x0010_0010)
			.build();
		let a = run(&b, &[]).unwrap();
		assert!(!a.evidence.satisfied);
		assert!(!a.evidence.criteria.entry_in_executable_segment);
		assert_eq!(a.warnings[0].code, "RF-ELF-W01");
		let last_word = ElfBuilder::new()
			.exec_segment(0x0010_0000, &[asm::nop(); 4])
			.entry(0x0010_000c)
			.build();
		assert!(run(&last_word, &[]).unwrap().evidence.satisfied);
	}

	#[test]
	fn non_executable_file_type_is_not_boot_evidence() {
		for file_type in [1u16, 3, 0xff80] {
			let b = ElfBuilder::new()
				.file_type(file_type)
				.exec_segment(0x0010_0000, &[asm::nop(); 4])
				.build();
			let a = run(&b, &[]).unwrap();
			assert!(!a.evidence.criteria.executable_type, "type {file_type:#x}");
			assert!(a.evidence.criteria.has_executable_segment);
			assert!(a.evidence.criteria.entry_in_executable_segment);
			assert!(!a.evidence.satisfied, "type {file_type:#x}");
			assert!(
				a.warnings.iter().any(|w| w.code == "RF-ELF-W06"),
				"type {file_type:#x}"
			);
		}
		let b = ElfBuilder::new()
			.exec_segment(0x0010_0000, &[asm::nop(); 4])
			.build();
		let a = run(&b, &[]).unwrap();
		assert!(a.evidence.criteria.executable_type && a.evidence.satisfied);
		assert!(a.warnings.iter().all(|w| w.code != "RF-ELF-W06"));
	}

	#[test]
	fn misaligned_entry_is_not_in_the_executable_segment() {
		let b = ElfBuilder::new()
			.exec_segment(0x0010_0000, &[asm::nop(); 4])
			.entry(0x0010_0002)
			.build();
		let a = run(&b, &[]).unwrap();
		assert!(!a.evidence.criteria.entry_in_executable_segment);
		assert!(!a.evidence.satisfied);
		assert_eq!(a.warnings[0].code, "RF-ELF-W01");
	}

	#[test]
	fn mostly_data_in_code_warns_w05() {
		let b = ElfBuilder::new()
			.exec_segment(0x0010_0000, &[0x7400_0000; 8])
			.build();
		let a = run(&b, &[]).unwrap();
		assert!(a.warnings.iter().any(|w| w.code == "RF-ELF-W05"));
		assert!(a.evidence.satisfied);
	}

	#[test]
	fn segment_outside_main_memory_warns_w02() {
		let b = ElfBuilder::new()
			.exec_segment(0x0100_0000, &[asm::nop(); 4])
			.segment(0x0300_0000, vec![0; 4], 0, PF_R)
			.build();
		let a = run(&b, &[]).unwrap();
		assert_eq!(a.warnings.len(), 1);
		assert_eq!(a.warnings[0].code, "RF-ELF-W02");
	}

	#[test]
	fn malformed_module_file_is_a_warning_not_an_error() {
		let f = rich_fixture();
		let bad = [ModuleFile {
			name: "BAD.IRX",
			bytes: b"junk",
		}];
		let a = run(&f.executable, &bad).unwrap();
		assert_eq!(a.warnings.len(), 1);
		assert_eq!(a.warnings[0].code, "RF-ELF-W04");
		assert!(a.evidence.satisfied);
	}

	#[test]
	fn errors_pass_through_with_codes() {
		assert_eq!(run(b"MZ", &[]).unwrap_err().code(), Some("RF-ELF-001"));
		assert_eq!(run(&[], &[]).unwrap_err().code(), Some("RF-ELF-003"));
		let mut b = ElfBuilder::new().exec_segment(0, &[0]).build();
		crate::test_support::patch_u16(&mut b, crate::test_support::offsets::PHENTSIZE, 0);
		assert_eq!(run(&b, &[]).unwrap_err().code(), Some("RF-ELF-003"));
	}

	#[test]
	fn cancellation_returns_cancelled() {
		let f = rich_fixture();
		let r = analyze_boot_executable(
			&AnalysisInput {
				boot_name: "B",
				executable: &f.executable,
				modules: &[],
			},
			&AnalysisLimits::default(),
			&AtomicBool::new(true),
		);
		assert_eq!(r, Err(ElfError::Cancelled));
	}

	#[test]
	fn limits_hit_is_sorted_and_deduplicated() {
		let f = rich_fixture();
		let limits = AnalysisLimits {
			max_syscall_stubs: 1,
			max_vu_candidates: 1,
			..AnalysisLimits::default()
		};
		let a = analyze_boot_executable(
			&AnalysisInput {
				boot_name: "B",
				executable: &f.executable,
				modules: &[],
			},
			&limits,
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(a.limits_hit, ["max_syscall_stubs", "max_vu_candidates"]);
		assert_eq!(a.syscall_stubs.items.len(), 1);
		assert_eq!(a.vu_candidates.len(), 1);
	}

	#[test]
	fn boot_name_is_sanitised_and_capped() {
		let b = ElfBuilder::new().exec_segment(0x1000, &[0]).build();
		let long = format!("A\u{1}{}", "x".repeat(100));
		let a = analyze_boot_executable(
			&AnalysisInput {
				boot_name: &long,
				executable: &b,
				modules: &[],
			},
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(a.input.boot_name.len(), 64);
		assert!(a.input.boot_name.starts_with("A?x"));
	}

	#[test]
	fn zero_length_executable_segment_does_not_satisfy() {
		let b = ElfBuilder::new()
			.segment(0x0010_0000, Vec::new(), 64, PF_R | PF_X)
			.build();
		let a = run(&b, &[]).unwrap();
		assert!(!a.evidence.satisfied);
	}
}
