//! Bounded byte-range diff.
//!
//! The result holds addresses, lengths and counts only, never byte values,
//! and its size depends on `max_runs`, not on the size of the inputs.

use crate::checkpoint::MemoryRange;

/// Comparison block: equal blocks are skipped with one slice comparison.
const BLOCK: usize = 4096;

/// Outcome of [`diff_ranges`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiffResult {
	/// Address of the first differing byte, `None` when the inputs are equal
	/// outside the mask.
	pub first_address: Option<u32>,
	/// Number of differing bytes outside the mask.
	pub mismatch_bytes: u64,
	/// Maximal runs of differing bytes as `(address, length)`, at most
	/// `max_runs` of them, in address order.
	pub runs: Vec<(u32, u32)>,
	/// `true` when more runs existed than were recorded.
	pub runs_truncated: bool,
	/// Number of runs that existed but were not recorded.
	pub runs_omitted: u64,
}

struct Acc {
	base: u64,
	max_runs: usize,
	mismatch: u64,
	first: Option<u64>,
	runs: Vec<(u32, u32)>,
	omitted: u64,
	open: Option<(u64, u64)>,
}

impl Acc {
	fn add_span(&mut self, start: u64, end: u64) {
		if end <= start {
			return;
		}
		self.mismatch += end - start;
		if self.first.is_none() {
			self.first = Some(start);
		}
		match self.open {
			Some((s, e)) if e == start => self.open = Some((s, end)),
			_ => {
				self.flush();
				self.open = Some((start, end));
			}
		}
	}

	fn flush(&mut self) {
		if let Some((s, e)) = self.open.take() {
			if self.runs.len() < self.max_runs {
				let address = u32::try_from(self.base + s).unwrap_or(u32::MAX);
				let length = u32::try_from(e - s).unwrap_or(u32::MAX);
				self.runs.push((address, length));
			} else {
				self.omitted += 1;
			}
		}
	}
}

/// Mask intervals as sorted, merged offsets inside `[0, n)`.
fn relative_mask(mask: &[MemoryRange], base: u32, n: usize) -> Vec<(u64, u64)> {
	let base = u64::from(base);
	let n = n as u64;
	let mut spans: Vec<(u64, u64)> = mask
		.iter()
		.filter_map(|m| {
			let lo = u64::from(m.address).max(base);
			let hi = m.end().min(base + n);
			(lo < hi).then(|| (lo - base, hi - base))
		})
		.collect();
	spans.sort_unstable();
	let mut merged: Vec<(u64, u64)> = Vec::with_capacity(spans.len());
	for (s, e) in spans {
		match merged.last_mut() {
			Some(last) if s <= last.1 => last.1 = last.1.max(e),
			_ => merged.push((s, e)),
		}
	}
	merged
}

fn compare_segment(acc: &mut Acc, left: &[u8], right: &[u8], from: usize, to: usize) {
	let common = left.len().min(right.len());
	let cmp_end = to.min(common);
	let mut start = from;
	while start < cmp_end {
		let stop = (start + BLOCK).min(cmp_end);
		if let (Some(ca), Some(cb)) = (left.get(start..stop), right.get(start..stop))
			&& ca != cb
		{
			for (k, (x, y)) in ca.iter().zip(cb).enumerate() {
				if x != y {
					let pos = (start + k) as u64;
					acc.add_span(pos, pos + 1);
				}
			}
		}
		start = stop;
	}
	// Bytes present on one side only count as differences.
	let tail_start = from.max(common);
	if tail_start < to {
		acc.add_span(tail_start as u64, to as u64);
	}
}

