//! Candidate vector-unit microcode regions.
//!
//! Two signals, both informational (see the `confidence` field):
//!
//! - Name: sections whose name begins with `.vu` (ASCII case-insensitive).
//! - Pattern: 8-byte-aligned 256-byte windows, outside executable segments,
//!   in which at least [`MIN_MATCHING_PAIRS`] of the 32 64-bit instruction
//!   pairs are a vector-unit no-operation pair or a no-operation pair with the
//!   end-of-program bit. A pair is `lower` in the low 32 bits and `upper` in
//!   the high 32 bits; the no-operation encodings are upper `0x000002FF` and
//!   lower `0x8000033C` (public vector-unit instruction set documentation);
//!   the end bit is bit 30 of the upper word.
//!
//! The threshold is a documented constant, not calibrated against retail
//! executables; unmatched real microcode is expected.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::elf::ElfInfo;
use crate::error::ElfError;
use crate::limits::AnalysisLimits;

const WINDOW_BYTES: usize = 256;
const PAIR_BYTES: usize = 8;
const WINDOW_PAIRS: usize = WINDOW_BYTES / PAIR_BYTES;
/// Pairs per window needed to qualify: one quarter of the window.
pub(crate) const MIN_MATCHING_PAIRS: u32 = 8;
const NOP_PAIR: u64 = 0x0000_02ff_8000_033c;
const END_PAIR: u64 = 0x4000_02ff_8000_033c;
const CANCEL_EVERY_PAIRS: usize = 8192;

/// Why a region is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VuConfidence {
	/// The section name indicates vector-unit data.
	Name,
	/// The byte pattern resembles vector-unit microcode.
	Heuristic,
}

/// A candidate vector-unit microcode region in the executable file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VuCandidate {
	/// File offset of the first byte.
	pub offset: u64,
	/// Length in bytes.
	pub length_bytes: u64,
	/// Signal that produced the entry.
	pub confidence: VuConfidence,
	/// 1.0 for names; for patterns the best window's share of matching pairs.
	pub score: f64,
}

/// Result of [`find_vu_candidates`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VuScan {
	/// Candidates sorted by offset.
	pub candidates: Vec<VuCandidate>,
	/// Names of limits that truncated the list.
	pub limits_hit: Vec<&'static str>,
}

fn is_name_candidate(name: &str) -> bool {
	name.get(..3).is_some_and(|p| p.eq_ignore_ascii_case(".vu"))
}

/// File ranges not covered by executable segments.
fn non_executable_regions(elf: &ElfInfo, len: usize) -> Vec<(usize, usize)> {
	let mut exec: Vec<(usize, usize)> = elf
		.segments
		.iter()
		.filter(|s| s.is_executable() && s.file_size > 0)
		.map(|s| {
			let start = usize::try_from(s.file_offset).unwrap_or(usize::MAX);
			let end = start.saturating_add(usize::try_from(s.file_size).unwrap_or(usize::MAX));
			(start.min(len), end.min(len))
		})
		.collect();
	exec.sort_unstable();
	let mut out = Vec::new();
	let mut cursor = 0usize;
	for (s, e) in exec {
		if s > cursor {
			out.push((cursor, s));
		}
		cursor = cursor.max(e);
	}
	if cursor < len {
		out.push((cursor, len));
	}
	out
}

fn pair_at(bytes: &[u8], at: usize) -> Option<u64> {
	let raw = bytes.get(at..at.checked_add(PAIR_BYTES)?)?;
	<[u8; 8]>::try_from(raw).ok().map(u64::from_le_bytes)
}

#[derive(Default)]
struct OpenRegion {
	start: usize,
	end: usize,
	best: u32,
}

