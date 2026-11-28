//! Engine contract: the `Engine` trait and parsing of engine output.

mod contract;
mod error;
mod events;
mod stage;

pub use contract::{ENGINE_CONTRACT_VERSION, EngineKind, EngineRef, RunCtx};
pub use error::EngineError;
pub use events::{EngineEvent, EngineEventSink, LogStream, StageName, StageStatus};
pub use stage::StageLine;
