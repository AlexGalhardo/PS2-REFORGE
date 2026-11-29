//! Reading whether the runner opened a sound device (EPIC-029 `TASK-579`, engine half).
//!
//! The pinned runner writes these lines to its error stream when it opens the window
//! (`docs/engine/runner-options.md`, section "Sound"). Only those exact forms are read. A game's
//! own text can reach the same stream byte for byte (the runner echoes what the game writes to
//! its standard output), so the runner's text cannot be told from the game's. The first decisive
//! line wins and only the first lines are looked at (the window opens before the game runs). No
//! decisive line gives `Unknown`. A forged line can still win when the real line is missing or
//! cannot be read, so the result is a hint and never a proof. The watch keeps no text of a line.

use crate::events::LogStream;

/// What the run's output says about the sound device.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AudioState {
	/// No decisive line was seen. Never means that sound works.
	#[default]
	Unknown,
	/// A line had the form of the runner's line for an opened sound device.
	Opened,
	/// A line had the form of the runner's line for no sound device.
	Failed,
}

/// Watches the lines of one run.
#[derive(Debug, Default)]
pub struct AudioWatch {
	state: AudioState,
	scanned: usize,
}

impl AudioWatch {
	/// A watch that has seen nothing.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Offers one line; returns the new state when this line decided it.
	///
	/// Only the error stream is read (the runner writes there; the standard output, which
	/// carries the overlay channel, is never taken for it), only the first 256 lines of it,
	/// and once a line has decided, later lines change nothing.
	pub fn observe(&mut self, stream: LogStream, line: &str) -> Option<AudioState> {
		if stream != LogStream::Stderr || self.state != AudioState::Unknown {
			return None;
		}
		if self.scanned >= AUDIO_SCAN_LINES {
			return None;
		}
		self.scanned += 1;
		let state = classify_audio_line(line)?;
		self.state = state;
		Some(state)
	}

	/// The state so far.
	#[must_use]
	pub fn state(&self) -> AudioState {
		self.state
	}
}

/// Longest line that is read as an audio line; longer ones are ignored.
const AUDIO_MAX_LINE_BYTES: usize = 512;

/// How many lines of the error stream are looked at; the runner opens the device at start-up.
const AUDIO_SCAN_LINES: usize = 256;

/// The two lines the runner prints when the device is open and it does not know the device's
/// own name (`host/window.cpp` lines 1931 and 1932 of the pinned commit).
const OPEN_LINES: [&str; 2] = [
	"when the game runs slower than real time its sound is played slower, with the same pitch (PS2_AUDIO_STRETCH=0 switches that off)",
	"stretching is off: the sound is played as it comes, with silence where the game was too slow",
];

const NAMED_TAIL: &str = "; the game's sound is 48000 Hz stereo";

fn classify_audio_line(line: &str) -> Option<AudioState> {
	if line.len() > AUDIO_MAX_LINE_BYTES || line.chars().any(char::is_control) {
		return None;
	}
	let rest = line.strip_prefix("[audio] ")?;
	if rest == "no sound device:" || rest.starts_with("no sound device: ") {
		return Some(AudioState::Failed);
	}
	if OPEN_LINES.contains(&rest) {
		return Some(AudioState::Opened);
	}
	// "sound device <name> (<driver>): <rate> Hz, <channels> channels; the game's sound is ..."
	let body = rest
		.strip_prefix("sound device ")?
		.strip_suffix(NAMED_TAIL)?;
	let (head, tail) = body.rsplit_once("): ")?;
	if !head.contains(" (") {
		return None;
	}
	let (rate, channels) = tail.split_once(" Hz, ")?;
	let channels = channels.strip_suffix(" channels")?;
	(is_number(rate, 1_000_000) && is_number(channels, 64)).then_some(AudioState::Opened)
}

/// A number from 1 to `max` as the runner prints it. `parse` alone also takes a plus sign and
/// zeros in front.
fn is_number(text: &str, max: u32) -> bool {
	text.starts_with(|c| matches!(c, '1'..='9')) && text.parse::<u32>().is_ok_and(|n| n <= max)
}
