//! Typed errors of the crate with the stable `RF-DISC-NNN` codes of SDD-000.

use std::fmt;
use std::io;

/// Why an image is not a PS2 disc (`RF-DISC-003`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotPs2Reason {
	/// `CD001` found but no primary volume descriptor.
	NoPrimaryVolume,
	/// The root directory has no `SYSTEM.CNF`.
	SystemCnfMissing,
	/// `SYSTEM.CNF` has `BOOT` but no `BOOT2`: a PS1 disc.
	Ps1Disc,
	/// The boot executable named by `SYSTEM.CNF` is not in the root directory.
	BootExecutableMissing,
}

impl NotPs2Reason {
	fn as_str(self) -> &'static str {
		match self {
			Self::NoPrimaryVolume => "no primary volume descriptor",
			Self::SystemCnfMissing => "SYSTEM.CNF not found in the root directory",
			Self::Ps1Disc => "PlayStation 1 disc (BOOT without BOOT2)",
			Self::BootExecutableMissing => "boot executable not found in the root directory",
		}
	}
}

/// Error returned by every fallible operation of this crate.
///
/// `Display` never carries a host path nor disc content beyond capped names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscError {
	/// `RF-DISC-001`: the image cannot be opened or read, or it changed while read.
	Io {
		/// Kind of the underlying I/O error; the message is dropped because it may hold a path.
		kind: io::ErrorKind,
		/// Static description of the failing operation.
		context: &'static str,
	},
	/// `RF-DISC-002`: format not supported.
	UnsupportedFormat(&'static str),
	/// `RF-DISC-003`: not a PS2 disc.
	NotPs2Disc(NotPs2Reason),
	/// `RF-DISC-004`: ISO 9660 structure malformed.
	MalformedIso(&'static str),
	/// `RF-DISC-005`: CHD decoding failed.
	ChdDecode(&'static str),
	/// `RF-DISC-006`: the boot entry of `SYSTEM.CNF` yields no valid serial.
	InvalidBootEntry(&'static str),
	/// `RF-DISC-007`: a configured limit was exceeded.
	LimitExceeded(&'static str),
	/// `RF-DISC-008`: read error while streaming the hash.
	HashRead(io::ErrorKind),
	/// The caller cancelled the operation. Has no code.
	Cancelled,
}

impl DiscError {
	/// Stable error code, or `None` for [`DiscError::Cancelled`].
	#[must_use]
	pub fn code(&self) -> Option<&'static str> {
		Some(match self {
			Self::Io { .. } => "RF-DISC-001",
			Self::UnsupportedFormat(_) => "RF-DISC-002",
			Self::NotPs2Disc(_) => "RF-DISC-003",
			Self::MalformedIso(_) => "RF-DISC-004",
			Self::ChdDecode(_) => "RF-DISC-005",
			Self::InvalidBootEntry(_) => "RF-DISC-006",
			Self::LimitExceeded(_) => "RF-DISC-007",
			Self::HashRead(_) => "RF-DISC-008",
			Self::Cancelled => return None,
		})
	}

	#[cfg_attr(
		not(test),
		expect(dead_code, reason = "first caller arrives with TASK-012")
	)]
	pub(crate) fn io(err: &io::Error, context: &'static str) -> Self {
		Self::Io {
			kind: err.kind(),
			context,
		}
	}
}

impl fmt::Display for DiscError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let code = self.code().unwrap_or("cancelled");
		match self {
			Self::Io { kind, context } => write!(f, "{code}: I/O error ({kind}) while {context}"),
			Self::UnsupportedFormat(m)
			| Self::MalformedIso(m)
			| Self::ChdDecode(m)
			| Self::InvalidBootEntry(m)
			| Self::LimitExceeded(m) => write!(f, "{code}: {m}"),
			Self::NotPs2Disc(r) => write!(f, "{code}: {}", r.as_str()),
			Self::HashRead(kind) => write!(f, "{code}: read error while hashing ({kind})"),
			Self::Cancelled => f.write_str("operation cancelled"),
		}
	}
}

impl std::error::Error for DiscError {}

#[cfg(test)]
mod tests {
	use super::*;

	const REGISTRY: &str = include_str!("../../../docs/sdds/000-shared-definitions.md");

	fn all() -> Vec<DiscError> {
		vec![
			DiscError::Io {
				kind: io::ErrorKind::NotFound,
				context: "opening the image",
			},
			DiscError::UnsupportedFormat("x"),
			DiscError::NotPs2Disc(NotPs2Reason::NoPrimaryVolume),
			DiscError::NotPs2Disc(NotPs2Reason::SystemCnfMissing),
			DiscError::NotPs2Disc(NotPs2Reason::Ps1Disc),
			DiscError::NotPs2Disc(NotPs2Reason::BootExecutableMissing),
			DiscError::MalformedIso("x"),
			DiscError::ChdDecode("x"),
			DiscError::InvalidBootEntry("x"),
			DiscError::LimitExceeded("x"),
			DiscError::HashRead(io::ErrorKind::UnexpectedEof),
		]
	}

	#[test]
	fn every_code_is_registered() {
		let mut seen = Vec::new();
		for e in all() {
			let code = e.code().expect("coded variant");
			assert!(
				REGISTRY.contains(&format!("| `{code}` |")),
				"{code} missing from SDD-000 section 8.1"
			);
			assert!(e.to_string().starts_with(code));
			seen.push(code);
		}
		seen.sort_unstable();
		seen.dedup();
		assert_eq!(seen.len(), 8);
	}

	#[test]
	fn cancelled_has_no_code() {
		assert_eq!(DiscError::Cancelled.code(), None);
		assert!(!DiscError::Cancelled.to_string().contains("RF-"));
	}

	#[test]
	fn display_has_no_path() {
		let e = DiscError::io(
			&io::Error::new(io::ErrorKind::NotFound, "/home/secret/disc.iso"),
			"opening the image",
		);
		assert!(!e.to_string().contains("secret"));
	}
}
