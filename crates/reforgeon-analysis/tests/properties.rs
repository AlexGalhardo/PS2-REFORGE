//! Property tests: totality on random and mutated input, count bounds and
//! additivity of the sweep.

use std::sync::atomic::AtomicBool;

use proptest::prelude::*;
use reforgeon_analysis::test_support::{ElfBuilder, IopModuleBuilder, rich_fixture};
use reforgeon_analysis::{
	Analysis, AnalysisInput, AnalysisLimits, ElfError, InstructionClass, ModuleFile,
	analyze_boot_executable, classify_word, inspect_iop_module, parse_elf,
};

const CASES: u32 = 256;

fn config() -> ProptestConfig {
	ProptestConfig {
		cases: CASES,
		failure_persistence: None,
		..ProptestConfig::default()
	}
}

fn analyze(exe: &[u8], modules: &[ModuleFile<'_>]) -> Result<Analysis, ElfError> {
	analyze_boot_executable(
		&AnalysisInput {
			boot_name: "BOOT.ELF",
			executable: exe,
			modules,
		},
		&AnalysisLimits::default(),
		&AtomicBool::new(false),
	)
}

fn analyze_words(words: &[u32]) -> Result<Analysis, ElfError> {
	let exe = ElfBuilder::new().exec_segment(0x0010_0000, words).build();
	analyze(&exe, &[])
}

fn check_invariants(a: &Analysis) {
	let s = &a.instruction_stats;
	assert_eq!(s.by_class.iter().sum::<u64>(), s.words_swept);
	assert!(s.jump_link_words <= s.words_swept);
	assert_eq!(s.jump_link_words, s.count(InstructionClass::JumpLink));
	assert!(s.distinct_call_targets <= s.jump_link_words);
	assert_eq!(
		s.return_jumps + s.other_register_jumps + s.register_link_jumps,
		s.count(InstructionClass::JumpRegister)
	);
	assert_eq!(s.syscall_words, s.count(InstructionClass::Syscall));
	assert!(a.syscall_stubs.count <= s.syscall_words);
	assert_eq!(
		a.syscall_stubs.unmatched_syscall_words,
		s.syscall_words - a.syscall_stubs.count
	);
	let hist: u64 = a.syscall_stubs.histogram.iter().map(|&(_, c)| c).sum();
	assert_eq!(hist, a.syscall_stubs.count);
	assert!(s.unknown_share() >= 0.0 && s.unknown_share() <= 1.0);
	let json = a.to_json_pretty();
	assert!(json.starts_with('{'));
}

proptest! {
	#![proptest_config(config())]

	#[test]
	fn classify_word_is_total(word in any::<u32>()) {
		let _ = classify_word(word);
	}

	#[test]
	fn parsers_never_panic_on_random_bytes(bytes in prop::collection::vec(any::<u8>(), 0..2048)) {
		let limits = AnalysisLimits::default();
		let _ = parse_elf(&bytes, &limits);
		let _ = inspect_iop_module(&bytes, &limits);
		let _ = analyze(&bytes, &[]);
	}

	#[test]
	fn parsers_never_panic_on_random_bytes_behind_a_valid_magic(
		tail in prop::collection::vec(any::<u8>(), 0..1024)
	) {
		// Valid identification and machine so the table code is reached.
		let mut bytes = ElfBuilder::new().build();
		bytes.truncate(52);
		bytes.extend_from_slice(&tail);
		let limits = AnalysisLimits::default();
		let _ = parse_elf(&bytes, &limits);
		let _ = inspect_iop_module(&bytes, &limits);
		let _ = analyze(&bytes, &[]);
	}

	#[test]
	fn analysis_survives_mutated_builder_output(
		edits in prop::collection::vec((any::<usize>(), any::<u8>()), 0..12),
		cut in prop::option::of(any::<usize>()),
	) {
		let f = rich_fixture();
		let mut bytes = f.executable.clone();
		for (at, v) in edits {
			let n = bytes.len();
			if let Some(b) = bytes.get_mut(at % n) {
				*b = v;
			}
		}
		if let Some(c) = cut {
			let n = bytes.len();
			bytes.truncate(c % (n + 1));
		}
		let module = [ModuleFile { name: f.module_name, bytes: &f.module }];
		if let Ok(a) = analyze(&bytes, &module) {
			check_invariants(&a);
		}
	}

	#[test]
	fn mutated_modules_never_panic(
		edits in prop::collection::vec((any::<usize>(), any::<u8>()), 0..8),
	) {
		let mut bytes = IopModuleBuilder::new("m", 0x0101).text(&[0; 8]).data(&[1, 2]).bss(8).build();
		for (at, v) in edits {
			let n = bytes.len();
			if let Some(b) = bytes.get_mut(at % n) {
				*b = v;
			}
		}
		let _ = inspect_iop_module(&bytes, &AnalysisLimits::default());
	}

	#[test]
	fn counts_never_exceed_words_swept(words in prop::collection::vec(any::<u32>(), 0..512)) {
		let a = analyze_words(&words).unwrap();
		prop_assert_eq!(a.instruction_stats.words_swept, words.len() as u64);
		check_invariants(&a);
	}

	#[test]
	fn two_segments_overlap_exactly_when_their_ranges_intersect(
		a in 0u32..0x100, la in 0u32..0x40, b in 0u32..0x100, lb in 0u32..0x40,
	) {
		let (a, b) = (0x0010_0000 + a * 4, 0x0010_0000 + b * 4);
		let exe = ElfBuilder::new()
			.segment(a, vec![0; (la * 4) as usize], 0, 4)
			.segment(b, vec![0; (lb * 4) as usize], 0, 4)
			.build();
		let intersect = la > 0 && lb > 0 && a < b + lb * 4 && b < a + la * 4;
		let r = analyze(&exe, &[]);
		prop_assert_eq!(r.is_err(), intersect);
	}

	#[test]
	fn sweeping_separate_segments_equals_the_sum_of_the_parts(
		left in prop::collection::vec(any::<u32>(), 0..256),
		right in prop::collection::vec(any::<u32>(), 0..256),
	) {
		let both = ElfBuilder::new()
			.exec_segment(0x0010_0000, &left)
			.exec_segment(0x0020_0000, &right)
			.build();
		let whole = analyze(&both, &[]).unwrap().instruction_stats;
		let l = analyze_words(&left).unwrap().instruction_stats;
		let r = analyze_words(&right).unwrap().instruction_stats;
		prop_assert_eq!(whole.words_swept, l.words_swept + r.words_swept);
		for i in 0..whole.by_class.len() {
			prop_assert_eq!(whole.by_class[i], l.by_class[i] + r.by_class[i]);
		}
		prop_assert_eq!(whole.jump_link_words, l.jump_link_words + r.jump_link_words);
		prop_assert_eq!(whole.return_jumps, l.return_jumps + r.return_jumps);
		prop_assert_eq!(whole.other_register_jumps, l.other_register_jumps + r.other_register_jumps);
		prop_assert_eq!(whole.register_link_jumps, l.register_link_jumps + r.register_link_jumps);
		prop_assert_eq!(whole.syscall_words, l.syscall_words + r.syscall_words);
	}

	#[test]
	fn class_counts_of_a_concatenation_equal_the_sum_of_the_parts(
		left in prop::collection::vec(any::<u32>(), 0..256),
		right in prop::collection::vec(any::<u32>(), 0..256),
	) {
		let joined: Vec<u32> = left.iter().chain(right.iter()).copied().collect();
		let whole = analyze_words(&joined).unwrap().instruction_stats;
		let l = analyze_words(&left).unwrap().instruction_stats;
		let r = analyze_words(&right).unwrap().instruction_stats;
		for i in 0..whole.by_class.len() {
			prop_assert_eq!(whole.by_class[i], l.by_class[i] + r.by_class[i]);
		}
		prop_assert_eq!(whole.words_swept, l.words_swept + r.words_swept);
	}

	#[test]
	fn analysis_is_deterministic(words in prop::collection::vec(any::<u32>(), 0..128)) {
		prop_assert_eq!(analyze_words(&words).unwrap(), analyze_words(&words).unwrap());
	}
}
