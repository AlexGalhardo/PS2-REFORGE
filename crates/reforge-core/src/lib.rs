//! Application logic shared by the command-line and graphical front ends.

mod compat;
mod state;

pub use compat::{CompatLevel, CompatLevelError};
pub use reforge_analysis as analysis;
pub use reforge_disc::{GameId, GameIdError, SystemCnf, SystemCnfError};
pub use reforge_engine as engine;
pub use state::{GameState, JobState, ParseStateError};
