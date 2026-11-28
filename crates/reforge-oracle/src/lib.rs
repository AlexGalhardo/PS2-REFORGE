//! Read-only PINE oracle client and differential state comparison harness.
//!
//! Developer tooling that runs as a separate process and is never shipped.
//! Reports hold addresses, lengths and counts only, never memory contents.

pub mod checkpoint;
pub mod client;
pub mod diff;
mod error;
#[cfg(feature = "test-support")]
pub mod fake;
pub mod harness;
pub mod report;
pub mod snapshot;
pub mod source;
pub mod transport;
pub mod wire;

pub use error::OracleError;

#[cfg(test)]
mod tests {
	#[test]
	fn crate_links() {
		assert_eq!(env!("CARGO_PKG_NAME"), "reforge-oracle");
	}
}
