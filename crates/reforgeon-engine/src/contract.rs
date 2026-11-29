//! Identity of an engine and the context handed to each operation.

use std::sync::atomic::AtomicBool;

use crate::error::EngineError;
use crate::events::EngineEventSink;
use crate::types::{
	BuildOutcome, BuildRequest, EngineDirs, EngineStatus, PrepareRequest, RunOutcome, RunRequest,
	VerifyReport,
};

/// Version of the adapter contract, recorded in every build manifest.
pub const ENGINE_CONTRACT_VERSION: u32 = 1;

/// Kind of engine behind the contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineKind {
	/// The native recompilation engine driven through its port script.
	NativeRecomp,
}

impl EngineKind {
	/// Stable identifier, as used in pins and manifests.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::NativeRecomp => "native-recomp",
		}
	}

	/// Parses a stable identifier.
	#[must_use]
	pub fn parse(s: &str) -> Option<Self> {
		match s {
			"native-recomp" => Some(Self::NativeRecomp),
			_ => None,
		}
	}
}

/// Immutable identity of an engine build environment (SDD-000).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EngineRef {
	/// Engine kind.
	pub kind: EngineKind,
	/// Fork commit, 40 lowercase hexadecimal digits.
	pub commit: String,
	/// SHA-256 of the canonical toolchain manifest, 64 lowercase hexadecimal digits.
	pub toolchain_manifest_sha256: String,
}

impl EngineRef {
	/// Builds a reference, validating the commit and the hash.
	///
	/// # Errors
	///
	/// Returns [`EngineError::UnknownEngine`] when either value is not lowercase hexadecimal of the right length.
	pub fn new(
		kind: EngineKind,
		commit: &str,
		toolchain_manifest_sha256: &str,
	) -> Result<Self, EngineError> {
		if !is_lower_hex(commit, 40) || !is_lower_hex(toolchain_manifest_sha256, 64) {
			return Err(EngineError::UnknownEngine(
				"commit must be 40 and toolchain hash 64 lowercase hex digits".into(),
			));
		}
		Ok(Self {
			kind,
			commit: commit.to_owned(),
			toolchain_manifest_sha256: toolchain_manifest_sha256.to_owned(),
		})
	}
}

/// True when `s` is exactly `len` lowercase hexadecimal digits.
pub(crate) fn is_lower_hex(s: &str, len: usize) -> bool {
	s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Context of one engine operation.
pub struct RunCtx<'a> {
	/// Receiver of the events the operation emits.
	pub sink: &'a dyn EngineEventSink,
	/// Set by the caller to cancel the operation.
	pub cancel: &'a AtomicBool,
	/// When true, any need for the network fails with `RF-NET-001`.
	pub offline: bool,
}

/// A recompilation engine driven as a separate process (SDD-030).
///
/// Every operation reports through `ctx.sink`, honours `ctx.cancel` and
/// returns exactly one outcome; no event is emitted after it returns.
pub trait Engine: Send + Sync {
	/// Identity of this engine.
	fn reference(&self) -> EngineRef;

	/// Reports the preparation state without hashing.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] when the state cannot be read.
	fn status(&self, dirs: &EngineDirs) -> Result<EngineStatus, EngineError>;

	/// Places the pinned snapshot and toolchain, verifying every hash.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] on a hash mismatch, unsafe archive, offline refusal or I/O failure.
	fn prepare(
		&self,
		req: &PrepareRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<EngineStatus, EngineError>;

	/// Re-hashes the prepared tree, emitting one result per item.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] when the engine is not prepared or a file cannot be read.
	fn verify(&self, dirs: &EngineDirs, ctx: &mut RunCtx<'_>) -> Result<VerifyReport, EngineError>;

	/// Recompiles a game, emitting stage events and writing `build-manifest.json`.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] when preconditions fail, the script fails or the build is cancelled.
	fn build(
		&self,
		req: &BuildRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<BuildOutcome, EngineError>;

	/// Starts a built game and waits for it to exit.
	///
	/// # Errors
	///
	/// Returns [`EngineError::RunFailed`] when the runner cannot start or exits non-zero.
	fn run(
		&self,
		req: &RunRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<RunOutcome, EngineError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn engine_trait_is_object_safe() {
		fn takes(_: &dyn Engine) {}
		let _ = takes;
	}

	#[test]
	fn kind_round_trips() {
		assert_eq!(EngineKind::NativeRecomp.as_str(), "native-recomp");
		assert_eq!(
			EngineKind::parse("native-recomp"),
			Some(EngineKind::NativeRecomp)
		);
		assert_eq!(EngineKind::parse("other"), None);
	}

	#[test]
	fn engine_ref_validates() {
		let c = "a".repeat(40);
		let h = "b".repeat(64);
		assert!(EngineRef::new(EngineKind::NativeRecomp, &c, &h).is_ok());
		assert!(EngineRef::new(EngineKind::NativeRecomp, "abc", &h).is_err());
		assert!(EngineRef::new(EngineKind::NativeRecomp, &c, "zz").is_err());
	}

	#[test]
	fn hex_validation_is_strict() {
		assert!(is_lower_hex("0a9f", 4));
		assert!(!is_lower_hex("0A9f", 4));
		assert!(!is_lower_hex("0a9", 4));
		assert!(!is_lower_hex("0a9g", 4));
		assert!(!is_lower_hex("0a9\u{e9}", 4));
	}
}
