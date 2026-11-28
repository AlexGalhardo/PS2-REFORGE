//! Boot executable analysis: ELF header reading with bounds checking.

#![cfg_attr(not(test), deny(clippy::indexing_slicing))]

mod elf;
mod error;
mod limits;
mod reader;

pub use elf::{EM_MIPS, ElfHeader};
pub use error::ElfError;
pub use limits::AnalysisLimits;

#[cfg(feature = "test-support")]
pub mod test_support;