/// Scans `[start, end)` and appends merged qualifying regions to `out`.
fn scan_region(
	bytes: &[u8],
	(start, end): (usize, usize),
	cancel: &AtomicBool,
	out: &mut Vec<(usize, usize, u32)>,
) -> Result<(), ElfError> {
	let first = start.next_multiple_of(PAIR_BYTES);
	let mut ring = [false; WINDOW_PAIRS];
	let mut in_window = 0u32;
	let mut open: Option<OpenRegion> = None;
	let mut index = 0usize;
	let mut at = first;
	while at.saturating_add(PAIR_BYTES) <= end {
		if index.is_multiple_of(CANCEL_EVERY_PAIRS) && cancel.load(Ordering::Relaxed) {
			return Err(ElfError::Cancelled);
		}
		let hit = is_hit(bytes, at);
		let slot = index % WINDOW_PAIRS;
		if let Some(old) = ring.get_mut(slot) {
			if index >= WINDOW_PAIRS && *old {
				in_window -= 1;
			}
			*old = hit;
		}
		if hit {
			in_window += 1;
		}
		index += 1;
		if index >= WINDOW_PAIRS && in_window >= MIN_MATCHING_PAIRS {
			let win_end = at + PAIR_BYTES;
			let win_start = win_end - WINDOW_BYTES;
			match open.as_mut() {
				Some(r) if win_start <= r.end => {
					r.end = win_end;
					r.best = r.best.max(in_window);
				}
				_ => {
					if let Some(r) = open.take() {
						out.push((r.start, r.end, r.best));
					}
					open = Some(OpenRegion {
						start: win_start,
						end: win_end,
						best: in_window,
					});
				}
			}
		}
		at += PAIR_BYTES;
	}
	if let Some(r) = open {
		out.push((r.start, r.end, r.best));
	}
	Ok(())
}

fn is_hit(bytes: &[u8], at: usize) -> bool {
	pair_at(bytes, at).is_some_and(|p| p == NOP_PAIR || p == END_PAIR)
}

/// Shrinks a window-granular region to its first and last matching pairs.
fn trim_region(bytes: &[u8], start: usize, end: usize) -> (usize, usize) {
	let mut s = start;
	while s + PAIR_BYTES <= end && !is_hit(bytes, s) {
		s += PAIR_BYTES;
	}
	let mut e = end;
	while e >= s + PAIR_BYTES && !is_hit(bytes, e - PAIR_BYTES) {
		e -= PAIR_BYTES;
	}
	(s, e)
}

fn overlaps(a: (u64, u64), b: (u64, u64)) -> bool {
	a.0 < b.1 && b.0 < a.1
}

