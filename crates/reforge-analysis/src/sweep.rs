use std::sync::atomic::{AtomicBool, Ordering};

use crate::classify::{InstructionClass, classify_word};
use crate::elf::ElfInfo;
use crate::error::ElfError;
use crate::limits::AnalysisLimits;
use crate::syscall::{StubCollector, StubDetector, SyscallStubs};

/// Bytes swept between cancellation checks.
const CANCEL_CHECK_BYTES: usize = 64 * 1024;
const RA: u32 = 31;

/// A run of executable file bytes, aligned inward to whole words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutableRange {
	/// Address of the first word.
	pub vaddr: u32,
	/// File offset of the first word.
	pub file_offset: u32,
	/// Length in bytes, a multiple of four.
	pub len: u32,
}

/// Executable ranges of `elf`: loadable segments with the execute flag,
/// limited to the bytes present in the file and aligned inward to words
/// (by address).
#[must_use]
pub fn executable_ranges(elf: &ElfInfo) -> Vec<ExecutableRange> {
	elf.segments
		.iter()
		.filter(|s| s.is_executable())
		.filter_map(|s| {
			let skip = s.vaddr.wrapping_neg() & 3;
			let usable = s.file_size.checked_sub(skip)? & !3;
			if usable == 0 {
				return None;
			}
			Some(ExecutableRange {
				vaddr: s.vaddr.checked_add(skip)?,
				file_offset: s.file_offset.checked_add(skip)?,
				len: usable,
			})
		})
		.collect()
}

/// Instruction-class statistics from a linear sweep.
///
/// A linear sweep also counts data and unreachable code, so these are
/// indicators, not exact instruction counts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InstructionStats {
	/// Words classified.
	pub words_swept: u64,
	/// Words per class, indexed by [`InstructionClass::index`].
	pub by_class: [u64; 22],
	/// `jal` words.
	pub jump_link_words: u64,
	/// Distinct `jal` targets that fall inside an executable range.
	pub distinct_call_targets: u64,
	/// `jr $ra` words.
	pub return_jumps: u64,
	/// `jr` words through a register other than `$ra`.
	pub other_register_jumps: u64,
	/// `jalr` words.
	pub register_link_jumps: u64,
	/// `syscall` words.
	pub syscall_words: u64,
}

impl InstructionStats {
	/// Words classified as `class`.
	#[must_use]
	pub fn count(&self, class: InstructionClass) -> u64 {
		self.by_class.get(class.index()).copied().unwrap_or(0)
	}

	/// Share of words classified `Unknown`, 0.0 when nothing was swept.
	#[must_use]
	#[expect(
		clippy::cast_precision_loss,
		reason = "statistic; counts stay below 2^52"
	)]
	pub fn unknown_share(&self) -> f64 {
		if self.words_swept == 0 {
			0.0
		} else {
			self.count(InstructionClass::Unknown) as f64 / self.words_swept as f64
		}
	}
}

/// Result of [`sweep_executable_ranges`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SweepResult {
	/// Class counts and call/return evidence.
	pub stats: InstructionStats,
	/// Kernel-call stubs.
	pub stubs: SyscallStubs,
	/// Names of limits that truncated a listing.
	pub limits_hit: Vec<&'static str>,
}

/// Distinct word-aligned call targets inside the executable ranges, as one bit
/// per executable word: memory is the executable bytes divided by 32, however
/// many `jal` words there are. Targets outside every range are ignored.
struct TargetSet {
	/// `(vaddr, words, first bit)` sorted by address.
	spans: Vec<(u32, u32, usize)>,
	bits: Vec<u64>,
}

impl TargetSet {
	fn new(ranges: &[ExecutableRange]) -> Self {
		let mut spans = Vec::with_capacity(ranges.len());
		let mut total = 0usize;
		for r in ranges {
			let words = r.len / 4;
			spans.push((r.vaddr, words, total));
			total = total.saturating_add(words as usize);
		}
		spans.sort_unstable();
		Self {
			spans,
			bits: vec![0; total.div_ceil(64)],
		}
	}

