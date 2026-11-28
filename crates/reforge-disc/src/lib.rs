//! Disc identification: `SYSTEM.CNF` parsing and game identifiers.

mod game_id;
mod system_cnf;

pub use game_id::{GameId, GameIdError};
pub use system_cnf::{SystemCnf, SystemCnfError};