/// Finds candidate vector-unit regions in `bytes`, the file `elf` was parsed
/// from.
///
/// `cancel` is checked every 8192 pairs.
///
/// # Errors
///
/// [`ElfError::Cancelled`] when `cancel` is set.
pub fn find_vu_candidates(
	bytes: &[u8],
	elf: &ElfInfo,
	limits: &AnalysisLimits,
	cancel: &AtomicBool,
) -> Result<VuScan, ElfError> {
	let mut all: Vec<VuCandidate> = Vec::new();
	for s in &elf.sections {
		if is_name_candidate(&s.name) && s.section_type != 8 && s.size > 0 {
			all.push(VuCandidate {
				offset: u64::from(s.offset),
				length_bytes: u64::from(s.size),
				confidence: VuConfidence::Name,
				score: 1.0,
			});
		}
	}
	let name_ranges: Vec<(u64, u64)> = all
		.iter()
		.map(|c| (c.offset, c.offset + c.length_bytes))
		.collect();
	let mut found = Vec::new();
	for region in non_executable_regions(elf, bytes.len()) {
		scan_region(bytes, region, cancel, &mut found)?;
	}
	for (s, e, best) in found {
		let (s, e) = trim_region(bytes, s, e);
		let range = (s as u64, e as u64);
		if name_ranges.iter().any(|&n| overlaps(n, range)) {
			continue;
		}
		all.push(VuCandidate {
			offset: range.0,
			length_bytes: range.1 - range.0,
			confidence: VuConfidence::Heuristic,
			score: f64::from(best) / f64::from(u32::try_from(WINDOW_PAIRS).unwrap_or(32)),
		});
	}
	let cap = usize::try_from(limits.max_vu_candidates).unwrap_or(usize::MAX);
	let mut limits_hit = Vec::new();
	if all.len() > cap {
		all.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.offset.cmp(&b.offset)));
		all.truncate(cap);
		limits_hit.push("max_vu_candidates");
	}
	all.sort_by_key(|c| c.offset);
	Ok(VuScan {
		candidates: all,
		limits_hit,
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::parse_elf;
	use crate::test_support::{ElfBuilder, SHT_PROGBITS, asm};

	fn xorshift(state: &mut u64) -> u64 {
		*state ^= *state << 13;
		*state ^= *state >> 7;
		*state ^= *state << 17;
		*state
	}

	fn pair_bytes(p: u64) -> [u8; 8] {
		p.to_le_bytes()
	}

	/// `n` pairs: every `nop_every`-th is a no-op pair (every 5th of those
	/// carries the end bit), the rest are noise.
	fn region(n: usize, nop_every: usize) -> Vec<u8> {
		let mut s = 0x9e37_79b9_7f4a_7c15u64;
		let mut out = Vec::new();
		for i in 0..n {
			let p = if nop_every > 0 && i % nop_every == 0 {
				if (i / nop_every) % 5 == 4 {
					END_PAIR
				} else {
					NOP_PAIR
				}
			} else {
				xorshift(&mut s) | 1 << 62 | 1
			};
			out.extend_from_slice(&pair_bytes(p));
		}
		out
	}

	fn scan_with(builder: &ElfBuilder, l: &AnalysisLimits) -> VuScan {
		let bytes = builder.build();
		let elf = parse_elf(&bytes, l).unwrap();
		find_vu_candidates(&bytes, &elf, l, &AtomicBool::new(false)).unwrap()
	}

	fn scan(builder: &ElfBuilder) -> VuScan {
		scan_with(builder, &AnalysisLimits::default())
	}

	fn base() -> ElfBuilder {
		ElfBuilder::new().exec_segment(0x0010_0000, &[asm::nop(); 8])
	}

	#[test]
	fn region_of_nop_and_end_pairs_with_noise_is_a_heuristic_candidate() {
		let r = region(128, 2); // 50% no-op pairs, 1024 bytes
		let built = base().blob(&r).build_layout();
		let elf = parse_elf(&built.bytes, &AnalysisLimits::default()).unwrap();
		let scan = find_vu_candidates(
			&built.bytes,
			&elf,
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(scan.candidates.len(), 1);
		let c = scan.candidates[0];
		assert_eq!(c.confidence, VuConfidence::Heuristic);
		assert!(c.score >= 0.25 && c.score <= 1.0, "{}", c.score);
		let blob = u64::from(built.blob_offsets[0]);
		assert!(c.offset >= blob && c.offset + c.length_bytes <= blob + 1024);
		assert_eq!(scan.limits_hit.len(), 0);
	}

	#[test]
	fn pure_noise_zero_fill_and_short_regions_give_nothing() {
		assert_eq!(scan(&base().blob(&region(512, 0))).candidates.len(), 0);
		assert_eq!(scan(&base().blob(&[0u8; 4096])).candidates.len(), 0);
		// 31 pairs of pure no-ops is shorter than one window.
		let short = region(31, 1);
		assert_eq!(scan(&base().blob(&short)).candidates.len(), 0);
	}

	#[test]
	fn threshold_boundary_is_eight_of_thirty_two() {
		let mut eight = vec![0u8; 256];
		let mut seven = vec![0u8; 256];
		for i in 0..8 {
			eight[i * 32..i * 32 + 8].copy_from_slice(&pair_bytes(NOP_PAIR));
			if i < 7 {
				seven[i * 32..i * 32 + 8].copy_from_slice(&pair_bytes(NOP_PAIR));
			}
		}
		let s = scan(&base().blob(&eight));
		assert_eq!(s.candidates.len(), 1);
		assert!((s.candidates[0].score - 0.25).abs() < 1e-12);
		// First hit at pair 0, last at pair 28: 29 pairs.
		assert_eq!(s.candidates[0].length_bytes, 232);
		assert_eq!(scan(&base().blob(&seven)).candidates.len(), 0);
	}

	#[test]
	fn adjacent_windows_merge_into_one_region() {
		let r = vec![NOP_PAIR; 256]
			.into_iter()
			.flat_map(pair_bytes)
			.collect::<Vec<u8>>(); // 2048 bytes of no-ops
		let s = scan(&base().blob(&r));
		assert_eq!(s.candidates.len(), 1);
		assert_eq!(s.candidates[0].length_bytes, 2048);
		assert!((s.candidates[0].score - 1.0).abs() < 1e-12);
	}

	#[test]
	fn executable_segments_are_not_scanned() {
		let words: Vec<u32> = [0x8000_033c, 0x0000_02ff].repeat(256);
		let s = scan(&ElfBuilder::new().exec_segment(0x0010_0000, &words));
		assert_eq!(s.candidates.len(), 0);
		// The same bytes in a data segment are found.
		let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
		let s = scan(&ElfBuilder::new().data_segment(0x0020_0000, &bytes, 0));
		assert_eq!(s.candidates.len(), 1);
	}

	#[test]
	fn section_named_vu_gives_name_confidence() {
		let b = base()
			.section(".VUdata", SHT_PROGBITS, 0, 0, &[7u8; 64])
			.section(".data", SHT_PROGBITS, 0, 0, &[7u8; 64])
			.section(".vu", SHT_PROGBITS, 0, 0, &[]);
		let s = scan(&b);
		assert_eq!(s.candidates.len(), 1);
		assert_eq!(s.candidates[0].confidence, VuConfidence::Name);
		assert_eq!(s.candidates[0].length_bytes, 64);
		assert!((s.candidates[0].score - 1.0).abs() < f64::EPSILON);
	}

	#[test]
	fn name_candidate_suppresses_overlapping_heuristic_region() {
		let r = vec![NOP_PAIR; 64]
			.into_iter()
			.flat_map(pair_bytes)
			.collect::<Vec<u8>>();
		let s = scan(&base().section(".vutext", SHT_PROGBITS, 0, 0, &r));
		assert_eq!(s.candidates.len(), 1);
		assert_eq!(s.candidates[0].confidence, VuConfidence::Name);
	}

	#[test]
	fn cap_keeps_best_scores_and_output_is_sorted_by_offset() {
		let full = vec![NOP_PAIR; 32]
			.into_iter()
			.flat_map(pair_bytes)
			.collect::<Vec<u8>>();
		let mut quarter = vec![0u8; 256];
		for i in 0..8 {
			quarter[i * 32..i * 32 + 8].copy_from_slice(&pair_bytes(NOP_PAIR));
		}
		let b = base()
			.blob(&quarter)
			.blob(&[0xffu8; 512])
			.blob(&full)
			.blob(&[0xffu8; 512])
			.blob(&quarter);
		let all = scan(&b);
		assert_eq!(all.candidates.len(), 3);
		assert!(all.candidates.windows(2).all(|w| w[0].offset < w[1].offset));
		let l = AnalysisLimits {
			max_vu_candidates: 1,
			..AnalysisLimits::default()
		};
		let one = scan_with(&b, &l);
		assert_eq!(one.candidates.len(), 1);
		assert!((one.candidates[0].score - 1.0).abs() < 1e-12);
		assert_eq!(one.limits_hit, ["max_vu_candidates"]);
	}

	#[test]
	fn cancel_is_reported() {
		let bytes = base().blob(&region(256, 0)).build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		assert_eq!(
			find_vu_candidates(
				&bytes,
				&elf,
				&AnalysisLimits::default(),
				&AtomicBool::new(true)
			),
			Err(ElfError::Cancelled)
		);
	}

	#[test]
	fn deterministic() {
		let b = base().blob(&region(128, 2));
		assert_eq!(scan(&b), scan(&b));
	}
}
