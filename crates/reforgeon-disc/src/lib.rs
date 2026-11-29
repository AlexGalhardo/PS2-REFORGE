//! Disc image reading and identification.
//!
//! [`DiscImage::open`] decides by content (never by extension) whether a file is a plain ISO
//! or a CHD, opens it read-only and bounds every size, count and depth with [`DiscLimits`].
//! From there [`DiscImage::identify`] derives an [`Identity`] from `SYSTEM.CNF`,
//! [`DiscImage::sha256`] hashes the image file by streaming, and [`DiscImage::export_iso`]
//! writes the logical disc as a plain ISO to any [`std::io::Write`].
//!
//! Every byte of an image is hostile input: nothing here panics on malformed data, and every
//! failure is a [`DiscError`] with a stable `RF-DISC-NNN` code.
//!
//! The `test-support` feature exposes a `test_support` module with synthetic image builders.

#![deny(missing_docs)]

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
mod title_id;
mod volume;

pub use chd::ChdSource;
pub use error::{DiscError, NotPs2Reason};
pub use game_id::{GameId, GameIdError};
pub use hash::{Sha256Hex, Sha256ParseError};
pub use identity::{BootExecutable, Identity, Media, Region};
pub use image::{DirEntry, DiscImage, ExportReport, ImageFormat};
pub use limits::{DiscLimits, ceiling};
pub use source::{IsoSource, SECTOR_BYTES, SectorSource, detect_format};
pub use system_cnf::{SystemCnf, SystemCnfError, parse_system_cnf};
pub use title_id::{ConsoleId, ConsoleIdError, TitleId, TitleIdError};
pub use volume::Iso9660;
