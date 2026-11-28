//! Error type of the oracle crate.
//!
//! This crate is developer tooling, not user-facing, so it has its own error
//! type and no `RF-` codes (epic D-8). Messages never contain host paths.

use std::fmt;

/// Every failure the oracle crate can report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OracleError {
	/// A socket could not be opened, read or written (timeouts included).
	Transport(String),
	/// The peer sent bytes that do not follow the PINE protocol.
	Protocol(String),
	/// A size, count or length exceeded a documented cap.
	Limit(String),
	/// A state source could not provide the requested data.
	Source(String),
	/// The comparison was configured incorrectly (bad checkpoint file, ranges).
	Setup(String),
	/// A stepper failed to advance to a checkpoint.
	Stepper(String),
}

impl OracleError {
	/// Short stable category name, useful in assertions and logs.
	#[must_use]
	pub fn kind(&self) -> &'static str {
		match self {
			Self::Transport(_) => "transport",
			Self::Protocol(_) => "protocol",
			Self::Limit(_) => "limit",
			Self::Source(_) => "source",
			Self::Setup(_) => "setup",
			Self::Stepper(_) => "stepper",
		}
	}
}

impl fmt::Display for OracleError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Transport(m) => write!(f, "transport error: {m}"),
			Self::Protocol(m) => write!(f, "protocol error: {m}"),
			Self::Limit(m) => write!(f, "limit exceeded: {m}"),
			Self::Source(m) => write!(f, "state source error: {m}"),
			Self::Setup(m) => write!(f, "setup error: {m}"),
			Self::Stepper(m) => write!(f, "stepper error: {m}"),
		}
	}
}

impl std::error::Error for OracleError {}

impl From<std::io::Error> for OracleError {
	/// Only the error kind is kept: the OS message may embed host paths.
	fn from(e: std::io::Error) -> Self {
		Self::Transport(format!("i/o failure ({:?})", e.kind()))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn display_is_prefixed_per_kind() {
		let e = OracleError::Limit("too big".into());
		assert_eq!(e.to_string(), "limit exceeded: too big");
		assert_eq!(e.kind(), "limit");
	}

	#[test]
	fn io_error_keeps_only_kind() {
		let io = std::io::Error::new(std::io::ErrorKind::TimedOut, "/home/secret/path");
		let e = OracleError::from(io);
		assert!(e.to_string().contains("TimedOut"));
		assert!(!e.to_string().contains("secret"));
	}
}
