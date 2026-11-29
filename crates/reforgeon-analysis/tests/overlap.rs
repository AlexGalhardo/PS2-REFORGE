//! Which overlaps of loadable segments the analysis refuses, and why (BUG-019).
//!
//! Every file here is synthetic: segments of zero bytes at made-up addresses. The tests pin the
//! rule as it is. A change of the rule is a new meaning for the address-to-content map and needs a
//! decision first (see `docs/development/bugs/BUG-019.md`).
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::sync::atomic::AtomicBool;

use proptest::prelude::*;
use reforgeon_analysis::test_support::{ElfBuilder, PF_R, PF_W, PF_X, offsets, patch_u32};
use reforgeon_analysis::{
	Analysis, AnalysisInput, AnalysisLimits, ElfError, analyze_boot_executable,
};

const BASE: u32 = 0x0010_0000;
const PHDR_LEN: usize = 32;
const PT_LOAD: u32 = 1;
/// A program header type of the MIPS ABI range; it is not loadable.
const PT_NOT_LOADABLE: u32 = 0x7000_0000;

/// One loadable segment: address, bytes in the file, extra zero-filled bytes, flags.
#[derive(Clone, Copy, Debug)]
struct Seg {
	vaddr: u32,
	filesz: u32,
	extra: u32,
	flags: u32,
}

fn seg(vaddr: u32, filesz: u32, extra: u32, flags: u32) -> Seg {
	Seg {
		vaddr,
		filesz,
		extra,
		flags,
	}
}

fn build(segs: &[Seg]) -> Vec<u8> {
	let mut b = ElfBuilder::new();
	for s in segs {
		b = b.segment(s.vaddr, vec![0; s.filesz as usize], s.extra, s.flags);
	}
	b.build()
}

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

fn phoff(file: &[u8]) -> usize {
	let at = offsets::PHOFF;
	usize::try_from(u32::from_le_bytes(file[at..at + 4].try_into().unwrap())).unwrap()
}

fn header_field(file: &[u8], index: usize, field: usize) -> u32 {
	let at = phoff(file) + index * PHDR_LEN + field;
	u32::from_le_bytes(file[at..at + 4].try_into().unwrap())
}

fn set_header_field(file: &mut [u8], index: usize, field: usize, value: u32) {
	let at = phoff(file) + index * PHDR_LEN + field;
	assert!(patch_u32(file, at, value));
}

const P_TYPE: usize = 0;
const P_OFFSET: usize = 4;
const P_VADDR: usize = 8;
const P_FILESZ: usize = 16;
const P_MEMSZ: usize = 20;
const P_FLAGS: usize = 24;

fn overlapping(first: u32, second: u32) -> ElfError {
	ElfError::OverlappingSegments { first, second }
}

// ---------------------------------------------------------------------------------------------
// The kinds of overlap, one by one. "Refused" is what the rule does today.
// ---------------------------------------------------------------------------------------------

#[test]
fn file_backed_bytes_that_meet_in_memory_are_refused() {
	// Two segments with their own file bytes over the same addresses: two contents, one address.
	let file = build(&[
		seg(BASE, 16, 0, PF_R | PF_W),
		seg(BASE + 8, 16, 0, PF_R | PF_W),
	]);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
}

#[test]
fn a_zero_filled_tail_over_file_backed_bytes_is_refused() {
	// The tail of segment 0 (zeros) covers the file bytes of segment 1: which one wins depends
	// on a load order that no document of this repository defines.
	let file = build(&[
		seg(BASE, 8, 24, PF_R | PF_W),
		seg(BASE + 0x10, 8, 0, PF_R | PF_W),
	]);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
}

#[test]
fn file_backed_bytes_over_a_zero_filled_tail_in_the_other_order_are_refused() {
	let file = build(&[
		seg(BASE + 0x10, 8, 0, PF_R | PF_W),
		seg(BASE, 8, 24, PF_R | PF_W),
	]);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
}

#[test]
fn a_memory_only_segment_inside_a_zero_filled_tail_is_refused_today() {
	// Zero over zero: no byte of this overlap has file content in either segment. It is refused
	// today. Whether it should be accepted is a decision for the maintainer (BUG-019, "Options").
	let file = build(&[
		seg(BASE, 8, 24, PF_R | PF_W),
		seg(BASE + 0x10, 0, 16, PF_R | PF_W),
	]);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
}

