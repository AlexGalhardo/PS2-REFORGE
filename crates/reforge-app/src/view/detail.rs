//! The evidence ladder of the game detail (EPIC-008 FR-LIB-007, SDD-000 section 5).

use super::library::level_name;

/// Where the evidence of each level comes from (SDD-000 section 5).
#[must_use]
pub fn evidence_source(level: u8) -> &'static str {
	match level {
		1 => "identify",
		2 => "analyze",
		3 => "build",
		4 | 5 => "run, report",
		_ => "report",
	}
}

/// What the next level asks for, in a few words (SDD-000 section 5, required evidence).
#[must_use]
pub fn requirement(level: u8) -> &'static str {
	match level {
		1 => "identity.json with a valid serial, region, boot executable and image hash",
		2 => "analysis.json for the same image hash",
		3 => "a build manifest with outcome succeeded, all six stages ok and no emulator fallback",
		4 => "a run that reaches the first non-black frame without an abort",
		5 => "a recorded run in which menu navigation changes the frames without an abort",
		6 => "a confirmed run with interactive gameplay",
		7 => "thirty minutes of gameplay without a crash, with frame times",
		8 => "the main storyline played to the end",
		9 => "the per-game documented criteria met",
		_ => "no evidence is required",
	}
}

/// One step of the ladder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
	pub level: u8,
	pub name: &'static str,
	pub reached: bool,
	/// The first level not reached: its requirement is shown.
	pub next: bool,
	pub source: &'static str,
	pub requirement: &'static str,
}

/// C1 to C9 for a game at `level`: reached steps, then the next one with its requirement.
#[must_use]
pub fn ladder(level: u8) -> Vec<Step> {
	(1..=9)
		.map(|n| Step {
			level: n,
			name: level_name(n),
			reached: n <= level,
			next: n == level.saturating_add(1),
			source: evidence_source(n),
			requirement: requirement(n),
		})
		.collect()
}
