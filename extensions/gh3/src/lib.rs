//! Rhythm-title extension for `SLUS-21672`.
//!
//! Not affiliated with or endorsed by the owners of the game or of any song.
#![forbid(unsafe_code)]

// The core is consumed from the gate (TASK-412) onwards.
use reforge_core as _;

/// Version of this package.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