#[test]
fn two_memory_only_segments_that_meet_are_refused_today() {
	let file = build(&[
		seg(BASE, 0, 32, PF_R | PF_W),
		seg(BASE + 0x10, 0, 32, PF_R | PF_W),
	]);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
}

#[test]
fn a_memory_only_segment_over_file_backed_bytes_is_refused() {
	// Possibly an overlay window or a bss declared twice: the meaning is not defined here.
	let file = build(&[
		seg(BASE, 32, 0, PF_R | PF_W),
		seg(BASE + 0x10, 0, 32, PF_R | PF_W),
	]);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
}

#[test]
fn an_executable_memory_only_segment_over_code_is_refused() {
	let file = build(&[
		seg(BASE, 32, 0, PF_R | PF_X),
		seg(BASE + 0x10, 0, 32, PF_R | PF_X),
	]);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
}

#[test]
fn the_same_segment_twice_is_refused() {
	let file = build(&[seg(BASE, 16, 0, PF_R | PF_W), seg(BASE, 16, 0, PF_R | PF_W)]);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
}

#[test]
fn the_same_file_bytes_mapped_at_two_addresses_are_refused_for_code_only() {
	let mut data = build(&[
		seg(BASE, 16, 0, PF_R | PF_W),
		seg(BASE + 0x1000, 16, 0, PF_R | PF_W),
	]);
	let first = header_field(&data, 0, P_OFFSET);
	set_header_field(&mut data, 1, P_OFFSET, first);
	assert!(analyze(&data).is_ok(), "data may share file bytes");

	let mut code = build(&[
		seg(BASE, 16, 0, PF_R | PF_X),
		seg(BASE + 0x1000, 16, 0, PF_R | PF_X),
	]);
	let first = header_field(&code, 0, P_OFFSET);
	set_header_field(&mut code, 1, P_OFFSET, first);
	let e = analyze(&code).unwrap_err();
	assert!(
		matches!(e, ElfError::InvalidSegment { index: 1, reason } if reason.contains("share file bytes")),
		"{e:?}"
	);
}

#[test]
fn a_header_that_is_not_loadable_overlaps_nothing_and_still_counts_in_the_indices() {
	let mut file = build(&[
		seg(BASE, 16, 0, PF_R | PF_W),
		seg(BASE + 0x8, 16, 0, PF_R | PF_W),
		seg(BASE + 0x100, 16, 0, PF_R | PF_W),
	]);
	set_header_field(&mut file, 1, P_TYPE, PT_NOT_LOADABLE);
	assert!(analyze(&file).is_ok(), "header 1 is not a loadable segment");
	// Header 2 now meets header 0: the error names the raw header indices 0 and 2.
	set_header_field(&mut file, 2, P_VADDR, BASE + 4);
	assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 2));
}

#[test]
fn segments_that_only_touch_or_are_empty_are_accepted() {
	assert!(
		analyze(&build(&[
			seg(BASE, 16, 0, PF_R),
			seg(BASE + 16, 16, 0, PF_R)
		]))
		.is_ok()
	);
	assert!(
		analyze(&build(&[
			seg(BASE, 8, 8, PF_R),
			seg(BASE + 16, 16, 0, PF_R)
		]))
		.is_ok()
	);
	// A segment with no memory occupies no address, wherever it points.
	assert!(analyze(&build(&[seg(BASE, 16, 0, PF_R), seg(BASE + 8, 0, 0, PF_R)])).is_ok());
}

// ---------------------------------------------------------------------------------------------
// The rule as a model, read from the bytes of the file and not from the code under test.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Raw {
	index: u32,
	offset: u64,
	vaddr: u64,
	filesz: u64,
	memsz: u64,
	executable: bool,
}

