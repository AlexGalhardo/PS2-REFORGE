//! A minimal synthetic MIPS ELF, written here so that the CLI tests need no dependency on
//! `reforgeon-analysis`. Every byte comes from this file: no game data.
//!
//! Layout (ELF32, little-endian, `ET_EXEC`, machine MIPS): the 52-byte file header, one 32-byte
//! program header (a single executable `PT_LOAD`), then the code. There are no sections.
//! The code is `addiu v0, zero, 1`, `jr ra`, `nop`, so the sweep finds one function.

const HEADER: usize = 52;
const PHDR: usize = 32;
const LOAD_ADDRESS: u32 = 0x0010_0000;

/// The instruction words of the program, in execution order.
const CODE: [u32; 3] = [0x2402_0001, 0x03e0_0008, 0x0000_0000];

fn put16(out: &mut Vec<u8>, v: u16) {
	out.extend_from_slice(&v.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, v: u32) {
	out.extend_from_slice(&v.to_le_bytes());
}

/// A valid executable that analysis accepts and classifies as reaching C2.
#[expect(clippy::expect_used, reason = "test helpers fail loudly by design")]
pub fn minimal_mips_elf() -> Vec<u8> {
	let code_len = u32::try_from(CODE.len() * 4).expect("tiny code");
	let code_at = u32::try_from(HEADER + PHDR).expect("tiny header");
	let mut out = Vec::with_capacity(HEADER + PHDR + CODE.len() * 4);
	out.extend_from_slice(&[0x7f, b'E', b'L', b'F', 1, 1, 1]);
	out.resize(16, 0);
	put16(&mut out, 2);
	put16(&mut out, 8);
	put32(&mut out, 1);
	put32(&mut out, LOAD_ADDRESS);
	put32(&mut out, u32::try_from(HEADER).expect("tiny header"));
	put32(&mut out, 0);
	put32(&mut out, 0);
	put16(&mut out, u16::try_from(HEADER).expect("tiny header"));
	put16(&mut out, u16::try_from(PHDR).expect("tiny header"));
	put16(&mut out, 1);
	put16(&mut out, 40);
	put16(&mut out, 0);
	put16(&mut out, 0);
	for word in [
		1,
		code_at,
		LOAD_ADDRESS,
		LOAD_ADDRESS,
		code_len,
		code_len,
		5,
		4,
	] {
		put32(&mut out, word);
	}
	for word in CODE {
		put32(&mut out, word);
	}
	out
}
