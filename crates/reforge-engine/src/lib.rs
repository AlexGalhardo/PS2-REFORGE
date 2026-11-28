//! Engine contract: the `Engine` trait and parsing of engine output.

mod contract;
mod error;
mod events;
mod hash;
mod output;
mod pin;
mod process;
mod stage;
mod types;

pub use contract::{ENGINE_CONTRACT_VERSION, Engine, EngineKind, EngineRef, RunCtx};
pub use error::EngineError;
pub use events::{EngineEvent, EngineEventSink, LogStream, StageName, StageStatus};
pub use output::{LineAssembler, MAX_LINE_BYTES, OutputItem, TRUNCATION_MARKER, classify};
pub use pin::{EnginePin, PinSet, PinnedArchive};
pub use process::{
	ALLOWED_ENV, ProcessOutcome, ProcessSpec, SuperviseError, Supervision, supervise,
};
pub use stage::StageLine;
pub use types::{
	Backend, BuildId, BuildIdError, BuildOptions, BuildOutcome, BuildRequest, EngineDirs,
	EngineState, EngineStatus, PrepareRequest, PrivateDisc, ProcessLimits, RunOptions, RunOutcome,
	RunRequest, VerifyReport,
};
