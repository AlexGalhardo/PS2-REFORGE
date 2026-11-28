use std::fmt;
use std::str::FromStr;

/// Error returned when a state name is not recognised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseStateError {
	kind: &'static str,
	input: String,
}

impl fmt::Display for ParseStateError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "unknown {} state: {:?}", self.kind, self.input)
	}
}

impl std::error::Error for ParseStateError {}

macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        $name:ident, $kind:literal, {
            $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The stable external name.
            #[must_use]
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = ParseStateError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(ParseStateError { kind: $kind, input: s.to_owned() }),
                }
            }
        }
    };
}

string_enum! {
	/// Lifecycle state of a game in the library.
	GameState, "game", {
		/// Disc imported, nothing else done.
		Imported => "imported",
		/// Waiting for analysis.
		AnalysisPending => "analysis-pending",
		/// Analysis in progress.
		Analyzing => "analyzing",
		/// Build in progress.
		Building => "building",
		/// The last build failed.
		BuildFailed => "build-failed",
		/// Built successfully.
		Built => "built",
		/// Reaches gameplay reliably.
		Playable => "playable",
		/// Runs with known problems.
		Experimental => "experimental",
		/// Cannot be supported.
		Unsupported => "unsupported",
		/// Currently running.
		Running => "running",
		/// A newer engine build is available.
		UpdateAvailable => "update-available",
	}
}

string_enum! {
	/// State of a job.
	JobState, "job", {
		/// Waiting to start.
		Queued => "queued",
		/// In progress.
		Running => "running",
		/// Finished successfully.
		Succeeded => "succeeded",
		/// Finished with an error.
		Failed => "failed",
		/// Stopped by the user.
		Cancelled => "cancelled",
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn game_state_roundtrip() {
		assert_eq!(GameState::ALL.len(), 11);
		for s in GameState::ALL {
			assert_eq!(s.to_string().parse::<GameState>().unwrap(), *s);
		}
		assert_eq!(GameState::AnalysisPending.to_string(), "analysis-pending");
	}

	#[test]
	fn job_state_roundtrip() {
		assert_eq!(JobState::ALL.len(), 5);
		for s in JobState::ALL {
			assert_eq!(s.to_string().parse::<JobState>().unwrap(), *s);
		}
	}

	#[test]
	fn rejects_unknown_and_wrong_case() {
		assert!("Running".parse::<JobState>().is_err());
		assert!("done".parse::<JobState>().is_err());
		assert!("".parse::<GameState>().is_err());
		assert!("queued".parse::<GameState>().is_err());
	}
}
