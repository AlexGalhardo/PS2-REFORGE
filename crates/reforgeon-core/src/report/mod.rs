//! Compatibility report: levels C0 to C9 as evidence-backed records.
//!
//! A level is claimed only with its evidence: C1 to C3 are derived from the stored artifacts
//! (`identity.json`, `analysis.json`, `build-manifest.json`), C4 and above only from an
//! evidence record that someone else produced and `Core::attest` validated. Reports hold
//! metadata only (SDD-040 section 10).

mod attest;
mod cumulative;
mod evidence;
mod levels;
mod markdown;
mod privacy;
mod state_map;
mod types;

pub use cumulative::{LevelEvaluation, ReportInput, evaluate_levels};
pub use evidence::{
	EvidenceKind, EvidenceRead, EvidenceRecord, EvidenceStore, MAX_EVIDENCE_LINE,
	MAX_EVIDENCE_RECORDS, NewEvidence,
};
pub use levels::{AnalysisFacts, WordCountProblem};
pub(crate) use levels::{plain_word, read_word_count};
pub use markdown::render_markdown;
pub use privacy::{MAX_RUN_SUMMARIES, ReportMeta, build_report, render_json};
pub(crate) use state_map::plan_transition;
pub use types::{
	AnalysisSummary, BuildSummary, CompatReport, DiscInfo, Environment, FirstFailing, FrameTime,
	KnownIssue, LevelRecord, Method, REPORT_SCHEMA_VERSION, RunSummary,
};