	fn insert(&mut self, target: u32) {
		if target & 3 != 0 {
			return;
		}
		let after = self.spans.partition_point(|s| s.0 <= target);
		let Some(&(vaddr, words, first)) = after.checked_sub(1).and_then(|i| self.spans.get(i))
		else {
			return;
		};
		let word = (target - vaddr) / 4;
		if word >= words {
			return;
		}
		let bit = first + word as usize;
		if let Some(slot) = self.bits.get_mut(bit / 64) {
			*slot |= 1 << (bit % 64);
		}
	}

	fn count(&self) -> u64 {
		self.bits.iter().map(|w| u64::from(w.count_ones())).sum()
	}

	#[cfg(test)]
	fn heap_bytes(&self) -> usize {
		self.bits.len() * 8
	}
}

fn record(stats: &mut InstructionStats, targets: &mut TargetSet, word: u32, pc: u32) {
	let class = classify_word(word);
	stats.words_swept += 1;
	if let Some(slot) = stats.by_class.get_mut(class.index()) {
		*slot += 1;
	}
	match class {
		InstructionClass::JumpLink => {
			stats.jump_link_words += 1;
			// The region bits come from the delay-slot address.
			let target = (pc.wrapping_add(4) & 0xf000_0000) | ((word & 0x03ff_ffff) << 2);
			targets.insert(target);
		}
		InstructionClass::JumpRegister => {
			if word & 0x3f == 0x09 {
				stats.register_link_jumps += 1;
			} else if (word >> 21) & 0x1f == RA {
				stats.return_jumps += 1;
			} else {
				stats.other_register_jumps += 1;
			}
		}
		InstructionClass::Syscall => stats.syscall_words += 1,
		_ => {}
	}
}

fn sweep_inner(
	bytes: &[u8],
	ranges: &[ExecutableRange],
	cancel: &AtomicBool,
	limits: &AnalysisLimits,
	checkpoint: &mut dyn FnMut(),
) -> Result<SweepResult, ElfError> {
	let mut stats = InstructionStats::default();
	let mut targets = TargetSet::new(ranges);
	let mut detector = StubDetector::default();
	let mut collector = StubCollector::new(limits.max_syscall_stubs);
	for range in ranges {
		let start = usize::try_from(range.file_offset).unwrap_or(usize::MAX);
		let len = usize::try_from(range.len).unwrap_or(usize::MAX);
		let end = start.checked_add(len).ok_or(ElfError::OutOfRange {
			offset: start,
			len,
			size: bytes.len(),
		})?;
		let data = bytes.get(start..end).ok_or(ElfError::OutOfRange {
			offset: start,
			len,
			size: bytes.len(),
		})?;
		let mut pc = range.vaddr;
		detector.reset();
		for block in data.chunks(CANCEL_CHECK_BYTES) {
			checkpoint();
			if cancel.load(Ordering::Relaxed) {
				return Err(ElfError::Cancelled);
			}
			let (words, _) = block.as_chunks::<4>();
			for w in words {
				let word = u32::from_le_bytes(*w);
				record(&mut stats, &mut targets, word, pc);
				if let Some(stub) = detector.push(word, pc) {
					collector.add(stub);
				}
				pc = pc.wrapping_add(4);
			}
		}
	}
	stats.distinct_call_targets = targets.count();
	let limits_hit = if collector.capped {
		vec!["max_syscall_stubs"]
	} else {
		Vec::new()
	};
	let stubs = collector.finish(stats.syscall_words);
	Ok(SweepResult {
		stats,
		stubs,
		limits_hit,
	})
}

