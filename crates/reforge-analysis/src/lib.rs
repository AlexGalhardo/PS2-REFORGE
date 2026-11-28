//! Boot executable analysis: ELF header reading with bounds checking.

#![cfg_attr(not(test), deny(clippy::indexing_slicing))]

mod analysis;
mod classify;
mod elf;
mod error;
mod iop;
mod limits;
mod reader;
mod report;
mod sweep;
mod syscall;
mod vu;
mod warning;

pub use analysis::{
	Analysis, AnalysisInput, ElfSummary, Evidence, EvidenceCriteria, InputInfo,
	analyze_boot_executable,
};
pub use classify::{InstructionClass, classify_word};
pub use elf::{EM_MIPS, ElfHeader, ElfInfo, SectionInfo, SegmentInfo, parse_elf};
pub use error::ElfError;
pub use iop::{IopModuleInfo, IopSource, ModuleFile, inspect_iop_module};
pub use limits::AnalysisLimits;
pub use sweep::{
	ExecutableRange, InstructionStats, SweepResult, executable_ranges, sweep_executable_ranges,
};
pub use syscall::{SyscallStub, SyscallStubs};
pub use vu::{VuCandidate, VuConfidence, VuScan, find_vu_candidates};
pub use warning::{
	AnalysisWarning, W01_ENTRY_OUTSIDE_EXECUTABLE, W02_SEGMENT_OUTSIDE_MEMORY,
	W03_EXTENDED_SECTION_COUNT, W04_IOP_MODULE_MALFORMED, W05_DATA_IN_CODE,
};

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
