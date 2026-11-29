//! Static analysis of a PS2 boot executable.
//!
//! [`analyze_boot_executable`] takes the bytes of an ELF32 little-endian MIPS
//! executable (and optionally IOP module files) and returns an [`Analysis`]:
//! header facts, segments, sections, per-class instruction counts, kernel-call
//! stubs, an IOP module inventory with SHA-256 fingerprints, candidate
//! vector-unit regions and the C2 evidence criteria. [`Analysis::to_json_pretty`]
//! renders the metadata-only blocks of `analysis.json`.
//!
//! The crate reads bytes and returns counts, addresses and short names. It
//! never returns code bytes, instruction words or disassembly, executes
//! nothing, bounds every table by [`AnalysisLimits`] and has no `unsafe`.
//! Hostile input produces an [`ElfError`], never a panic.
//!
//! Synthetic fixtures live behind the `test-support` feature in
//! `test_support`.

#![deny(missing_docs)]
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
	W06_NOT_EXECUTABLE_TYPE,
};

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
