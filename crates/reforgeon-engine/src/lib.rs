//! Engine contract of the recompilation platform.
//!
//! This crate owns everything specific to one recompilation engine so that callers never
//! see its scripts, paths or output formats (SDD-030):
//!
//! - [`Engine`] is the contract: `reference`, `status`, `prepare`, `verify`, `build`, `run`.
//!   Every operation takes a [`RunCtx`] with an event sink, a cancellation flag and an
//!   offline switch, and returns exactly one outcome.
//! - [`NativeRecompEngine`] drives the engine through its port script as a child process
//!   with a scrubbed environment, no shell, capped output, wall-clock and log limits and
//!   whole-tree termination on cancellation.
//! - The user's disc image never reaches a child: only a [`PrivateDisc`] can carry a disc
//!   path into a request.
//! - [`EngineError`] carries the stable `RF-*` codes of SDD-000.
//! - Builds write `build-manifest.json` (SDD-000 section 11.5, with the additions of the
//!   epic decision D-3).
//!
//! Limits of the safe default: tree termination uses the system `taskkill` or `kill`, so a
//! crash of the host process can leave children running (no Windows job object, no memory
//! limits; roadmap blocker B-6). The `test-support` feature adds a fake engine root, a fake
//! launcher and the conformance suite for tests.

#![deny(missing_docs)]

mod audio;
#[cfg(feature = "test-support")]
pub mod conformance;
mod contract;
mod disc;
mod engine_lock;
mod error;
mod events;
mod folder_safety;
mod hash;
mod launcher;
mod manifest;
mod native;
mod output;
mod pin;
mod prepare;
mod prepare_engine;
mod prepared;
mod process;
mod seed_check;
mod stage;
mod stages;
#[cfg(feature = "test-support")]
pub mod test_support;
mod types;

pub use audio::{AudioState, AudioWatch};
pub use contract::{ENGINE_CONTRACT_VERSION, Engine, EngineKind, EngineRef, RunCtx};
pub use disc::{ensure_args_exclude_original, link_into_engine_root, seal_read_only};
pub use error::EngineError;
pub use events::{EngineEvent, EngineEventSink, LogStream, StageName, StageStatus};
#[cfg(feature = "test-support")]
pub use launcher::FakeLauncher;
pub use launcher::{
	Launcher, PortScriptLauncher, RUNNER_STEM, RunLayout, SetupScripts, bash_path, child_path_dirs,
	runner_relative_path, toolchain_dirs,
};
pub use native::{NativeRecompEngine, engine_for};
pub use output::{LineAssembler, MAX_LINE_BYTES, OutputItem, TRUNCATION_MARKER, classify};
pub use pin::{ArchiveStage, EnginePin, PinSet, PinnedArchive};
pub use prepare::{
	ArtifactSource, CurlSource, Extractor, FileSource, SystemTarExtractor, validate_listing,
	validate_member_path,
};
pub use prepared::RECORD_FILE;
pub use process::{
	ALLOWED_ENV, LogOverflow, OVERLAY_LOG_LINE_BYTES, OVERLAY_MAX_LINE_BYTES,
	OVERLAY_MAX_LINES_PER_SECOND, OVERLAY_MAX_LOGGED_REJECTIONS, OVERLAY_MAX_PARSED_BYTES,
	OVERLAY_PREFIX, OverlayHook, OverlayTap, ProcessOutcome, ProcessSpec, RunOutput, SYSTEM_ENV,
	SinkOverlay, SuperviseError, Supervision, TapOutcome, TapStats, supervise,
	supervise_with_overlay,
};
pub use stage::StageLine;
pub use types::{
	Backend, BuildId, BuildIdError, BuildOptions, BuildOutcome, BuildRequest, EngineDirs,
	EngineState, EngineStatus, PrepareRequest, PrivateDisc, ProcessLimits, RunOptions, RunOutcome,
	RunRequest, SETTINGS_SNAPSHOT_FILE, VerifyReport,
};
