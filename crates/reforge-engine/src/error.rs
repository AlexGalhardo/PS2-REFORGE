//! Engine errors and their stable `RF-*` codes (SDD-000 registry).

use std::fmt;
use std::io;

/// Error reported by an engine implementation.
///
/// Every variant except [`EngineError::Cancelled`] maps to a code registered
/// in SDD-000; see [`EngineError::code`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
	/// `RF-ENGINE-001`: engine or toolchain not prepared, record missing or stale, tool missing.
	NotPrepared(String),
	/// `RF-ENGINE-002`: a snapshot or toolchain archive or file fails its SHA-256 check.
	HashMismatch {
		/// Item that failed the check.
		item: String,
		/// Pinned hash.
		expected: String,
		/// Hash found.
		found: String,
	},
	/// `RF-ENGINE-003`: unpacking failed or an archive member path is unsafe.
	Unpack(String),
	/// `RF-ENGINE-004`: the build script exited non-zero.
	BuildFailed {
		/// Stage that was open when the script failed, when known.
		stage: Option<u8>,
		/// Short human-readable detail.
		detail: String,
	},
	/// `RF-ENGINE-005`: output not parsable as expected, stage 6 missing, or artifact missing.
	UnexpectedOutput(String),
	/// `RF-ENGINE-006`: the runner could not start or exited non-zero.
	RunFailed(String),
	/// `RF-ENGINE-007`: a child exceeded the wall clock or log budget and was terminated.
	LimitExceeded(String),
	/// `RF-ENGINE-008`: unknown engine kind, unpinned commit or commit mismatch.
	UnknownEngine(String),
	/// `RF-ENGINE-009`: the private disc copy is missing, changed, writable or misplaced.
	DiscStaging(String),
	/// `RF-NET-001`: the operation needs the network but it is disabled.
	Offline(String),
	/// `RF-NET-002`: an artifact transfer failed.
	Transfer(String),
	/// `RF-IO-001` or `RF-IO-003`: file-system failure.
	Io {
		/// Short human-readable detail.
		detail: String,
		/// True when the OS reported that the volume is full (`RF-IO-003`).
		out_of_space: bool,
	},
	/// The caller cancelled the operation. Has no code.
	Cancelled,
}

impl EngineError {
	/// Stable error code, or `None` for [`EngineError::Cancelled`].
	#[must_use]
	pub fn code(&self) -> Option<&'static str> {
		Some(match self {
			Self::NotPrepared(_) => "RF-ENGINE-001",
			Self::HashMismatch { .. } => "RF-ENGINE-002",
			Self::Unpack(_) => "RF-ENGINE-003",
			Self::BuildFailed { .. } => "RF-ENGINE-004",
			Self::UnexpectedOutput(_) => "RF-ENGINE-005",
			Self::RunFailed(_) => "RF-ENGINE-006",
			Self::LimitExceeded(_) => "RF-ENGINE-007",
			Self::UnknownEngine(_) => "RF-ENGINE-008",
			Self::DiscStaging(_) => "RF-ENGINE-009",
			Self::Offline(_) => "RF-NET-001",
			Self::Transfer(_) => "RF-NET-002",
			Self::Io {
				out_of_space: true, ..
			} => "RF-IO-003",
			Self::Io { .. } => "RF-IO-001",
			Self::Cancelled => return None,
		})
	}

	/// Builds an I/O error, detecting a full volume.
	#[must_use]
	pub fn io(context: &str, err: &io::Error) -> Self {
		Self::Io {
			detail: format!("{context}: {err}"),
			out_of_space: err.kind() == io::ErrorKind::StorageFull,
		}
	}
}

