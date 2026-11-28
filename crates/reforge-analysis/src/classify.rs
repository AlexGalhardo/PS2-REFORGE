//! Instruction-class classifier for R5900 words.
//!
//! The class table is written from the public MIPS III architecture manuals
//! and the public R5900 (Emotion Engine) core instruction set description:
//! primary opcode in bits 31..26, SPECIAL function in bits 5..0, REGIMM
//! selector in bits 20..16, coprocessor format in bits 25..21, MMI function in
//! bits 5..0 and MMI sub-function in bits 10..6. It is a classifier, not a
//! decoder: no operands are extracted here.

/// Coarse class of one 32-bit instruction word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstructionClass {
	/// The all-zero word (`sll $zero, $zero, 0`).
	Nop,
	/// Arithmetic or logic with an immediate operand (including `lui`).
	AluImmediate,
	/// Arithmetic, logic, compare or conditional move between registers.
	AluRegister,
	/// Shifts and rotates, 32 and 64 bit.
	Shift,
	/// Multiply, divide, multiply-accumulate and HI/LO moves.
	MultiplyDivide,
	/// Loads of 8 to 64 bits, including `lwc1`.
	Load,
	/// Stores of 8 to 64 bits, including `swc1`.
	Store,
	/// 128-bit load (`lq`, `lqc2`).
	Load128,
	/// 128-bit store (`sq`, `sqc2`).
	Store128,
	/// Conditional branch (including link forms and coprocessor condition branches).
	Branch,
	/// Branch-likely form of a conditional branch.
	BranchLikely,
	/// `j`.
	Jump,
	/// `jal`.
	JumpLink,
	/// `jr` and `jalr`.
	JumpRegister,
	/// `syscall`.
	Syscall,
	/// `break` and the conditional trap instructions.
	Break,
	/// System control coprocessor (COP0) moves and TLB/exception operations.
	Cop0,
	/// Floating-point coprocessor (COP1) moves and operations.
	Cop1Fpu,
	/// Vector unit 0 macro-mode coprocessor (COP2) moves and operations.
	Cop2Vu0Macro,
	/// R5900 multimedia instructions (primary opcode 0x1C).
	Mmi,
	/// `cache`, `pref` and `sync`.
	CacheSyncPrefetch,
	/// Not recognised as an R5900 instruction.
	Unknown,
}

impl InstructionClass {
	/// Every class in declaration order.
	pub const ALL: [InstructionClass; 22] = [
		Self::Nop,
		Self::AluImmediate,
		Self::AluRegister,
		Self::Shift,
		Self::MultiplyDivide,
		Self::Load,
		Self::Store,
		Self::Load128,
		Self::Store128,
		Self::Branch,
		Self::BranchLikely,
		Self::Jump,
		Self::JumpLink,
		Self::JumpRegister,
		Self::Syscall,
		Self::Break,
		Self::Cop0,
		Self::Cop1Fpu,
		Self::Cop2Vu0Macro,
		Self::Mmi,
		Self::CacheSyncPrefetch,
		Self::Unknown,
	];

	/// Stable `snake_case` name used in reports.
	#[must_use]
	pub fn name(self) -> &'static str {
		match self {
			Self::Nop => "nop",
			Self::AluImmediate => "alu_immediate",
			Self::AluRegister => "alu_register",
			Self::Shift => "shift",
			Self::MultiplyDivide => "multiply_divide",
			Self::Load => "load",
			Self::Store => "store",
			Self::Load128 => "load128",
			Self::Store128 => "store128",
			Self::Branch => "branch",
			Self::BranchLikely => "branch_likely",
			Self::Jump => "jump",
			Self::JumpLink => "jump_link",
			Self::JumpRegister => "jump_register",
			Self::Syscall => "syscall",
			Self::Break => "break",
			Self::Cop0 => "cop0",
			Self::Cop1Fpu => "cop1_fpu",
			Self::Cop2Vu0Macro => "cop2_vu0_macro",
			Self::Mmi => "mmi",
			Self::CacheSyncPrefetch => "cache_sync_prefetch",
			Self::Unknown => "unknown",
		}
	}

	/// Position in [`InstructionClass::ALL`].
	#[must_use]
	pub fn index(self) -> usize {
		self as usize
	}
}

