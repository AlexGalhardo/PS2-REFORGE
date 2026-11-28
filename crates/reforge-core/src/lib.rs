//! Application logic shared by the command-line and graphical front ends.

mod compat;
mod error;
mod state;
mod table;

pub use compat::{CompatLevel, CompatLevelError};
pub use error::{CoreError, ErrorBody, ErrorCode, HasErrorCode};
pub use reforge_analysis as analysis;
pub use reforge_disc::{GameId, GameIdError, SystemCnf, SystemCnfError};
pub use reforge_engine as engine;
pub use state::{GameState, JobState, ParseStateError};
pub use table::{ERROR_TABLE, EXIT_CANCELLED, ErrorInfo, exit_code_for, lookup};
