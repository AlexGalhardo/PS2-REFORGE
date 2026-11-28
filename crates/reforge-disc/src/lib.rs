//! Disc identification: `SYSTEM.CNF` parsing and game identifiers.

mod error;
mod game_id;
mod system_cnf;

pub use error::{DiscError, NotPs2Reason};
pub use game_id::{GameId, GameIdError};
pub use system_cnf::{SystemCnf, SystemCnfError};
