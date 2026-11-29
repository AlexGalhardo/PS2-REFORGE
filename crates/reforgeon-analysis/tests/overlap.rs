//! Which overlaps of loadable segments the analysis refuses, and why (BUG-019).
//!
//! Every file here is synthetic: segments of zero bytes at made-up addresses. The tests pin the
//! rule as it is. A change of the rule is a new meaning for the address-to-content map and needs a
//! decision first (see `docs/development/bugs/BUG-019.md`).
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::collections::HashSet;
use std::sync::atomic::AtomicBool;

use proptest::prelude::*;
use reforgeon_analysis::test_support::{
	ElfBuilder, IopModuleBuilder, PF_R, PF_W, PF_X, offsets, patch_u32,
};
use reforgeon_analysis::{
	Analysis, AnalysisInput, AnalysisLimits, ElfError, ModuleFile, W04_IOP_MODULE_MALFORMED,
	analyze_boot_executable, inspect_iop_module,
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

fn sharing(index: u32) -> ElfError {
	ElfError::InvalidSegment {
		index,
		reason: "executable segments share file bytes",
	}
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
fn equal_and_nested_ranges_with_their_own_file_bytes_are_refused() {
	let rw = PF_R | PF_W;
	for (a, b) in [
		(seg(BASE, 16, 0, rw), seg(BASE, 16, 0, rw)),
		(seg(BASE, 64, 0, rw), seg(BASE + 0x10, 4, 0, rw)),
		(seg(BASE + 0x10, 4, 0, rw), seg(BASE, 64, 0, rw)),
	] {
		assert_eq!(
			analyze(&build(&[a, b])).unwrap_err(),
			overlapping(0, 1),
			"{a:?} {b:?}"
		);
	}
}

#[test]
fn the_same_file_bytes_at_the_same_addresses_are_refused() {
	// Each shared address has one content: the second segment is the first one again, or starts
	// in the middle of it, with its file offset moved by the same amount as its address.
	for shift in [0, 8] {
		for (flags, share) in [(PF_R | PF_W, false), (PF_R | PF_X, true)] {
			let mut file = build(&[
				seg(BASE, 16, 0, flags),
				seg(BASE + shift, 16 - shift, 0, flags),
			]);
			let first = header_field(&file, 0, P_OFFSET);
			set_header_field(&mut file, 1, P_OFFSET, first + shift);
			let e = analyze(&file).unwrap_err();
			if share {
				// The check of shared file bytes runs first, so code gives the other error.
				assert_eq!(e, sharing(1), "shift {shift}");
			} else {
				assert_eq!(e, overlapping(0, 1), "shift {shift}");
			}
			assert_eq!(e.code(), Some("RF-ELF-004"));
		}
	}
}

#[test]
fn the_memory_rule_does_not_look_at_the_flags() {
	// SDD-020 section 7 names executable segments only; the code refuses every pair.
	let flags = [PF_R, PF_R | PF_W, PF_R | PF_X, PF_R | PF_W | PF_X, 0];
	for a in flags {
		for b in flags {
			let file = build(&[seg(BASE, 16, 0, a), seg(BASE + 8, 16, 0, b)]);
			assert_eq!(
				analyze(&file).unwrap_err(),
				overlapping(0, 1),
				"flags {a} {b}"
			);
		}
	}
}

#[test]
fn an_executable_memory_only_segment_in_a_zero_filled_tail_is_refused() {
	// Zeros when the program is loaded, but code may appear there later (an overlay window), so
	// this is not the zero-over-zero case of data segments.
	for (first, second) in [
		(PF_R | PF_X, PF_R | PF_X),
		(PF_R | PF_W, PF_R | PF_X),
		(PF_R | PF_X, PF_R | PF_W),
	] {
		let file = build(&[seg(BASE, 8, 24, first), seg(BASE + 0x10, 0, 16, second)]);
		assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
	}
}

#[test]
fn zero_filled_memory_starts_exactly_where_the_file_bytes_end() {
	// Both are refused today. The first one shares only zeros, the second one also shares the
	// last file byte of segment 0, so a future rule must tell them apart.
	for start in [BASE + 8, BASE + 7] {
		let file = build(&[seg(BASE, 8, 24, PF_R), seg(start, 0, 16, PF_R)]);
		assert_eq!(analyze(&file).unwrap_err(), overlapping(0, 1));
	}
}

#[test]
fn the_error_names_the_first_pair_in_table_order_only() {
	// All three segments meet. The error says nothing about the pairs after the first one.
	let rw = PF_R | PF_W;
	let all = build(&[
		seg(BASE, 16, 0, rw),
		seg(BASE + 4, 16, 0, rw),
		seg(BASE + 8, 16, 0, rw),
	]);
	assert_eq!(analyze(&all).unwrap_err(), overlapping(0, 1));
	// Only headers 1 and 2 meet, which gives the same error text as BUG-019.
	let second = build(&[
		seg(BASE, 16, 0, rw),
		seg(BASE + 0x100, 16, 0, rw),
		seg(BASE + 0x104, 16, 0, rw),
	]);
	let e = analyze(&second).unwrap_err();
	assert_eq!(e, overlapping(1, 2));
	assert!(
		e.to_string().contains("segments 1 and 2 overlap in memory"),
		"{e}"
	);
	// The pair (0, 3) comes before (1, 2). So an error for 1 and 2 also means that header 0, if it
	// is loadable, meets nothing.
	let order = build(&[
		seg(BASE, 16, 0, rw),
		seg(BASE + 0x100, 16, 0, rw),
		seg(BASE + 0x104, 16, 0, rw),
		seg(BASE + 4, 4, 0, rw),
	]);
	assert_eq!(analyze(&order).unwrap_err(), overlapping(0, 3));
}

#[test]
fn ranges_that_end_at_the_top_of_the_address_space_do_not_wrap() {
	let top = u32::MAX - 31;
	let touching = build(&[seg(top, 16, 0, PF_R), seg(top + 16, 4, 12, PF_R)]);
	assert!(analyze(&touching).is_ok(), "the second range ends at 2^32");
	let meeting = build(&[seg(top, 16, 1, PF_R), seg(top + 16, 4, 12, PF_R)]);
	assert_eq!(analyze(&meeting).unwrap_err(), overlapping(0, 1));
	let low = build(&[seg(0, 16, 0, PF_R), seg(top, 4, 28, PF_R)]);
	assert!(analyze(&low).is_ok(), "the end 2^32 is not address 0");
	// One byte more overflows. This check runs before the overlap check.
	let over = build(&[seg(top, 16, 1, PF_R), seg(top + 16, 4, 13, PF_R)]);
	let e = analyze(&over).unwrap_err();
	assert!(
		matches!(e, ElfError::InvalidSegment { index: 1, reason } if reason.contains("overflows")),
		"{e:?}"
	);
}

#[test]
fn addresses_are_compared_as_numbers_and_not_as_mirrors() {
	// `docs/research/ps2-hardware.md` lists KSEG0 and KSEG1 as mirrors. The rule compares the
	// addresses of the file only, so it does not see that these may be the same memory.
	for mirror in [0x8000_0000, 0xA000_0000] {
		let file = build(&[seg(BASE, 16, 0, PF_R), seg(BASE | mirror, 16, 0, PF_R)]);
		assert!(analyze(&file).is_ok(), "mirror {mirror:#x}");
	}
}

#[test]
fn code_and_data_may_share_file_bytes_and_the_words_are_counted_once() {
	let mut file = build(&[
		seg(BASE, 16, 0, PF_R | PF_X),
		seg(BASE + 0x1000, 16, 0, PF_R | PF_W),
	]);
	let first = header_field(&file, 0, P_OFFSET);
	set_header_field(&mut file, 1, P_OFFSET, first);
	assert_eq!(analyze(&file).unwrap().instruction_stats.words_swept, 4);
}

#[test]
fn the_rule_also_refuses_iop_modules_and_the_inventory_then_misses_them() {
	let good = IopModuleBuilder::new("m", 0x0101)
		.text(&[0; 4])
		.data(&[1; 16])
		.build();
	let loads: Vec<u32> = raw_segments(&good).iter().map(|s| s.index).collect();
	assert_eq!(loads.len(), 2, "a text and a data segment");
	let mut bad = good.clone();
	let text = header_field(&bad, loads[0] as usize, P_VADDR);
	set_header_field(&mut bad, loads[1] as usize, P_VADDR, text);
	assert_eq!(
		inspect_iop_module(&bad, &AnalysisLimits::default()).unwrap_err(),
		overlapping(loads[0], loads[1])
	);

	for (module, found) in [(&good, 1), (&bad, 0)] {
		let host = ElfBuilder::new()
			.segment(BASE, vec![0; 16], 0, PF_R | PF_X)
			.blob(module)
			.build();
		let a = analyze_boot_executable(
			&AnalysisInput {
				boot_name: "BOOT.ELF",
				executable: &host,
				modules: &[ModuleFile {
					name: "M.IRX",
					bytes: module,
				}],
			},
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		// One module inside the program and one as a file.
		assert_eq!(a.iop_modules.len(), 2 * found);
		let warnings = a
			.warnings
			.iter()
			.filter(|w| w.code == W04_IOP_MODULE_MALFORMED)
			.count();
		assert_eq!(warnings, 2 - 2 * found);
	}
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
	assert_eq!(analyze(&code).unwrap_err(), sharing(1));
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
	// The same in the other order of the table.
	assert!(
		analyze(&build(&[
			seg(BASE + 16, 16, 0, PF_R),
			seg(BASE, 8, 8, PF_R)
		]))
		.is_ok()
	);
	// A segment with no memory occupies no address, wherever it points and wherever it is in the
	// table.
	assert!(analyze(&build(&[seg(BASE, 16, 0, PF_R), seg(BASE + 8, 0, 0, PF_R)])).is_ok());
	assert!(analyze(&build(&[seg(BASE + 8, 0, 0, PF_R), seg(BASE, 16, 0, PF_R)])).is_ok());
}

// ---------------------------------------------------------------------------------------------
// The rule as a model. It reads the bytes of the file and lists every address (or file offset)
// one by one, so it cannot repeat a mistake of the range comparison in the code.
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
	let a: HashSet<u64> = (0..a_len).map(|n| a_start + n).collect();
	(0..b_len).any(|n| a.contains(&(b_start + n)))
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

/// Segments in one window of 256 bytes that starts at `base`. Every size and distance is a
/// multiple of `unit`. A range can end exactly where the window ends.
fn arb_seg(base: u32, unit: u32) -> impl Strategy<Value = Seg> {
	(
		0..=192 / unit,
		0..=32 / unit,
		0..=32 / unit,
		prop::sample::select(vec![PF_R, PF_R | PF_W, PF_R | PF_X, PF_R | PF_W | PF_X]),
	)
		.prop_map(move |(at, file, extra, flags)| {
			seg(base + at * unit, file * unit, extra * unit, flags)
		})
}

/// One to four segments at one end of the address space or in main memory, with odd addresses
/// and sizes too.
fn arb_segs() -> impl Strategy<Value = Vec<Seg>> {
	(
		prop::sample::select(vec![0, BASE, u32::MAX - 255]),
		prop::sample::select(vec![1, 4, 16]),
	)
		.prop_flat_map(|(base, unit)| prop::collection::vec(arb_seg(base, unit), 1..=4))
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
		segs in arb_segs(),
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
			(Some(("share", _, b)), Err(e)) => prop_assert_eq!(e, sharing(b)),
			(want, got) => prop_assert!(false, "model {:?}, analysis {:?}", want, got.map(|_| ())),
		}
	}

	/// An accepted file has one segment for every address, and no executable bytes are counted
	/// twice: the words that the sweep counts are the words that the executable segments hold.
	#[test]
	fn an_accepted_file_maps_each_address_once_and_counts_each_word_once(
		segs in prop::collection::vec(arb_seg(BASE, 4), 1..=4),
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
