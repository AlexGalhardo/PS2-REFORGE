//! Output layers: JSON documents, JSON Lines events and the human renderer.
//!
//! Renderers write to injected `Write` values; they never touch the process streams.

pub mod events;
pub mod human;
pub mod json;

/// Schema version of every JSON document and event this binary writes (SDD-000 section 10).
pub const SCHEMA_VERSION: u32 = 1;

/// The failure shown to the user, in either mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorReport {
	/// Registry code `RF-<AREA>-NNN`; `None` only for failures the registry does not cover.
	pub code: Option<String>,
	pub message: String,
	pub hint: Option<String>,
	pub exit_code: u8,
}
