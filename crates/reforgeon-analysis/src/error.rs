use std::fmt;

/// Error produced while reading or analysing an ELF file or IOP module.
///
/// Messages never contain host paths or input bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfError {
	/// The input is shorter than an ELF32 header.
	Truncated {
		/// Bytes required.
		needed: usize,
		/// Bytes available.
		got: usize,
	},
	/// The ELF magic number is missing.
	BadMagic,
	/// Not a 32-bit ELF (`EI_CLASS`).
	UnsupportedClass(u8),
	/// Not little-endian (`EI_DATA`).
	UnsupportedEndianness(u8),
	/// `e_machine` is not MIPS.
	UnsupportedMachine(u16),
	/// A read fell outside the input, or an offset computation overflowed.
	OutOfRange {
		/// Offset of the attempted read.
		offset: usize,
		/// Length of the attempted read.
		len: usize,
		/// Size of the input.
		size: usize,
	},
	/// A header table has an entry size other than the one the format requires.
	BadEntrySize {
		/// Table name (`program headers` or `section headers`).
		table: &'static str,
		/// Entry size found.
		size: u16,
	},
	/// A header table lies outside the file or its extent overflows.
	MalformedTable {
		/// Table name.
		table: &'static str,
	},
	/// Two loadable segments cover intersecting virtual address ranges.
	OverlappingSegments {
		/// Program header index of the earlier segment.
		first: u32,
		/// Program header index of the later segment.
		second: u32,
	},
	/// A segment is outside the file, inconsistent or overflows the address space.
	InvalidSegment {
		/// Index in the program header table.
		index: u32,
		/// Short fixed reason.
		reason: &'static str,
	},
	/// A section is outside the file or inconsistent.
	InvalidSection {
		/// Index in the section header table.
		index: u32,
		/// Short fixed reason.
		reason: &'static str,
	},
	/// An analysis limit was exceeded.
	LimitExceeded {
		/// Name of the limit (a field of `AnalysisLimits`).
		limit: &'static str,
	},
	/// An IOP module could not be read.
	IopModule {
		/// Short fixed reason.
		reason: &'static str,
	},
	/// The caller cancelled the analysis.
	Cancelled,
}

impl ElfError {
	/// Stable error code registered in SDD-000, or `None` for cancellation.
	#[must_use]
	pub fn code(&self) -> Option<&'static str> {
		match self {
			Self::BadMagic => Some("RF-ELF-001"),
			Self::UnsupportedClass(_)
			| Self::UnsupportedEndianness(_)
			| Self::UnsupportedMachine(_) => Some("RF-ELF-002"),
			Self::Truncated { .. }
			| Self::OutOfRange { .. }
			| Self::BadEntrySize { .. }
			| Self::MalformedTable { .. } => Some("RF-ELF-003"),
			Self::InvalidSegment { .. }
			| Self::OverlappingSegments { .. }
			| Self::InvalidSection { .. }
			| Self::LimitExceeded { .. } => Some("RF-ELF-004"),
			Self::IopModule { .. } => Some("RF-ELF-005"),
			Self::Cancelled => None,
		}
	}
}

impl fmt::Display for ElfError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Truncated { needed, got } => {
				write!(f, "ELF header truncated: need {needed} bytes, got {got}")
			}
			Self::BadMagic => f.write_str("missing ELF magic"),
			Self::UnsupportedClass(c) => write!(f, "unsupported ELF class {c} (expected 32-bit)"),
			Self::UnsupportedEndianness(d) => {
				write!(
					f,
					"unsupported ELF data encoding {d} (expected little-endian)"
				)
			}
			Self::UnsupportedMachine(m) => write!(f, "unsupported ELF machine {m} (expected MIPS)"),
			Self::OutOfRange { offset, len, size } => {
				write!(
					f,
					"read of {len} bytes at {offset} outside input of {size} bytes"
				)
			}
			Self::BadEntrySize { table, size } => {
				write!(f, "unexpected entry size {size} in {table}")
			}
			Self::MalformedTable { table } => write!(f, "{table} table is outside the file"),
			Self::InvalidSegment { index, reason } => write!(f, "segment {index}: {reason}"),
			Self::OverlappingSegments { first, second } => {
				write!(f, "segments {first} and {second} overlap in memory")
			}
			Self::InvalidSection { index, reason } => write!(f, "section {index}: {reason}"),
			Self::LimitExceeded { limit } => write!(f, "limit exceeded: {limit}"),
			Self::IopModule { reason } => write!(f, "IOP module: {reason}"),
			Self::Cancelled => f.write_str("analysis cancelled"),
		}
	}
}

impl std::error::Error for ElfError {}

#[cfg(test)]
mod tests {
	use super::*;

	fn all() -> Vec<(ElfError, Option<&'static str>)> {
		vec![
			(
				ElfError::Truncated { needed: 52, got: 1 },
				Some("RF-ELF-003"),
			),
			(ElfError::BadMagic, Some("RF-ELF-001")),
			(ElfError::UnsupportedClass(2), Some("RF-ELF-002")),
			(ElfError::UnsupportedEndianness(2), Some("RF-ELF-002")),
			(ElfError::UnsupportedMachine(3), Some("RF-ELF-002")),
			(
				ElfError::OutOfRange {
					offset: 1,
					len: 2,
					size: 2,
				},
				Some("RF-ELF-003"),
			),
			(
				ElfError::BadEntrySize {
					table: "program headers",
					size: 0,
				},
				Some("RF-ELF-003"),
			),
			(
				ElfError::MalformedTable { table: "sections" },
				Some("RF-ELF-003"),
			),
			(
				ElfError::OverlappingSegments {
					first: 0,
					second: 1,
				},
				Some("RF-ELF-004"),
			),
			(
				ElfError::InvalidSegment {
					index: 0,
					reason: "x",
				},
				Some("RF-ELF-004"),
			),
			(
				ElfError::InvalidSection {
					index: 0,
					reason: "x",
				},
				Some("RF-ELF-004"),
			),
			(
				ElfError::LimitExceeded {
					limit: "max_elf_bytes",
				},
				Some("RF-ELF-004"),
			),
			(ElfError::IopModule { reason: "x" }, Some("RF-ELF-005")),
			(ElfError::Cancelled, None),
		]
	}

	#[test]
	fn every_variant_maps_to_a_registered_code() {
		for (e, code) in all() {
			assert_eq!(e.code(), code, "{e:?}");
		}
	}

	#[test]
	fn display_is_non_empty_and_has_no_path_separators() {
		for (e, _) in all() {
			let s = e.to_string();
			assert_ne!(s, "");
			assert!(!s.contains('\\') && !s.contains('/'), "{s}");
		}
	}
}