fn special(word: u32) -> InstructionClass {
	use InstructionClass as C;
	match word & 0x3f {
		0x00 if word == 0 => C::Nop,
		// sll srl sra sllv srlv srav, dsllv dsrlv dsrav, dsll dsrl dsra dsll32 dsrl32 dsra32
		0x00 | 0x02 | 0x03 | 0x04 | 0x06 | 0x07 | 0x14 | 0x16 | 0x17 | 0x38 | 0x3a | 0x3b
		| 0x3c | 0x3e | 0x3f => C::Shift,
		// jr jalr
		0x08 | 0x09 => C::JumpRegister,
		0x0c => C::Syscall,
		// sync
		0x0f => C::CacheSyncPrefetch,
		// mfhi mthi mflo mtlo, mult multu div divu
		0x10..=0x13 | 0x18..=0x1b => C::MultiplyDivide,
		// movz movn; add addu sub subu and or xor nor, mfsa mtsa, slt sltu dadd daddu dsub dsubu
		0x0a | 0x0b | 0x20..=0x2f => C::AluRegister,
		// break; tge tgeu tlt tltu teq tne
		0x0d | 0x30..=0x34 | 0x36 => C::Break,
		_ => C::Unknown,
	}
}

fn regimm(word: u32) -> InstructionClass {
	use InstructionClass as C;
	match (word >> 16) & 0x1f {
		// bltz bgez, bltzal bgezal
		0x00 | 0x01 | 0x10 | 0x11 => C::Branch,
		// bltzl bgezl, bltzall bgezall
		0x02 | 0x03 | 0x12 | 0x13 => C::BranchLikely,
		// tgei tgeiu tlti tltiu teqi tnei
		0x08..=0x0c | 0x0e => C::Break,
		// mtsab mtsah
		0x18 | 0x19 => C::AluImmediate,
		_ => C::Unknown,
	}
}

fn condition_branch(word: u32) -> InstructionClass {
	use InstructionClass as C;
	// BCzF, BCzT, BCzFL, BCzTL
	match (word >> 16) & 0x1f {
		0..=1 => C::Branch,
		2..=3 => C::BranchLikely,
		_ => C::Unknown,
	}
}

fn cop0(word: u32) -> InstructionClass {
	use InstructionClass as C;
	match (word >> 21) & 0x1f {
		// mfc0 mtc0
		0x00 | 0x04 => C::Cop0,
		0x08 => condition_branch(word),
		// CO: tlbr tlbwi tlbwr tlbp eret ei di
		0x10..=0x1f => match word & 0x3f {
			0x01 | 0x02 | 0x06 | 0x08 | 0x18 | 0x38 | 0x39 => C::Cop0,
			_ => C::Unknown,
		},
		_ => C::Unknown,
	}
}

fn cop1(word: u32) -> InstructionClass {
	use InstructionClass as C;
	match (word >> 21) & 0x1f {
		// mfc1 cfc1 mtc1 ctc1
		0x00 | 0x02 | 0x04 | 0x06 => C::Cop1Fpu,
		0x08 => condition_branch(word),
		// S format: add sub mul div sqrt abs mov neg rsqrt adda suba mula madd msub madda
		// msuba cvt.w max min c.f c.eq c.lt c.le
		0x10 => match word & 0x3f {
			0x00..=0x07
			| 0x16
			| 0x18..=0x1a
			| 0x1c..=0x1f
			| 0x24
			| 0x28
			| 0x29
			| 0x30
			| 0x32
			| 0x34
			| 0x36 => C::Cop1Fpu,
			_ => C::Unknown,
		},
		// W format: cvt.s
		0x14 if word & 0x3f == 0x20 => C::Cop1Fpu,
		_ => C::Unknown,
	}
}

fn cop2(word: u32) -> InstructionClass {
	use InstructionClass as C;
	match (word >> 21) & 0x1f {
		0x08 => condition_branch(word),
		// qmfc2 cfc2 qmtc2 ctc2; CO bit set: VU0 macro-mode instructions
		0x01 | 0x02 | 0x05 | 0x06 | 0x10..=0x1f => C::Cop2Vu0Macro,
		_ => C::Unknown,
	}
}

