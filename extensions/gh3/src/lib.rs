//! Rhythm-title extension for `SLUS-21672`.
//!
//! Not affiliated with or endorsed by the owners of the game or of any song.
#![forbid(unsafe_code)]

pub mod error;
pub mod ext_data;
pub mod gate;
pub mod notice;

pub use error::{GhCode, GhError};
pub use gate::{Gate, GateReport, LevelUnavailable, SUPPORTED_GAMES, check, gate, latest_level};
pub use notice::notice_text;

/// Version of this package.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
