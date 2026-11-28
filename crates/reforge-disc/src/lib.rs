//! Disc identification: `SYSTEM.CNF` parsing and game identifiers.

mod chd;
mod error;
mod game_id;
mod hash;
mod identity;
mod image;
mod iso9660;
mod limits;
mod source;
mod system_cnf;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use error::{DiscError, NotPs2Reason};
pub use game_id::{GameId, GameIdError};
pub use hash::{Sha256Hex, Sha256ParseError};
pub use identity::{BootExecutable, Identity, Media, Region};
pub use image::{DirEntry, DiscImage, ExportReport, ImageFormat};
pub use limits::DiscLimits;
pub use system_cnf::{SystemCnf, SystemCnfError, parse_system_cnf};
