//! What the keyboard flow and the pad flow must both report (EPIC-013 FR-INPUT-001/002).
#![allow(dead_code, reason = "each test file uses a subset")]

/// The names of the focused elements: the start, then after each step of the flow.
pub const FOCUS_REPORT: [&str; 15] = [
	"Game library",            // start: the grid
	"Game library",            // move right
	"Game library",            // move left
	"Build",                   // open the game; Play is disabled, so Build has the focus
	"Build",                   // build
	"Analyse",                 // next control
	"Game settings",           // next control
	"Settings",                // open the per-game settings
	"Back to global settings", // down: the first control
	"Game library",            // back to the library
	"Play",                    // open the built game; Play has the focus
	"Play",                    // run it
	"Play",                    // dismiss the notice (the top layer)
	"Game library",            // back
	"Game library",            // the final report
];