fn mmi(word: u32) -> InstructionClass {
	use InstructionClass as C;
	let sub = (word >> 6) & 0x1f;
	let known = match word & 0x3f {
		// madd maddu plzcw mfhi1 mthi1 mflo1 mtlo1 mult1 multu1 div1 divu1 madd1 maddu1
		// pmfhl pmthl psllh psrlh psrah psllw psrlw psraw
		0x00
		| 0x01
		| 0x04
		| 0x10..=0x13
		| 0x18..=0x1b
		| 0x20
		| 0x21
		| 0x30
		| 0x31
		| 0x34
		| 0x36
		| 0x37
		| 0x3c
		| 0x3e
		| 0x3f => true,
		// MMI0
		0x08 => matches!(sub, 0x00..=0x0a | 0x10..=0x1b | 0x1e | 0x1f),
		// MMI2
		0x09 => matches!(
			sub,
			0x00 | 0x02 | 0x03 | 0x04 | 0x08..=0x0a | 0x0c..=0x0e | 0x10..=0x15 | 0x1a..=0x1f
		),
		// MMI1
		0x28 => matches!(
			sub,
			0x01..=0x07 | 0x0a | 0x10..=0x12 | 0x14..=0x16 | 0x18..=0x1b
		),
		// MMI3
		0x29 => matches!(
			sub,
			0x00 | 0x03 | 0x08 | 0x09 | 0x0a | 0x0c..=0x0e | 0x12 | 0x13 | 0x1a | 0x1b | 0x1e
		),
		_ => false,
	};
	if known { C::Mmi } else { C::Unknown }
}

/// Classifies one instruction word.
///
/// Total over all `u32` values; words that are not R5900 instructions map to
/// [`InstructionClass::Unknown`].
#[must_use]
pub fn classify_word(word: u32) -> InstructionClass {
	use InstructionClass as C;
	match word >> 26 {
		0x00 => special(word),
		0x01 => regimm(word),
		0x02 => C::Jump,
		0x03 => C::JumpLink,
		// beq bne blez bgtz
		0x04..=0x07 => C::Branch,
		// addi addiu slti sltiu andi ori xori lui; daddi daddiu
		0x08..=0x0f | 0x18 | 0x19 => C::AluImmediate,
		0x10 => cop0(word),
		0x11 => cop1(word),
		0x12 => cop2(word),
		// beql bnel blezl bgtzl
		0x14..=0x17 => C::BranchLikely,
		// ldl ldr; lb lh lwl lw lbu lhu lwr lwu; lwc1; ld
		0x1a | 0x1b | 0x20..=0x27 | 0x31 | 0x37 => C::Load,
		0x1c => mmi(word),
		// lq; lqc2
		0x1e | 0x36 => C::Load128,
		// sq; sqc2
		0x1f | 0x3e => C::Store128,
		// sb sh swl sw sdl sdr swr; swc1; sd
		0x28..=0x2e | 0x39 | 0x3f => C::Store,
		// cache; pref
		0x2f | 0x33 => C::CacheSyncPrefetch,
		_ => C::Unknown,
	}
}

#[cfg(test)]
mod tests {
	use super::InstructionClass as C;
	use super::*;

	/// Builds a word from fields.
	fn w(op: u32, rs: u32, rt: u32, low: u32) -> u32 {
		(op << 26) | (rs << 21) | (rt << 16) | low
	}

	fn assert_table(label: &str, got: impl Fn(u32) -> C, known: &[(u32, C)], range: u32) {
		for v in 0..range {
			let expected = known
				.iter()
				.find(|(k, _)| *k == v)
				.map_or(C::Unknown, |(_, c)| *c);
			assert_eq!(got(v), expected, "{label} value {v:#x}");
		}
	}

	#[test]
	fn names_are_unique_and_index_matches_all() {
		for (i, c) in C::ALL.iter().enumerate() {
			assert_eq!(c.index(), i);
			assert_eq!(C::ALL.iter().filter(|o| o.name() == c.name()).count(), 1);
		}
	}

