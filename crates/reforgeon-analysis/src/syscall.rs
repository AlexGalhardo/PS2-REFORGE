//! Kernel-call stub detection.
//!
//! A stub loads the call number into `$v1` with a single `addiu`, `addi`,
//! `daddiu`, `daddi` or `ori` from `$zero`, executes `syscall`, and returns
//! through `$ra`. Two shapes are recognised, each as three adjacent words (the
//! delay-slot word after the return is not inspected):
//!
//! 1. `load; syscall; jr $ra`
//! 2. `load; jr $ra; syscall` (the `syscall` sits in the delay slot)
//!
//! Anything between the words, including a branch, defeats the match.

use std::collections::BTreeMap;

use crate::classify::{InstructionClass, classify_word};

const OP_ADDI: u32 = 0x08;
const OP_ADDIU: u32 = 0x09;
const OP_ORI: u32 = 0x0d;
const OP_DADDI: u32 = 0x18;
const OP_DADDIU: u32 = 0x19;
const REG_V1: u32 = 3;
const JR_RA: u32 = 0x03e0_0008;

/// One detected stub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyscallStub {
	/// Address of the number-loading word.
	pub address: u32,
	/// Call number: `addiu`, `addi`, `daddiu` and `daddi` sign-extended, `ori` zero-extended.
	pub number: i32,
}

/// Detected stubs and call-number histogram.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SyscallStubs {
	/// Stubs found, including those beyond the listing cap.
	pub count: u64,
	/// Listed stubs sorted by address, at most `max_syscall_stubs`.
	pub items: Vec<SyscallStub>,
	/// `(number, stubs)` sorted by number, over all stubs found.
	pub histogram: Vec<(i32, u64)>,
	/// `syscall` words that belong to no stub (inline calls).
	pub unmatched_syscall_words: u64,
}

fn load_number(word: u32) -> Option<i32> {
	let op = word >> 26;
	let rs = (word >> 21) & 0x1f;
	let rt = (word >> 16) & 0x1f;
	if rs != 0 || rt != REG_V1 {
		return None;
	}
	let imm = u16::try_from(word & 0xffff).unwrap_or(0);
	match op {
		// `addi` and `daddi` from `$zero` with a 16-bit immediate cannot
		// overflow, so they load the same value as `addiu` and `daddiu`; the
		// 64-bit forms sign-extend to a value that fits `i32` for any immediate.
		OP_ADDI | OP_ADDIU | OP_DADDI | OP_DADDIU => Some(i32::from(imm.cast_signed())),
		OP_ORI => Some(i32::from(imm)),
		_ => None,
	}
}

fn is_syscall(word: u32) -> bool {
	classify_word(word) == InstructionClass::Syscall
}

/// Streaming detector over consecutive words of one range.
#[derive(Debug, Default)]
pub(crate) struct StubDetector {
	prev2: Option<u32>,
	prev1: Option<u32>,
}

impl StubDetector {
	/// Forgets history; call at the start of each range.
	pub(crate) fn reset(&mut self) {
		*self = Self::default();
	}

	/// Feeds the word at `address`; returns a stub completed by this word.
	pub(crate) fn push(&mut self, word: u32, address: u32) -> Option<SyscallStub> {
		let found = match (self.prev2, self.prev1) {
			(Some(load), Some(mid)) => {
				let shape1 = is_syscall(mid) && word == JR_RA;
				let shape2 = mid == JR_RA && is_syscall(word);
				if shape1 || shape2 {
					load_number(load).map(|number| SyscallStub {
						address: address.wrapping_sub(8),
						number,
					})
				} else {
					None
				}
			}
			_ => None,
		};
		self.prev2 = self.prev1;
		self.prev1 = Some(word);
		found
	}
}

/// Accumulates stubs under a listing cap.
#[derive(Debug)]
pub(crate) struct StubCollector {
	cap: usize,
	count: u64,
	items: Vec<SyscallStub>,
	histogram: BTreeMap<i32, u64>,
	pub(crate) capped: bool,
}

