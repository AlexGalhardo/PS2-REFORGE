//! Boot executable analysis: ELF header reading with bounds checking.

mod elf;

pub use elf::{EM_MIPS, ElfError, ElfHeader};