	// Primary opcodes, MIPS III architecture manual (opcode map) and the R5900
	// core instruction set description. Groups with sub-tables are tested below.
	#[test]
	fn every_plain_primary_opcode() {
		let known: &[(u32, C)] = &[
			(0x02, C::Jump),
			(0x03, C::JumpLink),
			(0x04, C::Branch),
			(0x05, C::Branch),
			(0x06, C::Branch),
			(0x07, C::Branch),
			(0x08, C::AluImmediate),
			(0x09, C::AluImmediate),
			(0x0a, C::AluImmediate),
			(0x0b, C::AluImmediate),
			(0x0c, C::AluImmediate),
			(0x0d, C::AluImmediate),
			(0x0e, C::AluImmediate),
			(0x0f, C::AluImmediate),
			(0x14, C::BranchLikely),
			(0x15, C::BranchLikely),
			(0x16, C::BranchLikely),
			(0x17, C::BranchLikely),
			(0x18, C::AluImmediate),
			(0x19, C::AluImmediate),
			(0x1a, C::Load),
			(0x1b, C::Load),
			(0x1e, C::Load128),
			(0x1f, C::Store128),
			(0x20, C::Load),
			(0x21, C::Load),
			(0x22, C::Load),
			(0x23, C::Load),
			(0x24, C::Load),
			(0x25, C::Load),
			(0x26, C::Load),
			(0x27, C::Load),
			(0x28, C::Store),
			(0x29, C::Store),
			(0x2a, C::Store),
			(0x2b, C::Store),
			(0x2c, C::Store),
			(0x2d, C::Store),
			(0x2e, C::Store),
			(0x2f, C::CacheSyncPrefetch),
			(0x31, C::Load),
			(0x33, C::CacheSyncPrefetch),
			(0x36, C::Load128),
			(0x37, C::Load),
			(0x39, C::Store),
			(0x3e, C::Store128),
			(0x3f, C::Store),
		];
		// Group opcodes (SPECIAL, REGIMM, COPz, MMI) have their own tests;
		// with all other fields zero or nonsense they must not panic.
		let grouped = [0x00, 0x01, 0x10, 0x11, 0x12, 0x1c];
		for op in 0..64u32 {
			if grouped.contains(&op) {
				continue;
			}
			let expected = known
				.iter()
				.find(|(k, _)| *k == op)
				.map_or(C::Unknown, |(_, c)| *c);
			assert_eq!(classify_word(w(op, 0, 0, 0)), expected, "opcode {op:#x}");
			assert_eq!(
				classify_word(w(op, 31, 31, 0xffff)),
				expected,
				"opcode {op:#x} with full fields"
			);
		}
	}

	// SPECIAL function field; MIPS III manual, table of SPECIAL opcodes.
	#[test]
	fn every_special_function() {
		let known: &[(u32, C)] = &[
			(0x00, C::Shift),
			(0x02, C::Shift),
			(0x03, C::Shift),
			(0x04, C::Shift),
			(0x06, C::Shift),
			(0x07, C::Shift),
			(0x08, C::JumpRegister),
			(0x09, C::JumpRegister),
			(0x0a, C::AluRegister),
			(0x0b, C::AluRegister),
			(0x0c, C::Syscall),
			(0x0d, C::Break),
			(0x0f, C::CacheSyncPrefetch),
			(0x10, C::MultiplyDivide),
			(0x11, C::MultiplyDivide),
			(0x12, C::MultiplyDivide),
			(0x13, C::MultiplyDivide),
			(0x14, C::Shift),
			(0x16, C::Shift),
			(0x17, C::Shift),
			(0x18, C::MultiplyDivide),
			(0x19, C::MultiplyDivide),
			(0x1a, C::MultiplyDivide),
			(0x1b, C::MultiplyDivide),
			(0x20, C::AluRegister),
			(0x21, C::AluRegister),
			(0x22, C::AluRegister),
			(0x23, C::AluRegister),
			(0x24, C::AluRegister),
			(0x25, C::AluRegister),
			(0x26, C::AluRegister),
			(0x27, C::AluRegister),
			(0x28, C::AluRegister),
			(0x29, C::AluRegister),
			(0x2a, C::AluRegister),
			(0x2b, C::AluRegister),
			(0x2c, C::AluRegister),
			(0x2d, C::AluRegister),
			(0x2e, C::AluRegister),
			(0x2f, C::AluRegister),
			(0x30, C::Break),
			(0x31, C::Break),
			(0x32, C::Break),
			(0x33, C::Break),
			(0x34, C::Break),
			(0x36, C::Break),
			(0x38, C::Shift),
			(0x3a, C::Shift),
			(0x3b, C::Shift),
			(0x3c, C::Shift),
			(0x3e, C::Shift),
			(0x3f, C::Shift),
		];
		// Use a non-zero rs so function 0 is a shift, not the all-zero nop.
		assert_table("SPECIAL", |f| classify_word(w(0, 1, 0, f)), known, 64);
	}

