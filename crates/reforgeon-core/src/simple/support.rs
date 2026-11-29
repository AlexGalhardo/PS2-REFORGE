//! Whether this system can build games at all (EPIC-025 `TASK-476`, plan 6.4 and 12).
//!
//! The pin holds toolchain archives for Windows on x86-64 only (`pins.toolchain.windows`), so
//! every other operating system or processor is told so before a disc is chosen.

/// Whether this system can build games. Asked before any disc is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
	/// Windows on x86-64, the only system with a pinned toolchain.
	Available,
	/// Any other operating system or processor.
	UnavailableOnThisSystem,
}

/// The answer for an operating system and a processor, in the names of
/// `std::env::consts::{OS, ARCH}`. Pure: it reads nothing.
#[must_use]
pub fn support_for(os: &str, arch: &str) -> Support {
	if os == "windows" && arch == "x86_64" {
		Support::Available
	} else {
		Support::UnavailableOnThisSystem
	}
}
