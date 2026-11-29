//! Events an engine emits while it works.

/// The six stages of an engine build, numbered 1 to 6 (SDD-000).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageName {
	/// Stage 1: disc.
	Disc,
	/// Stage 2: executable.
	Executable,
	/// Stage 3: machine code to C++.
	Translate,
	/// Stage 4: exploration.
	Explore,
	/// Stage 5: vector unit programs.
	VectorUnits,
	/// Stage 6: native build.
	Build,
}

impl StageName {
	/// All stages in order.
	pub const ALL: [Self; 6] = [
		Self::Disc,
		Self::Executable,
		Self::Translate,
		Self::Explore,
		Self::VectorUnits,
		Self::Build,
	];

	/// Stable identifier used in manifests and events.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Disc => "disc",
			Self::Executable => "executable",
			Self::Translate => "translate",
			Self::Explore => "explore",
			Self::VectorUnits => "vector-units",
			Self::Build => "build",
		}
	}

	/// Stage number, 1 to 6.
	#[must_use]
	pub fn number(self) -> u8 {
		match self {
			Self::Disc => 1,
			Self::Executable => 2,
			Self::Translate => 3,
			Self::Explore => 4,
			Self::VectorUnits => 5,
			Self::Build => 6,
		}
	}

	/// Stage for a number, or `None` outside 1 to 6.
	#[must_use]
	pub fn from_number(n: u32) -> Option<Self> {
		usize::try_from(n)
			.ok()
			.and_then(|n| n.checked_sub(1))
			.and_then(|i| Self::ALL.get(i).copied())
	}
}

/// Lifecycle of a build stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageStatus {
	/// The stage began.
	Started,
	/// The stage completed.
	Finished,
	/// The stage was open when the build failed.
	Failed,
}

/// Output stream a log line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogStream {
	/// Standard output.
	Stdout,
	/// Standard error.
	Stderr,
}

/// An event emitted by an engine operation.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
	/// Transfer progress of an artifact.
	DownloadProgress {
		/// Artifact name.
		item: String,
		/// Bytes transferred so far.
		bytes_done: u64,
		/// Total bytes, 0 when unknown.
		bytes_total: u64,
	},
	/// Result of verifying one item.
	VerifyResult {
		/// Item name.
		item: String,
		/// Whether the item matched.
		ok: bool,
		/// Expected hash, when applicable.
		expected: Option<String>,
		/// Found hash, when applicable.
		found: Option<String>,
	},
	/// A build stage changed state.
	BuildStage {
		/// Stage number, 1 to 6.
		n: u8,
		/// Stage identifier.
		name: StageName,
		/// New state.
		status: StageStatus,
		/// Duration, set when the stage ends.
		duration_ms: Option<u64>,
	},
	/// In-stage progress.
	Progress {
		/// Stage the progress belongs to.
		stage: Option<StageName>,
		/// Fraction from 0 to 1 when known.
		fraction: Option<f32>,
		/// Human-readable message.
		message: String,
	},
	/// One line of child output.
	Log {
		/// Source stream.
		stream: LogStream,
		/// The line, capped in length.
		line: String,
	},
	/// The game process started.
	RunStarted {
		/// Operating-system process id.
		pid: u32,
	},
	/// The game process ended.
	RunExited {
		/// Exit code, `None` when terminated by a signal.
		exit_code: Option<i32>,
		/// Wall time.
		duration_ms: u64,
	},
}

/// Receiver of engine events. Implementations must be cheap and non-blocking.
pub trait EngineEventSink: Send + Sync {
	/// Receives one event.
	fn emit(&self, event: EngineEvent);

	/// Offers one prefixed standard-output line of a run to the overlay channel, after the
	/// tap's caps (EPIC-021, D-16). Returns true when the line was accepted; a rejected line is
	/// logged by the tap in a redacted form. The default accepts nothing.
	fn overlay_line(&self, line: &str) -> bool {
		let _ = line;
		false
	}

	/// Called about every 50 ms while a run's output is quiet, so that pending overlay changes
	/// can be flushed without waiting for the next line. The default does nothing.
	fn overlay_idle(&self) {}

	/// The per-run secret of the overlay channel, when the sink knows it. Every occurrence of it
	/// in the output of the run is replaced by `<redacted>` before the line reaches the log or
	/// the sink, so that the secret never lands in a file or a job log. The default has none.
	fn overlay_secret(&self) -> Option<&str> {
		None
	}

	/// Called once when the run's output has ended, with the tap's counters. The default
	/// ignores it.
	fn overlay_finished(&self, stats: &crate::process::TapStats) {
		let _ = stats;
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn stage_names_match_sdd_000() {
		let names: Vec<_> = StageName::ALL.iter().map(|s| s.as_str()).collect();
		assert_eq!(
			names,
			[
				"disc",
				"executable",
				"translate",
				"explore",
				"vector-units",
				"build"
			]
		);
	}

	#[test]
	fn stage_numbers_round_trip() {
		for (i, s) in StageName::ALL.iter().enumerate() {
			assert_eq!(usize::from(s.number()), i + 1);
			assert_eq!(StageName::from_number(u32::from(s.number())), Some(*s));
		}
		assert_eq!(StageName::from_number(0), None);
		assert_eq!(StageName::from_number(7), None);
		assert_eq!(StageName::from_number(u32::MAX), None);
	}
}
