//! Rhythm-title extension for `SLUS-21672`.
//!
//! Not affiliated with or endorsed by the owners of the game or of any song.
#![forbid(unsafe_code)]

pub mod chart;
pub mod cli;
pub mod error;
pub mod events;
pub mod ext_data;
pub mod gate;
pub mod import;
pub mod ini;
pub mod library;
pub mod limits;
pub mod model;
pub mod notice;
pub mod pack;
pub mod target;
pub mod textin;

pub use chart::{SongChart, parse_chart};
pub use error::{GhCode, GhError, PackRejection, Reason, RejectFile};
pub use gate::{Gate, GateReport, LevelUnavailable, SUPPORTED_GAMES, check, gate, latest_level};
pub use ini::{SongMeta, parse_song_ini};
pub use notice::notice_text;
pub use pack::{PackReport, PackStage, validate_pack};

/// Version of this package.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