/// Compares two byte slices that both start at guest address `base`.
///
/// Bytes whose address falls inside any `mask` range are ignored. If the
/// slices differ in length, the bytes of the longer one beyond the shorter
/// count as differences. At most `max_runs` runs are recorded; counting
/// continues past that point. Addresses beyond `u32::MAX` are clamped.
#[must_use]
pub fn diff_ranges(
	a: &[u8],
	b: &[u8],
	base: u32,
	mask: &[MemoryRange],
	max_runs: usize,
) -> DiffResult {
	let n = a.len().max(b.len());
	let mut acc = Acc {
		base: u64::from(base),
		max_runs,
		mismatch: 0,
		first: None,
		runs: Vec::new(),
		omitted: 0,
		open: None,
	};
	let mut pos = 0_usize;
	for (ms, me) in relative_mask(mask, base, n) {
		let ms = usize::try_from(ms).unwrap_or(n);
		compare_segment(&mut acc, a, b, pos, ms);
		pos = usize::try_from(me).unwrap_or(n);
	}
	compare_segment(&mut acc, a, b, pos, n);
	acc.flush();
	DiffResult {
		first_address: acc
			.first
			.map(|f| u32::try_from(acc.base + f).unwrap_or(u32::MAX)),
		mismatch_bytes: acc.mismatch,
		runs: acc.runs,
		runs_truncated: acc.omitted > 0,
		runs_omitted: acc.omitted,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::{Duration, Instant};

	fn m(address: u32, length: u32) -> MemoryRange {
		MemoryRange { address, length }
	}

	#[test]
	fn identical_inputs_have_no_difference() {
		let a = vec![7_u8; 10_000];
		let r = diff_ranges(&a, &a, 0x1000, &[], 8);
		assert_eq!(r, DiffResult::default());
		assert_eq!(diff_ranges(&[], &[], 0, &[], 8), DiffResult::default());
	}

	#[test]
	fn one_byte_difference_reports_the_exact_address() {
		let a = vec![0_u8; 10_000];
		for pos in [0_usize, 1, 4095, 4096, 4097, 9_999] {
			let mut b = a.clone();
			b[pos] = 1;
			let r = diff_ranges(&a, &b, 0x8000, &[], 8);
			let addr = 0x8000 + u32::try_from(pos).expect("pos");
			assert_eq!(r.first_address, Some(addr), "pos {pos}");
			assert_eq!(r.mismatch_bytes, 1);
			assert_eq!(r.runs, vec![(addr, 1)]);
			assert!(!r.runs_truncated);
		}
	}

	#[test]
	fn adjacent_differences_form_one_run_and_gaps_split_runs() {
		let a = vec![0_u8; 32];
		let mut b = a.clone();
		for i in [2, 3, 4, 10, 20, 21] {
			b[i] = 9;
		}
		let r = diff_ranges(&a, &b, 100, &[], 8);
		assert_eq!(r.runs, vec![(102, 3), (110, 1), (120, 2)]);
		assert_eq!(r.mismatch_bytes, 6);
		assert_eq!(r.first_address, Some(102));
	}

	#[test]
	fn masked_differences_are_ignored_and_split_runs() {
		let a = vec![0_u8; 32];
		let b = vec![1_u8; 32];
		let r = diff_ranges(&a, &b, 0x100, &[m(0x104, 4)], 8);
		assert_eq!(r.runs, vec![(0x100, 4), (0x108, 24)]);
		assert_eq!(r.mismatch_bytes, 28);
		let all = diff_ranges(&a, &b, 0x100, &[m(0, 0x1000)], 8);
		assert_eq!(all, DiffResult::default());
	}

	#[test]
	fn masks_outside_overlapping_and_unsorted_are_handled() {
		let a = vec![0_u8; 16];
		let b = vec![1_u8; 16];
		let mask = [
			m(0x20, 4),
			m(0x0, 0x2),
			m(0x1, 0x2),
			m(0x2000, 8),
			m(0x3F, 0x10),
		];
		let r = diff_ranges(&a, &b, 0x10, &mask, 8);
		// Masked: 0x10..0x20 is untouched except where the masks reach; mask
		// 0x20.. and 0x3F.. lie after the range (0x10..0x20), 0x0..0x3 before.
		assert_eq!(r.mismatch_bytes, 16);
		let inside = diff_ranges(&a, &b, 0x10, &[m(0x12, 4), m(0x14, 4)], 8);
		assert_eq!(inside.runs, vec![(0x10, 2), (0x18, 8)]);
	}

	#[test]
	fn runs_are_capped_but_counting_continues() {
		let a = vec![0_u8; 100];
		let mut b = a.clone();
		for i in (0..100).step_by(2) {
			b[i] = 1;
		}
		let r = diff_ranges(&a, &b, 0, &[], 5);
		assert_eq!(r.runs.len(), 5);
		assert!(r.runs_truncated);
		assert_eq!(r.mismatch_bytes, 50);
		assert_eq!(r.runs_omitted, 45);
		let none = diff_ranges(&a, &b, 0, &[], 0);
		assert_eq!(none.runs.len(), 0);
		assert!(none.runs_truncated);
		assert_eq!(none.runs_omitted, 50);
		assert_eq!(none.first_address, Some(0));
		let exact = diff_ranges(&a, &b, 0, &[], 50);
		assert_eq!(exact.runs.len(), 50);
		assert!(!exact.runs_truncated);
		assert_eq!(exact.runs_omitted, 0);
	}

	#[test]
	fn unequal_lengths_count_the_tail_as_different() {
		let a = [1_u8, 2, 3, 4];
		let b = [1_u8, 2];
		let r = diff_ranges(&a, &b, 0x40, &[], 4);
		assert_eq!(r.runs, vec![(0x42, 2)]);
		assert_eq!(r.mismatch_bytes, 2);
		let masked = diff_ranges(&a, &b, 0x40, &[m(0x42, 1)], 4);
		assert_eq!(masked.runs, vec![(0x43, 1)]);
	}

	#[test]
	fn sixteen_mebibytes_all_different_is_bounded_and_fast() {
		let len = 16 * 1024 * 1024;
		let a = vec![0_u8; len];
		let b = vec![1_u8; len];
		let start = Instant::now();
		let r = diff_ranges(&a, &b, 0, &[], 16);
		assert!(start.elapsed() < Duration::from_secs(2), "too slow");
		assert_eq!(r.mismatch_bytes, len as u64);
		assert_eq!(r.runs, vec![(0, u32::try_from(len).expect("len"))]);
		let alt: Vec<u8> = (0..len).map(|i| u8::from(i % 2 == 0)).collect();
		let r = diff_ranges(&a, &alt, 0, &[], 16);
		assert_eq!(r.runs.len(), 16);
		assert!(r.runs_truncated);
	}
}