impl StubCollector {
	pub(crate) fn new(cap: u32) -> Self {
		Self {
			cap: usize::try_from(cap).unwrap_or(usize::MAX),
			count: 0,
			items: Vec::new(),
			histogram: BTreeMap::new(),
			capped: false,
		}
	}

	pub(crate) fn add(&mut self, stub: SyscallStub) {
		self.count += 1;
		*self.histogram.entry(stub.number).or_insert(0) += 1;
		if self.items.len() < self.cap {
			self.items.push(stub);
		} else {
			self.capped = true;
		}
	}

	pub(crate) fn finish(mut self, syscall_words: u64) -> SyscallStubs {
		self.items.sort_by_key(|s| (s.address, s.number));
		SyscallStubs {
			count: self.count,
			items: self.items,
			histogram: self.histogram.into_iter().collect(),
			unmatched_syscall_words: syscall_words.saturating_sub(self.count),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_support::asm::{self, RA, V0, V1, ZERO};

	fn detect(words: &[u32]) -> (Vec<SyscallStub>, u64) {
		let mut d = StubDetector::default();
		let mut found = Vec::new();
		let mut syscalls = 0;
		for (i, &w) in words.iter().enumerate() {
			if is_syscall(w) {
				syscalls += 1;
			}
			let addr = 0x1000 + u32::try_from(i).unwrap() * 4;
			if let Some(s) = d.push(w, addr) {
				found.push(s);
			}
		}
		(found, syscalls)
	}

	fn li(n: i16) -> u32 {
		asm::addiu(V1, ZERO, n)
	}

	#[test]
	fn addi_from_zero_loads_the_call_number() {
		let addi = |n: i16| (0x08 << 26) | (V1 << 16) | u32::from(n.cast_unsigned());
		let (f, _) = detect(&[addi(0x3c), asm::syscall(), asm::jr(RA), asm::nop()]);
		assert_eq!(
			f,
			[SyscallStub {
				address: 0x1000,
				number: 0x3c
			}]
		);
		let (f, _) = detect(&[addi(-2), asm::jr(RA), asm::syscall()]);
		assert_eq!(f.first().map(|s| s.number), Some(-2));
		// A non-zero base is not a constant load.
		let based = (0x08 << 26) | (5 << 21) | (V1 << 16) | 1;
		assert_eq!(detect(&[based, asm::syscall(), asm::jr(RA)]).0.len(), 0);
	}

	#[test]
	fn daddi_and_daddiu_from_zero_load_the_call_number() {
		for op in [0x18u32, 0x19] {
			let load = |n: i16| (op << 26) | (V1 << 16) | u32::from(n.cast_unsigned());
			let (f, _) = detect(&[load(0x3c), asm::syscall(), asm::jr(RA)]);
			assert_eq!(f.first().map(|s| s.number), Some(0x3c), "op {op:#x}");
			let (f, _) = detect(&[load(-2), asm::jr(RA), asm::syscall()]);
			assert_eq!(f.first().map(|s| s.number), Some(-2), "op {op:#x}");
			let (f, _) = detect(&[load(i16::MIN), asm::syscall(), asm::jr(RA)]);
			assert_eq!(f.first().map(|s| s.number), Some(-0x8000), "op {op:#x}");
			let based = (op << 26) | (5 << 21) | (V1 << 16) | 1;
			assert_eq!(detect(&[based, asm::syscall(), asm::jr(RA)]).0.len(), 0);
			let other = (op << 26) | (V0 << 16) | 1;
			assert_eq!(detect(&[other, asm::syscall(), asm::jr(RA)]).0.len(), 0);
		}
	}

	#[test]
	fn shape_one_with_delay_slot_nop() {
		let (f, _) = detect(&[li(0x3c), asm::syscall(), asm::jr(RA), asm::nop()]);
		assert_eq!(
			f,
			[SyscallStub {
				address: 0x1000,
				number: 0x3c
			}]
		);
	}

	#[test]
	fn shape_two_syscall_in_delay_slot() {
		let (f, _) = detect(&[asm::nop(), li(7), asm::jr(RA), asm::syscall()]);
		assert_eq!(f.len(), 1);
		assert_eq!((f[0].address, f[0].number), (0x1004, 7));
	}

	#[test]
	fn negative_and_zero_extended_numbers() {
		let (f, _) = detect(&[li(-60), asm::syscall(), asm::jr(RA)]);
		assert_eq!(f[0].number, -60);
		let ori = asm::ori(V1, ZERO, 0xfff0);
		let (f, _) = detect(&[ori, asm::syscall(), asm::jr(RA)]);
		assert_eq!(f[0].number, 0xfff0);
		let (f, _) = detect(&[li(0), asm::syscall(), asm::jr(RA)]);
		assert_eq!(f[0].number, 0);
	}

	#[test]
	fn intervening_branch_or_other_word_rejects() {
		let (f, s) = detect(&[li(1), asm::beq(ZERO, ZERO, 2), asm::syscall(), asm::jr(RA)]);
		assert_eq!((f.len(), s), (0, 1));
		let (f, _) = detect(&[li(1), asm::nop(), asm::syscall(), asm::jr(RA)]);
		assert_eq!(f.len(), 0);
		let (f, _) = detect(&[li(1), asm::syscall(), asm::nop(), asm::jr(RA)]);
		assert_eq!(f.len(), 0);
	}

	#[test]
	fn wrong_register_or_base_or_return_rejects() {
		let other_reg = asm::addiu(V0, ZERO, 5);
		assert_eq!(detect(&[other_reg, asm::syscall(), asm::jr(RA)]).0.len(), 0);
		let other_base = asm::addiu(V1, V0, 5);
		assert_eq!(
			detect(&[other_base, asm::syscall(), asm::jr(RA)]).0.len(),
			0
		);
		assert_eq!(detect(&[li(5), asm::syscall(), asm::jr(V0)]).0.len(), 0);
		assert_eq!(
			detect(&[li(5), asm::syscall(), asm::jalr(RA, V0)]).0.len(),
			0
		);
		let lw = asm::lw(V1, ZERO, 5);
		assert_eq!(detect(&[lw, asm::syscall(), asm::jr(RA)]).0.len(), 0);
	}

	#[test]
	fn overlapping_windows_both_match() {
		// The second stub's load sits in the first stub's delay slot.
		let (f, _) = detect(&[
			li(1),
			asm::syscall(),
			asm::jr(RA),
			li(2),
			asm::syscall(),
			asm::jr(RA),
			asm::nop(),
		]);
		let nums: Vec<_> = f.iter().map(|s| s.number).collect();
		assert_eq!(nums, [1, 2]);
	}

	#[test]
	fn history_resets_between_ranges() {
		let mut d = StubDetector::default();
		assert!(d.push(li(1), 0).is_none());
		assert!(d.push(asm::syscall(), 4).is_none());
		d.reset();
		assert!(d.push(asm::jr(RA), 0x100).is_none());
	}

	#[test]
	fn truncated_window_matches_nothing() {
		assert_eq!(detect(&[li(1), asm::syscall()]).0.len(), 0);
		assert_eq!(detect(&[]).0.len(), 0);
	}

	#[test]
	fn collector_histogram_cap_and_unmatched() {
		let mut c = StubCollector::new(2);
		for (a, n) in [(0x30, 5), (0x10, 5), (0x20, -1)] {
			c.add(SyscallStub {
				address: a,
				number: n,
			});
		}
		assert!(c.capped);
		let out = c.finish(7);
		assert_eq!(out.count, 3);
		assert_eq!(out.items.len(), 2);
		assert!(out.items.windows(2).all(|w| w[0].address < w[1].address));
		assert_eq!(out.histogram, [(-1, 1), (5, 2)]);
		assert_eq!(out.unmatched_syscall_words, 4);
	}
}
