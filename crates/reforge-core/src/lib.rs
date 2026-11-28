//! Application logic shared by the command-line and graphical front ends.

mod adapters;
mod analyze;
mod atomic;
mod build;
mod bus;
mod compat;
mod core;
mod core_report;
mod core_scan;
mod doctor;
mod engine_service;
mod error;
mod events;
mod identify;
mod ids;
mod layout;
mod library;
mod locks;
mod process;
mod records;
mod recovery;
mod report;
mod run;
mod scan;
mod scheduler;
mod schema;
mod settings;
mod state;
mod table;
mod time;

pub use adapters::{from_disc, from_elf, from_engine};
pub use analyze::GameRef;
pub use atomic::{
	FileOps, RealFileOps, STALE_TEMP_AGE, cleanup_stale_temps, write_atomic, write_atomic_with,
};
pub use build::{BuildManifest, ManifestEngine, ManifestStage};
pub use bus::{DEFAULT_BLOCK_TIMEOUT, DEFAULT_CAPACITY, EventBus, PROGRESS_INTERVAL, Subscription};
pub use compat::{CompatLevel, CompatLevelError};
pub use core::{Core, CoreDeps, CoreOptions, OpenReport};
pub use core_report::{ReportPaths, ReportSummary};
pub use core_scan::ScanLimits;
pub use doctor::{CheckStatus, DoctorCheck, DoctorReport};
pub use engine_service::status_json;
pub use error::{CoreError, ErrorBody, ErrorCode, HasErrorCode};
pub use events::{
	EVENT_SCHEMA_VERSION, Event, EventBody, FinishState, LogLevel, LogSource, StageStatus,
};
pub use ids::JobId;
pub use layout::DataDirLayout;
pub use library::{AddOutcome, LibraryStore, RemoveReport, RemoveScope};
pub use locks::{DEFAULT_LOCK_TIMEOUT, LockGuard, LockManager, LockName};
pub use process::{ProcessOps, SystemProcessOps};
pub use records::{BootExecutable, IdentityRecord, ImageInfo, LibraryEntry, LibraryFile};
pub use recovery::{InterruptedJob, RecoveryOutcome};
pub use reforge_analysis as analysis;
pub use reforge_disc::{GameId, GameIdError, SystemCnf, SystemCnfError};
pub use reforge_engine as engine;
pub use report::{
	AnalysisFacts, AnalysisSummary, BuildSummary, CompatReport, DiscInfo, Environment,
	EvidenceKind, EvidenceRead, EvidenceRecord, EvidenceStore, FirstFailing, FrameTime, KnownIssue,
	LevelEvaluation, LevelRecord, MAX_EVIDENCE_LINE, MAX_EVIDENCE_RECORDS, MAX_RUN_SUMMARIES,
	Method, NewEvidence, REPORT_SCHEMA_VERSION, ReportInput, ReportMeta, RunSummary, build_report,
	evaluate_levels, render_json, render_markdown,
};
pub use scan::{
	Class, EntryKind, Listing, SCAN_MAX_DIRECTORIES, SCAN_MAX_ENTRIES, SCAN_MAX_IDENTIFIED,
	SCAN_MAX_REPORTED_SKIPS, SCAN_NAME_CEILING, ScanEntry, SkipKind, classify, is_link, kind_of,
	resolve_library_dir, scan_candidates,
};
pub use scheduler::{JobCtx, JobHandle, JobResult, Scheduler};
pub use schema::{Extra, Migration, SchemaPolicy, read_version, read_versioned, write_versioned};
pub use settings::{KeyInfo, Platform, ResolvedValue, SettingsStore, Source, registry};
pub use state::{
	GameEvent, GameState, JobKind, JobState, ParseStateError, derive_state, job_transition,
	next_state,
};
pub use table::{ERROR_TABLE, EXIT_CANCELLED, ErrorInfo, exit_code_for, lookup};
pub use time::{utc_from_unix, utc_from_unix_millis, utc_now, utc_now_millis};
