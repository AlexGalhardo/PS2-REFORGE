//! Contract test: uses only the items Wave B relies on (EPIC-003 section 7),
//! with their documented types, on a builder executable.

use std::sync::atomic::AtomicBool;

use reforgeon_analysis::test_support::{ElfBuilder, asm};
use reforgeon_analysis::{
	Analysis, AnalysisInput, AnalysisLimits, EM_MIPS, ElfError, ElfHeader, Evidence,
	InstructionClass, ModuleFile, analyze_boot_executable, classify_word, inspect_iop_module,
	parse_elf,
};

fn executable() -> Vec<u8> {
	ElfBuilder::new()
		.exec_segment(
			0x0010_0000,
			&[
				asm::addiu(asm::V1, asm::ZERO, -60),
				asm::syscall(),
				asm::jr(asm::RA),
				asm::nop(),
			],
		)
		.build()
}

#[test]
fn signatures_and_types_match_the_contract() {
	let analyze: fn(
		&AnalysisInput<'_>,
		&AnalysisLimits,
		&AtomicBool,
	) -> Result<Analysis, ElfError> = analyze_boot_executable;
	let parse: fn(&[u8], &AnalysisLimits) -> Result<reforgeon_analysis::ElfInfo, ElfError> =
		parse_elf;
	let classify: fn(u32) -> InstructionClass = classify_word;
	let inspect: fn(&[u8], &AnalysisLimits) -> Result<reforgeon_analysis::IopModuleInfo, ElfError> =
		inspect_iop_module;
	let code: fn(&ElfError) -> Option<&'static str> = ElfError::code;
	let value: fn(&Analysis) -> serde_json::Value = Analysis::to_json_value;
	let pretty: fn(&Analysis) -> String = Analysis::to_json_pretty;
	let _ = (analyze, parse, classify, inspect, code, value, pretty);
}

#[test]
fn analyze_boot_executable_on_a_builder_executable() {
	let exe = executable();
	let modules: [ModuleFile<'_>; 0] = [];
	let a = analyze_boot_executable(
		&AnalysisInput {
			boot_name: "SLUS_000.00",
			executable: &exe,
			modules: &modules,
		},
		&AnalysisLimits::default(),
		&AtomicBool::new(false),
	)
	.unwrap();
	assert_eq!(a.input.boot_name, "SLUS_000.00");
	assert_eq!(a.input.size_bytes, exe.len() as u64);
	assert_eq!(a.segments.len(), 1);
	assert_eq!(a.sections.len(), 0);
	assert_eq!(a.instruction_stats.words_swept, 4);
	assert_eq!(a.syscall_stubs.count, 1);
	assert_eq!(a.iop_modules.len(), 0);
	assert_eq!(a.vu_candidates.len(), 0);
	assert_eq!(a.warnings.len(), 0);
	assert_eq!(a.limits_hit.len(), 0);
	let e: Evidence = a.evidence;
	assert_eq!(e.level, "C2");
	assert!(e.satisfied);
	assert!(e.criteria.elf_parsed && e.criteria.has_executable_segment);
	assert!(e.criteria.entry_in_executable_segment && e.criteria.statistics_computed);
	assert!(a.to_json_value().is_object());
	assert!(a.to_json_pretty().starts_with("{\n  \"input\""));
}

#[test]
fn parse_classify_and_error_codes() {
	let exe = executable();
	let info = parse_elf(&exe, &AnalysisLimits::default()).unwrap();
	assert_eq!(info.header.entry, 0x0010_0000);
	assert_eq!(ElfHeader::parse(&exe).unwrap().program_header_count, 1);
	assert_eq!(EM_MIPS, 8);
	assert_eq!(classify_word(0), InstructionClass::Nop);
	assert_eq!(
		classify_word(asm::jr(asm::RA)),
		InstructionClass::JumpRegister
	);
	assert_eq!(
		parse_elf(b"nope", &AnalysisLimits::default())
			.unwrap_err()
			.code(),
		Some("RF-ELF-001")
	);
	assert_eq!(ElfError::Cancelled.code(), None);
	assert_eq!(
		inspect_iop_module(&exe, &AnalysisLimits::default())
			.unwrap_err()
			.code(),
		Some("RF-ELF-005")
	);
}

#[test]
fn error_display_never_names_a_path() {
	for e in [
		ElfError::BadMagic,
		ElfError::Cancelled,
		ElfError::UnsupportedMachine(3),
	] {
		let text = e.to_string();
		assert!(!text.contains('/') && !text.contains('\\'), "{text}");
	}
}