	#[test]
	fn nop_is_only_the_all_zero_word() {
		assert_eq!(classify_word(0), C::Nop);
		assert_eq!(classify_word(w(0, 0, 0, 1 << 6)), C::Shift); // sll $0,$0,1
		assert_eq!(classify_word(w(0, 0, 1, 0)), C::Shift);
	}

	// REGIMM rt field.
	#[test]
	fn every_regimm_selector() {
		let known: &[(u32, C)] = &[
			(0x00, C::Branch),
			(0x01, C::Branch),
			(0x02, C::BranchLikely),
			(0x03, C::BranchLikely),
			(0x08, C::Break),
			(0x09, C::Break),
			(0x0a, C::Break),
			(0x0b, C::Break),
			(0x0c, C::Break),
			(0x0e, C::Break),
			(0x10, C::Branch),
			(0x11, C::Branch),
			(0x12, C::BranchLikely),
			(0x13, C::BranchLikely),
			(0x18, C::AluImmediate),
			(0x19, C::AluImmediate),
		];
		assert_table("REGIMM", |rt| classify_word(w(1, 3, rt, 4)), known, 32);
	}

	#[test]
	fn cop0_formats_and_tlb_functions() {
		let rs_known: &[(u32, C)] = &[(0x00, C::Cop0), (0x04, C::Cop0), (0x08, C::Branch)];
		assert_table(
			"COP0 rs",
			|rs| {
				// rs 0x10..0x1f is the CO group; checked separately.
				if rs >= 0x10 {
					C::Unknown
				} else {
					classify_word(w(0x10, rs, 0, 0))
				}
			},
			rs_known,
			32,
		);
		let co: &[(u32, C)] = &[
			(0x01, C::Cop0),
			(0x02, C::Cop0),
			(0x06, C::Cop0),
			(0x08, C::Cop0),
			(0x18, C::Cop0),
			(0x38, C::Cop0),
			(0x39, C::Cop0),
		];
		assert_table("COP0 CO", |f| classify_word(w(0x10, 0x10, 0, f)), co, 64);
		assert_eq!(classify_word(w(0x10, 0x08, 2, 0)), C::BranchLikely);
	}

	#[test]
	fn cop1_formats_and_functions() {
		for rs in [0x00, 0x02, 0x04, 0x06] {
			assert_eq!(classify_word(w(0x11, rs, 1, 0)), C::Cop1Fpu, "rs {rs:#x}");
		}
		for rs in [0x01, 0x03, 0x05, 0x07, 0x09, 0x0f, 0x11, 0x15, 0x16, 0x1f] {
			assert_eq!(classify_word(w(0x11, rs, 1, 0)), C::Unknown, "rs {rs:#x}");
		}
		let s: &[(u32, C)] = &[
			(0x00, C::Cop1Fpu),
			(0x01, C::Cop1Fpu),
			(0x02, C::Cop1Fpu),
			(0x03, C::Cop1Fpu),
			(0x04, C::Cop1Fpu),
			(0x05, C::Cop1Fpu),
			(0x06, C::Cop1Fpu),
			(0x07, C::Cop1Fpu),
			(0x16, C::Cop1Fpu),
			(0x18, C::Cop1Fpu),
			(0x19, C::Cop1Fpu),
			(0x1a, C::Cop1Fpu),
			(0x1c, C::Cop1Fpu),
			(0x1d, C::Cop1Fpu),
			(0x1e, C::Cop1Fpu),
			(0x1f, C::Cop1Fpu),
			(0x24, C::Cop1Fpu),
			(0x28, C::Cop1Fpu),
			(0x29, C::Cop1Fpu),
			(0x30, C::Cop1Fpu),
			(0x32, C::Cop1Fpu),
			(0x34, C::Cop1Fpu),
			(0x36, C::Cop1Fpu),
		];
		assert_table("COP1 S", |f| classify_word(w(0x11, 0x10, 0, f)), s, 64);
		let wfmt: &[(u32, C)] = &[(0x20, C::Cop1Fpu)];
		assert_table("COP1 W", |f| classify_word(w(0x11, 0x14, 0, f)), wfmt, 64);
		// BC1F BC1T BC1FL BC1TL
		let bc: &[(u32, C)] = &[
			(0, C::Branch),
			(1, C::Branch),
			(2, C::BranchLikely),
			(3, C::BranchLikely),
		];
		assert_table("BC1", |rt| classify_word(w(0x11, 0x08, rt, 0)), bc, 32);
	}

