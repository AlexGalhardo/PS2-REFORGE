//! Desktop launcher of REFORGEON (EPIC-008). A leaf crate: it calls `reforgeon_core::Core` and
//! renders what comes back.

pub mod args;
pub mod backend;
pub mod bridge;
pub mod browser;
pub mod controller;
pub mod input;
pub mod router;
pub mod startup;
pub mod view;

/// The code Slint generates; see ADR-0010 and EPIC-008 D-15.
#[allow(
	clippy::unwrap_used,
	clippy::expect_used,
	clippy::panic,
	clippy::todo,
	clippy::pedantic,
	reason = "generated code"
)]
pub mod ui {
	slint::include_modules!();
}