impl fmt::Display for EngineError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		if let Some(code) = self.code() {
			write!(f, "{code}: ")?;
		}
		match self {
			Self::NotPrepared(d) => write!(f, "engine is not prepared: {d}"),
			Self::HashMismatch {
				item,
				expected,
				found,
			} => write!(
				f,
				"hash mismatch for {item}: expected {expected}, found {found}"
			),
			Self::Unpack(d) => write!(f, "unpacking failed: {d}"),
			Self::BuildFailed {
				stage: Some(n),
				detail,
			} => write!(f, "engine build failed in stage {n}: {detail}"),
			Self::BuildFailed {
				stage: None,
				detail,
			} => write!(f, "engine build failed: {detail}"),
			Self::UnexpectedOutput(d) => write!(f, "unexpected engine output: {d}"),
			Self::RunFailed(d) => write!(f, "engine run failed: {d}"),
			Self::LimitExceeded(d) => write!(f, "limit exceeded: {d}"),
			Self::UnknownEngine(d) => write!(f, "unknown or unpinned engine: {d}"),
			Self::DiscStaging(d) => write!(f, "private disc copy rejected: {d}"),
			Self::Offline(d) => write!(f, "network needed but offline: {d}"),
			Self::Transfer(d) => write!(f, "transfer failed: {d}"),
			Self::Io { detail, .. } => write!(f, "i/o error: {detail}"),
			Self::Cancelled => f.write_str("cancelled"),
		}
	}
}

impl std::error::Error for EngineError {}

#[cfg(test)]
mod tests {
	use super::*;

	fn every_variant() -> Vec<EngineError> {
		vec![
			EngineError::NotPrepared("x".into()),
			EngineError::HashMismatch {
				item: "a".into(),
				expected: "b".into(),
				found: "c".into(),
			},
			EngineError::Unpack("x".into()),
			EngineError::BuildFailed {
				stage: Some(3),
				detail: "x".into(),
			},
			EngineError::UnexpectedOutput("x".into()),
			EngineError::RunFailed("x".into()),
			EngineError::LimitExceeded("x".into()),
			EngineError::UnknownEngine("x".into()),
			EngineError::DiscStaging("x".into()),
			EngineError::Offline("x".into()),
			EngineError::Transfer("x".into()),
			EngineError::Io {
				detail: "x".into(),
				out_of_space: false,
			},
			EngineError::Io {
				detail: "x".into(),
				out_of_space: true,
			},
		]
	}

	#[test]
	fn every_variant_maps_to_a_registered_code() {
		const REGISTERED: [&str; 13] = [
			"RF-ENGINE-001",
			"RF-ENGINE-002",
			"RF-ENGINE-003",
			"RF-ENGINE-004",
			"RF-ENGINE-005",
			"RF-ENGINE-006",
			"RF-ENGINE-007",
			"RF-ENGINE-008",
			"RF-ENGINE-009",
			"RF-NET-001",
			"RF-NET-002",
			"RF-IO-001",
			"RF-IO-003",
		];
		let codes: Vec<_> = every_variant()
			.iter()
			.filter_map(EngineError::code)
			.collect();
		assert_eq!(codes.len(), 13);
		for c in &codes {
			assert!(REGISTERED.contains(c), "{c}");
		}
		for r in REGISTERED {
			assert!(codes.contains(&r), "{r} unused");
		}
	}

	#[test]
	fn cancelled_has_no_code() {
		assert_eq!(EngineError::Cancelled.code(), None);
		assert_eq!(EngineError::Cancelled.to_string(), "cancelled");
	}

	#[test]
	fn display_starts_with_the_code() {
		for e in every_variant() {
			let code = e.code().unwrap();
			assert!(e.to_string().starts_with(code), "{e}");
		}
	}

	#[test]
	fn io_detects_a_full_volume() {
		let full = io::Error::from(io::ErrorKind::StorageFull);
		assert_eq!(EngineError::io("write", &full).code(), Some("RF-IO-003"));
		let other = io::Error::from(io::ErrorKind::NotFound);
		assert_eq!(EngineError::io("read", &other).code(), Some("RF-IO-001"));
	}
}