	#[test]
	fn cop2_formats() {
		let rs: &[(u32, C)] = &[
			(0x01, C::Cop2Vu0Macro),
			(0x02, C::Cop2Vu0Macro),
			(0x05, C::Cop2Vu0Macro),
			(0x06, C::Cop2Vu0Macro),
			(0x08, C::Branch),
		];
		assert_table(
			"COP2 rs",
			|v| {
				if v >= 0x10 {
					C::Unknown
				} else {
					classify_word(w(0x12, v, 0, 0))
				}
			},
			rs,
			32,
		);
		for f in 0..64 {
			assert_eq!(classify_word(w(0x12, 0x10, 0, f)), C::Cop2Vu0Macro);
			assert_eq!(classify_word(w(0x12, 0x1f, 31, f)), C::Cop2Vu0Macro);
		}
		let bc: &[(u32, C)] = &[
			(0, C::Branch),
			(1, C::Branch),
			(2, C::BranchLikely),
			(3, C::BranchLikely),
		];
		assert_table("BC2", |rt| classify_word(w(0x12, 0x08, rt, 0)), bc, 32);
	}

	// R5900 MMI top-level function field (primary opcode 0x1C).
	#[test]
	fn every_mmi_function_and_subfunction() {
		let top: &[u32] = &[
			0x00, 0x01, 0x04, 0x10, 0x11, 0x12, 0x13, 0x18, 0x19, 0x1a, 0x1b, 0x20, 0x21, 0x30,
			0x31, 0x34, 0x36, 0x37, 0x3c, 0x3e, 0x3f,
		];
		for f in 0..64u32 {
			if [0x08, 0x09, 0x28, 0x29].contains(&f) {
				continue;
			}
			let expected = if top.contains(&f) { C::Mmi } else { C::Unknown };
			assert_eq!(classify_word(w(0x1c, 1, 2, f)), expected, "MMI {f:#x}");
		}
		let mmi0: &[u32] = &[
			0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x10, 0x11, 0x12,
			0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1e, 0x1f,
		];
		let mmi1: &[u32] = &[
			0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0a, 0x10, 0x11, 0x12, 0x14, 0x15, 0x16,
			0x18, 0x19, 0x1a, 0x1b,
		];
		let mmi2: &[u32] = &[
			0x00, 0x02, 0x03, 0x04, 0x08, 0x09, 0x0a, 0x0c, 0x0d, 0x0e, 0x10, 0x11, 0x12, 0x13,
			0x14, 0x15, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
		];
		let mmi3: &[u32] = &[
			0x00, 0x03, 0x08, 0x09, 0x0a, 0x0c, 0x0d, 0x0e, 0x12, 0x13, 0x1a, 0x1b, 0x1e,
		];
		for (f, set) in [(0x08, mmi0), (0x09, mmi2), (0x28, mmi1), (0x29, mmi3)] {
			for sub in 0..32u32 {
				let expected = if set.contains(&sub) {
					C::Mmi
				} else {
					C::Unknown
				};
				assert_eq!(
					classify_word(w(0x1c, 1, 2, (sub << 6) | f)),
					expected,
					"MMI function {f:#x} sub {sub:#x}"
				);
			}
		}
	}

	#[test]
	fn well_known_encodings() {
		assert_eq!(classify_word(0x03e0_0008), C::JumpRegister); // jr $ra
		assert_eq!(classify_word(0x0000_000c), C::Syscall);
		assert_eq!(classify_word(0x2403_ffc4), C::AluImmediate); // addiu $v1,$zero,-60
		assert_eq!(classify_word(0x0c04_0002), C::JumpLink);
		assert_eq!(classify_word(0x8fa2_0010), C::Load); // lw $v0,16($sp)
		assert_eq!(classify_word(0x7000_0000), C::Mmi); // madd
		assert_eq!(classify_word(0xffff_ffff), C::Store); // sd
		assert_eq!(classify_word(0x4a00_0000), C::Cop2Vu0Macro);
	}

	#[test]
	fn total_on_a_spread_of_words() {
		let mut x = 0x1234_5678u32;
		for _ in 0..100_000 {
			x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
			let _ = classify_word(x);
		}
		let _ = classify_word(u32::MAX);
		let _ = classify_word(0);
	}
}
