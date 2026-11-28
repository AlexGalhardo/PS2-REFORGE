//! Engine contract: the `Engine` trait and parsing of engine output.

#[cfg(feature = "test-support")]
pub mod conformance;
mod contract;
mod disc;
mod error;
mod events;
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
mod stage;
mod stages;
#[cfg(feature = "test-support")]
pub mod test_support;
mod types;

pub use contract::{ENGINE_CONTRACT_VERSION, Engine, EngineKind, EngineRef, RunCtx};
pub use disc::{ensure_args_exclude_original, link_into_engine_root, seal_read_only};
pub use error::EngineError;
pub use events::{EngineEvent, EngineEventSink, LogStream, StageName, StageStatus};
#[cfg(feature = "test-support")]
pub use launcher::FakeLauncher;
pub use launcher::{
	Launcher, PortScriptLauncher, RUNNER_STEM, RunLayout, runner_relative_path, toolchain_dirs,
};
pub use native::{NativeRecompEngine, engine_for};
pub use output::{LineAssembler, MAX_LINE_BYTES, OutputItem, TRUNCATION_MARKER, classify};
pub use pin::{EnginePin, PinSet, PinnedArchive};
pub use prepare::{
	ArtifactSource, CurlSource, Extractor, FileSource, SystemTarExtractor, validate_listing,
	validate_member_path,
};
pub use prepared::RECORD_FILE;
pub use process::{
	ALLOWED_ENV, LogOverflow, ProcessOutcome, ProcessSpec, SuperviseError, Supervision, supervise,
};
pub use stage::StageLine;
pub use types::{
	Backend, BuildId, BuildIdError, BuildOptions, BuildOutcome, BuildRequest, EngineDirs,
	EngineState, EngineStatus, PrepareRequest, PrivateDisc, ProcessLimits, RunOptions, RunOutcome,
	RunRequest, VerifyReport,
};
