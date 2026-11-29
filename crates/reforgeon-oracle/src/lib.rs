//! Read-only PINE oracle client and differential state comparison harness.
//!
//! Developer tooling that runs as a separate process and is never shipped.
//! It answers one question: where does a recompiled game first diverge from a
//! trusted reference? Reports hold addresses, lengths and counts only, never
//! memory contents.
//!
//! # Pieces
//!
//! - [`wire`]: the PINE codec (opcode table, framing, batches, caps) with the
//!   public protocol source it was written from.
//! - [`transport`]: loopback TCP and Unix sockets, endpoint resolution.
//! - [`client`]: [`PineClient`], read-only by construction (no write or state
//!   opcode exists in the codec).
//! - [`checkpoint`]: [`MemoryRange`], [`Checkpoint`], [`CheckpointFile`].
//! - [`source`] and [`snapshot`]: [`StateSource`], [`PineSource`],
//!   [`SnapshotFileSource`] and the `RFSNAP2` file format.
//! - [`diff`]: [`diff_ranges`], a bounded diff.
//! - [`harness`] and [`report`]: [`Harness`], [`Stepper`], [`HarnessReport`]
//!   and its metadata-only JSON.
//! - `fake` (feature `test-support`): an in-process fake PINE server and a
//!   snapshot builder for tests.
//!
//! # Out of scope
//!
//! Launching the emulator, reading its savestates, writing emulator memory,
//! register comparison and any command-line interface.
//!
//! # Platforms
//!
//! Unix socket code is gated with `cfg(unix)`; Windows uses loopback TCP.

#![warn(missing_docs)]

pub mod audio_sync;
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
pub mod trace_summary;
pub mod transport;
pub mod wire;

pub use audio_sync::{AudioSync, measure};
pub use checkpoint::{Checkpoint, CheckpointFile, MemoryRange};
pub use client::PineClient;
pub use diff::{DiffResult, diff_ranges};
pub use error::OracleError;
#[cfg(feature = "test-support")]
pub use fake::FakePineServer;
pub use harness::{Divergence, Harness, HarnessReport, Side, Stepper};
#[cfg(feature = "test-support")]
pub use snapshot::SnapshotBuilder;
pub use snapshot::write_snapshot;
pub use source::{PineSource, SnapshotFileSource, StateSource};
pub use trace_summary::{Classification, Hypothesis, TraceSummary, Verdict, classify};
pub use transport::{Endpoint, Platform, Timeouts, default_endpoint};

#[cfg(test)]
mod tests {
	#[test]
	fn crate_links() {
		assert_eq!(env!("CARGO_PKG_NAME"), "reforgeon-oracle");
	}
}
