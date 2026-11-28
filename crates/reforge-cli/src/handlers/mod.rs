//! Command handlers: call the backend and build both renderings of the result. Handlers never
//! print; the dispatcher writes the chosen rendering to the injected streams.

pub mod config;
pub mod doctor;
pub mod patch;
pub mod saves;

use serde_json::Value;

/// A result with both renderings, built once and printed in the mode the user chose.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
	/// The `data` member of the JSON document.
	pub data: Value,
	/// The human text for standard output.
	pub text: String,
	/// Exit code for a successful run; `doctor` fails with 1 when a check fails.
	pub exit_code: u8,
}
