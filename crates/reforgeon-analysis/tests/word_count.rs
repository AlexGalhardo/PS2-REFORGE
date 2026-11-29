//! The count of words that the sweep reports, and the criterion that depends on it (BUG-019,
//! second problem): in `analysis.json` the count is `instruction_stats.words_swept`, and
//! `evidence.satisfied` is never true with a count of zero. Synthetic files only.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::sync::atomic::AtomicBool;

use proptest::prelude::*;
use reforgeon_analysis::test_support::{ElfBuilder, PF_R, PF_W, PF_X, asm, words_to_bytes};
use reforgeon_analysis::{
	Analysis, AnalysisInput, AnalysisLimits, ElfError, analyze_boot_executable,
};

const BASE: u32 = 0x0010_0000;

fn analyze(file: &[u8]) -> Result<Analysis, ElfError> {
	analyze_boot_executable(
		&AnalysisInput {
			boot_name: "BOOT.ELF",
			executable: file,
			modules: &[],
		},
		&AnalysisLimits::default(),
		&AtomicBool::new(false),
	)
}

/// The count that a reader of `analysis.json` finds, and the verdict.
fn json_view(a: &Analysis) -> (Option<u64>, bool) {
	let v = a.to_json_value();
	let words = v["instruction_stats"]["words_swept"].as_u64();
	let satisfied = v["evidence"]["satisfied"].as_bool().unwrap();
	(words, satisfied)
}

fn code(n: usize) -> Vec<u32> {
	let mut w = vec![asm::nop(); n];
	if let Some(last) = w.last_mut() {
		*last = asm::jr(31);
	}
	w
}

#[test]
fn code_in_an_executable_segment_without_sections_is_counted() {
	let file = ElfBuilder::new().exec_segment(BASE, &code(16)).build();
	let a = analyze(&file).unwrap();
	assert!(
		a.sections.is_empty(),
		"no section headers, as in many games"
	);
	assert_eq!(json_view(&a), (Some(16), true));
}

#[test]
fn the_count_is_under_words_swept_and_not_under_total_words() {
	// SDD-020 section 5.6 names `words_swept`; SDD-000 section 11.4 names `total_words`. The
	// analysis writes the first (plan 003, D-5). A reader that asks for the other name sees a
	// missing value (BUG-019: `core_report.rs` reads `total_words` and shows 0).
	let file = ElfBuilder::new().exec_segment(BASE, &code(16)).build();
	let v = analyze(&file).unwrap().to_json_value();
	assert!(v["instruction_stats"].get("words_swept").is_some());
	assert!(v["instruction_stats"].get("total_words").is_none());
}

#[test]
fn code_in_a_segment_without_the_execute_flag_is_not_swept_and_does_not_satisfy() {
	let file = ElfBuilder::new()
		.segment(BASE, words_to_bytes(&code(16)), 0, PF_R | PF_W)
		.entry(BASE)
		.build();
	let a = analyze(&file).unwrap();
	assert_eq!(json_view(&a), (Some(0), false));
	assert!(!a.evidence.criteria.has_executable_segment);
}

#[test]
fn an_executable_segment_without_file_bytes_is_not_swept_and_does_not_satisfy() {
	let file = ElfBuilder::new()
		.segment(BASE, Vec::new(), 64, PF_R | PF_X)
		.entry(BASE)
		.build();
	let a = analyze(&file).unwrap();
	assert_eq!(json_view(&a), (Some(0), false));
}

#[test]
fn a_part_of_a_word_is_not_a_word() {
	let file = ElfBuilder::new()
		.segment(BASE, vec![0; 3], 0, PF_R | PF_X)
		.entry(BASE)
		.build();
	assert_eq!(json_view(&analyze(&file).unwrap()), (Some(0), false));
}

#[test]
fn an_entry_outside_the_code_does_not_satisfy_but_the_words_are_counted() {
	let file = ElfBuilder::new()
		.exec_segment(BASE, &code(8))
		.entry(BASE + 0x1000)
		.build();
	assert_eq!(json_view(&analyze(&file).unwrap()), (Some(8), false));
}

#[test]
fn packed_looking_code_is_counted_and_not_hidden() {
	// Words that look like data: the count stays the real count. Code that a packer hides still
	// sits in an executable segment, so the count is never zero for it.
	let mut x: u32 = 0x9E37_79B9;
	let words: Vec<u32> = (0..256)
		.map(|_| {
			x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
			x
		})
		.collect();
	let file = ElfBuilder::new().exec_segment(BASE, &words).build();
	let a = analyze(&file).unwrap();
	assert_eq!(a.instruction_stats.words_swept, 256);
	assert_eq!(json_view(&a), (Some(256), true));
}

#[test]
fn a_file_that_is_not_an_elf_gives_no_analysis_at_all() {
	// A packed boot program has no ELF header: there is no result with a count of zero.
	let e = analyze(&[0x50, 0x41, 0x43, 0x4B, 0, 0, 0, 0]).unwrap_err();
	assert_eq!(e.code(), Some("RF-ELF-001"));
}

fn arb_shape() -> impl Strategy<Value = (u32, u32, u32, u32, bool)> {
	(
		0u32..40,
		prop::sample::select(vec![PF_R, PF_R | PF_W, PF_R | PF_X, PF_R | PF_W | PF_X]),
		0u32..33,
		0u32..3,
		any::<bool>(),
	)
}

proptest! {
	#![proptest_config(ProptestConfig { cases: 256, failure_persistence: None, ..ProptestConfig::default() })]

	/// A verdict of "satisfied" always comes with a positive count in the JSON, whatever the
	/// flags, sizes, entry point or sections.
	#[test]
	fn satisfied_always_comes_with_a_positive_word_count(
		(slot, flags, file_bytes, entry_slot, with_section) in arb_shape(),
	) {
		let mut b = ElfBuilder::new()
			.segment(BASE + slot * 4, vec![0; file_bytes as usize], 8, flags)
			.entry(BASE + (slot + entry_slot) * 4);
		if with_section {
			b = b.section(".text", 1, 6, BASE + slot * 4, &[0; 4]);
		}
		if let Ok(a) = analyze(&b.build()) {
			let (words, satisfied) = json_view(&a);
			prop_assert_eq!(words, Some(a.instruction_stats.words_swept));
			if satisfied {
				prop_assert!(words.unwrap() > 0);
			}
		}
	}
}