/// Sweeps every executable range of `elf` word by word.
///
/// `cancel` is checked every 64 KiB. Stub listing is capped by
/// `limits.max_syscall_stubs`.
///
/// # Errors
///
/// [`ElfError::Cancelled`] when `cancel` is set; [`ElfError::OutOfRange`] when
/// `elf` does not describe `bytes` (not possible for the output of
/// `parse_elf` on the same bytes).
pub fn sweep_executable_ranges(
	bytes: &[u8],
	elf: &ElfInfo,
	limits: &AnalysisLimits,
	cancel: &AtomicBool,
) -> Result<SweepResult, ElfError> {
	sweep_inner(bytes, &executable_ranges(elf), cancel, limits, &mut || {})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::limits::AnalysisLimits;
	use crate::parse_elf;
	use crate::test_support::{ElfBuilder, PF_R, asm, words_to_bytes};
	use InstructionClass as C;

	fn run(words: &[u32]) -> InstructionStats {
		let bytes = ElfBuilder::new().exec_segment(0x0010_0000, words).build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		sweep_executable_ranges(
			&bytes,
			&elf,
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap()
		.stats
	}

	#[test]
	fn counts_known_program() {
		let base = 0x0010_0000;
		let words = [
			asm::nop(),
			asm::addiu(asm::V0, asm::ZERO, 1),
			asm::lw(asm::V0, asm::A0, 0),
			asm::sw(asm::V0, asm::A0, 4),
			asm::jal(base + 0x10),
			asm::nop(),
			asm::jal(base + 0x10),
			asm::jal(base + 0x2000),
			asm::jalr(asm::RA, asm::V0),
			asm::jr(asm::V0),
			asm::jr(asm::RA),
			asm::syscall(),
			0x7c00_0000, // opcode 0x1f: sq
			0x7400_0000, // opcode 0x1d: unknown
			asm::beq(0, 0, 1),
		];
		let s = run(&words);
		assert_eq!(s.words_swept, 15);
		assert_eq!(s.count(C::Nop), 2);
		assert_eq!(s.count(C::AluImmediate), 1);
		assert_eq!(s.count(C::Load), 1);
		assert_eq!(s.count(C::Store), 1);
		assert_eq!(s.count(C::Store128), 1);
		assert_eq!(s.count(C::Unknown), 1);
		assert_eq!(s.count(C::Branch), 1);
		assert_eq!(s.count(C::JumpRegister), 3);
		assert_eq!(s.jump_link_words, 3);
		assert_eq!(s.distinct_call_targets, 1);
		assert_eq!(s.register_link_jumps, 1);
		assert_eq!(s.other_register_jumps, 1);
		assert_eq!(s.return_jumps, 1);
		assert_eq!(s.syscall_words, 1);
		assert_eq!(s.by_class.iter().sum::<u64>(), s.words_swept);
		assert!((s.unknown_share() - 1.0 / 15.0).abs() < 1e-12);
	}

	#[test]
	fn empty_and_data_only_files_sweep_nothing() {
		let s = run(&[]);
		assert_eq!(s, InstructionStats::default());
		assert!((s.unknown_share() - 0.0).abs() < f64::EPSILON);
		let bytes = ElfBuilder::new()
			.data_segment(0x0020_0000, &[0xff; 16], 0)
			.build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let r = sweep_executable_ranges(
			&bytes,
			&elf,
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(r.stats.words_swept, 0);
	}

	#[test]
	fn call_target_region_uses_delay_slot_address() {
		let words = [asm::jal(0x0010_0008), asm::nop(), asm::nop()];
		assert_eq!(run(&words).distinct_call_targets, 1);
		// Target outside every range is not counted.
		assert_eq!(run(&[asm::jal(0x0030_0000)]).distinct_call_targets, 0);
		assert_eq!(run(&[asm::jal(0x0010_0004)]).distinct_call_targets, 0);
	}

	#[test]
	fn ranges_are_aligned_inward_to_words() {
		// Segment at an odd address with 10 bytes: skip 3 to reach 0x1004, then 4 usable.
		let bytes = ElfBuilder::new()
			.segment(
				0x0010_0001,
				words_to_bytes(&[0, 0, 0])[..10].to_vec(),
				0,
				PF_R | 1,
			)
			.build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let ranges = executable_ranges(&elf);
		assert_eq!(ranges.len(), 1);
		assert_eq!(ranges[0].vaddr, 0x0010_0004);
		assert_eq!(ranges[0].len, 4);
		assert_eq!(ranges[0].file_offset, elf.segments[0].file_offset + 3);
	}

	#[test]
	fn tiny_segments_yield_no_range() {
		for size in 0..4usize {
			let bytes = ElfBuilder::new()
				.segment(0x0010_0000, vec![0; size], 0, PF_R | 1)
				.build();
			let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
			assert!(executable_ranges(&elf).is_empty(), "size {size}");
		}
		let bytes = ElfBuilder::new()
			.segment(0x0010_0003, vec![0; 4], 0, PF_R | 1)
			.build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		assert_eq!(executable_ranges(&elf).len(), 0);
	}

	#[test]
	fn mem_only_tail_is_not_swept() {
		let bytes = ElfBuilder::new()
			.segment(0x0010_0000, words_to_bytes(&[0, 0]), 4096, PF_R | 1)
			.build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let r = sweep_executable_ranges(
			&bytes,
			&elf,
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(r.stats.words_swept, 2);
	}

	#[test]
	fn cancel_before_start_returns_cancelled() {
		let bytes = ElfBuilder::new().exec_segment(0x0010_0000, &[0; 8]).build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		assert_eq!(
			sweep_executable_ranges(
				&bytes,
				&elf,
				&AnalysisLimits::default(),
				&AtomicBool::new(true)
			),
			Err(ElfError::Cancelled)
		);
	}

	#[test]
	fn cancel_mid_sweep_is_noticed_at_the_next_64k_boundary() {
		let words = vec![asm::nop(); 100_000]; // 400 KB: 7 blocks
		let bytes = ElfBuilder::new().exec_segment(0x0010_0000, &words).build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let cancel = AtomicBool::new(false);
		let mut checkpoints = 0;
		let r = sweep_inner(
			&bytes,
			&executable_ranges(&elf),
			&cancel,
			&AnalysisLimits::default(),
			&mut || {
				checkpoints += 1;
				if checkpoints == 3 {
					cancel.store(true, Ordering::Relaxed);
				}
			},
		);
		assert_eq!(r, Err(ElfError::Cancelled));
		assert_eq!(checkpoints, 3);
	}

	#[test]
	fn elf_info_not_matching_bytes_is_an_error_not_a_panic() {
		let bytes = ElfBuilder::new().exec_segment(0x0010_0000, &[0; 8]).build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let short = bytes.get(..60).unwrap_or_default();
		assert!(matches!(
			sweep_executable_ranges(
				short,
				&elf,
				&AnalysisLimits::default(),
				&AtomicBool::new(false)
			),
			Err(ElfError::OutOfRange { .. })
		));
	}

	#[test]
	fn four_million_words_sweep_quickly() {
		let words: Vec<u32> = (0..4_000_000u32)
			.map(|i| match i % 5 {
				0 => asm::addiu(asm::V0, asm::ZERO, 1),
				1 => asm::jal(0x0010_0000 + (i % 1000) * 4),
				2 => asm::lw(asm::V0, asm::A0, 4),
				3 => asm::jr(asm::RA),
				_ => 0x7400_0000,
			})
			.collect();
		let bytes = ElfBuilder::new().exec_segment(0x0010_0000, &words).build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let t = std::time::Instant::now();
		let r = sweep_executable_ranges(
			&bytes,
			&elf,
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert!(t.elapsed().as_secs() < 10, "took {:?}", t.elapsed());
		assert_eq!(r.stats.words_swept, 4_000_000);
		assert_eq!(r.stats.distinct_call_targets, 200);
	}

	#[test]
	fn sweep_reports_stubs_histogram_and_unmatched_syscalls() {
		let words = [
			asm::addiu(asm::V1, asm::ZERO, -60),
			asm::syscall(),
			asm::jr(asm::RA),
			asm::nop(),
			asm::syscall(), // inline: no stub
			asm::addiu(asm::V1, asm::ZERO, -60),
			asm::jr(asm::RA),
			asm::syscall(),
		];
		let bytes = ElfBuilder::new().exec_segment(0x0010_0000, &words).build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let r = sweep_executable_ranges(
			&bytes,
			&elf,
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(r.stubs.count, 2);
		assert_eq!(r.stubs.items[0].address, 0x0010_0000);
		assert_eq!(r.stubs.items[1].address, 0x0010_0014);
		assert_eq!(r.stubs.histogram, [(-60, 2)]);
		assert_eq!(r.stubs.unmatched_syscall_words, 1);
		assert_eq!(r.stats.syscall_words, 3);
		assert_eq!(r.limits_hit.len(), 0);
		let tight = AnalysisLimits {
			max_syscall_stubs: 1,
			..AnalysisLimits::default()
		};
		let r = sweep_executable_ranges(&bytes, &elf, &tight, &AtomicBool::new(false)).unwrap();
		assert_eq!((r.stubs.count, r.stubs.items.len()), (2, 1));
		assert_eq!(r.limits_hit, ["max_syscall_stubs"]);
	}

	#[test]
	fn stubs_do_not_span_ranges() {
		let bytes = ElfBuilder::new()
			.exec_segment(
				0x0010_0000,
				&[asm::addiu(asm::V1, asm::ZERO, 3), asm::syscall()],
			)
			.exec_segment(0x0020_0000, &[asm::jr(asm::RA), asm::nop()])
			.build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let r = sweep_executable_ranges(
			&bytes,
			&elf,
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(r.stubs.count, 0);
		assert_eq!(r.stubs.unmatched_syscall_words, 1);
	}
}

#[cfg(test)]
mod target_set_tests {
	use super::*;
	use crate::limits::AnalysisLimits;
	use crate::parse_elf;
	use crate::test_support::{ElfBuilder, asm};

	#[test]
	fn set_memory_is_one_bit_per_executable_word() {
		let ranges = [
			ExecutableRange {
				vaddr: 0x0010_0000,
				file_offset: 0,
				len: 1 << 20,
			},
			ExecutableRange {
				vaddr: 0x0200_0000,
				file_offset: 0,
				len: 64,
			},
		];
		let mut set = TargetSet::new(&ranges);
		assert_eq!(set.heap_bytes(), ((1usize << 18) + 16).div_ceil(64) * 8);
		set.insert(0x0010_0000);
		set.insert(0x0010_0000);
		set.insert(0x0010_0004);
		set.insert(0x0010_0000 + (1 << 20) - 4);
		set.insert(0x0010_0000 + (1 << 20));
		set.insert(0x0200_003c);
		set.insert(0x0200_0040);
		set.insert(0x0010_0002);
		set.insert(0x0000_0000);
		assert_eq!(set.count(), 4);
	}

	#[test]
	fn distinct_targets_over_a_whole_range_stay_in_bounded_memory() {
		let base = 0x0010_0000u32;
		let words: Vec<u32> = (0..262_144u32).map(|i| asm::jal(base + i * 4)).collect();
		let bytes = ElfBuilder::new().exec_segment(base, &words).build();
		let elf = parse_elf(&bytes, &AnalysisLimits::default()).unwrap();
		let r = sweep_executable_ranges(
			&bytes,
			&elf,
			&AnalysisLimits::default(),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(r.stats.jump_link_words, 262_144);
		assert_eq!(r.stats.distinct_call_targets, 262_144);
	}
}