fn raw_segments(file: &[u8]) -> Vec<Raw> {
	let count = usize::from(u16::from_le_bytes(
		file[offsets::PHNUM..offsets::PHNUM + 2].try_into().unwrap(),
	));
	(0..count)
		.filter(|&i| header_field(file, i, P_TYPE) == PT_LOAD)
		.map(|i| Raw {
			index: u32::try_from(i).unwrap(),
			offset: u64::from(header_field(file, i, P_OFFSET)),
			vaddr: u64::from(header_field(file, i, P_VADDR)),
			filesz: u64::from(header_field(file, i, P_FILESZ)),
			memsz: u64::from(header_field(file, i, P_MEMSZ)),
			executable: header_field(file, i, P_FLAGS) & PF_X != 0,
		})
		.collect()
}

fn intersect(a_start: u64, a_len: u64, b_start: u64, b_len: u64) -> bool {
	a_len > 0 && b_len > 0 && a_start < b_start + b_len && b_start < a_start + a_len
}

/// What the rule must give for these segments: the first executable pair that shares file
/// bytes, else the first pair that meets in memory, else nothing.
fn model(segs: &[Raw]) -> Option<(&'static str, u32, u32)> {
	for (i, a) in segs.iter().enumerate() {
		for b in &segs[i + 1..] {
			if a.executable && b.executable && intersect(a.offset, a.filesz, b.offset, b.filesz) {
				return Some(("share", a.index, b.index));
			}
		}
	}
	for (i, a) in segs.iter().enumerate() {
		for b in &segs[i + 1..] {
			if intersect(a.vaddr, a.memsz, b.vaddr, b.memsz) {
				return Some(("memory", a.index, b.index));
			}
		}
	}
	None
}

fn arb_seg() -> impl Strategy<Value = Seg> {
	(
		0u32..48,
		0u32..9,
		0u32..9,
		prop::sample::select(vec![PF_R, PF_R | PF_W, PF_R | PF_X]),
	)
		.prop_map(|(slot, file_words, extra_words, flags)| {
			seg(BASE + slot * 4, file_words * 4, extra_words * 4, flags)
		})
}

fn config() -> ProptestConfig {
	ProptestConfig {
		cases: 512,
		failure_persistence: None,
		..ProptestConfig::default()
	}
}

proptest! {
	#![proptest_config(config())]

	/// The answer of the analysis is the answer of the model, for one to four segments, with
	/// bytes of the file shared between segments and with headers that are not loadable.
	#[test]
	fn the_rule_is_the_model(
		segs in prop::collection::vec(arb_seg(), 1..=4),
		share in prop::collection::vec((0usize..4, 0usize..4), 0..3),
		skip in prop::option::of(0usize..4),
	) {
		let mut file = build(&segs);
		for (from, to) in share {
			if from < segs.len() && to < segs.len() && from != to && segs[to].filesz <= segs[from].filesz {
				let off = header_field(&file, from, P_OFFSET);
				set_header_field(&mut file, to, P_OFFSET, off);
			}
		}
		if let Some(i) = skip.filter(|i| *i < segs.len()) {
			set_header_field(&mut file, i, P_TYPE, PT_NOT_LOADABLE);
		}
		let raw = raw_segments(&file);
		let got = analyze(&file);
		match (model(&raw), got) {
			(None, Ok(_)) => {}
			(Some(("memory", a, b)), Err(e)) => prop_assert_eq!(e, overlapping(a, b)),
			(Some(("share", _, b)), Err(ElfError::InvalidSegment { index, reason })) => {
				prop_assert_eq!(index, b);
				prop_assert!(reason.contains("share file bytes"));
			}
			(want, got) => prop_assert!(false, "model {:?}, analysis {:?}", want, got.map(|_| ())),
		}
	}

	/// An accepted file has one segment for every address, and no executable bytes are counted
	/// twice: the words that the sweep counts are the words that the executable segments hold.
	#[test]
	fn an_accepted_file_maps_each_address_once_and_counts_each_word_once(
		segs in prop::collection::vec(arb_seg(), 1..=4),
	) {
		let file = build(&segs);
		if let Ok(a) = analyze(&file) {
			let raw = raw_segments(&file);
			for (i, x) in raw.iter().enumerate() {
				for y in &raw[i + 1..] {
					prop_assert!(!intersect(x.vaddr, x.memsz, y.vaddr, y.memsz));
				}
			}
			let held: u64 = raw.iter().filter(|s| s.executable).map(|s| s.filesz / 4).sum();
			prop_assert_eq!(a.instruction_stats.words_swept, held);
		}
	}
}
