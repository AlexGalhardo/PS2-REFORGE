//! Engine contract: the `Engine` trait and parsing of engine output.

mod contract;
mod error;
mod events;
mod hash;
mod pin;
mod stage;
mod types;

pub use contract::{ENGINE_CONTRACT_VERSION, Engine, EngineKind, EngineRef, RunCtx};
pub use error::EngineError;
pub use events::{EngineEvent, EngineEventSink, LogStream, StageName, StageStatus};
pub use pin::{EnginePin, PinSet, PinnedArchive};
pub use stage::StageLine;
pub use types::{
	Backend, BuildId, BuildIdError, BuildOptions, BuildOutcome, BuildRequest, EngineDirs,
	EngineState, EngineStatus, PrepareRequest, PrivateDisc, ProcessLimits, RunOptions, RunOutcome,
	RunRequest, VerifyReport,
};
