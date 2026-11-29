//! Request, outcome and status types of the engine contract.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use reforgeon_disc::GameId;

use crate::contract::{EngineRef, is_lower_hex};

/// Error from parsing a [`BuildId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildIdError(String);

impl fmt::Display for BuildIdError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "invalid build id: {}", self.0)
	}
}

impl std::error::Error for BuildIdError {}

/// Identity of one build: `bld-<yyyymmddThhmmssZ>-<8 hex>` (SDD-000).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BuildId(String);

fn valid_utc_stamp(s: &str) -> bool {
	let b = s.as_bytes();
	if b.len() != 16 || b[8] != b'T' || b[15] != b'Z' {
		return false;
	}
	let num = |r: std::ops::Range<usize>| -> Option<u32> {
		let part = s.get(r)?;
		if part.bytes().all(|c| c.is_ascii_digit()) {
			part.parse().ok()
		} else {
			None
		}
	};
	let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
		num(0..4),
		num(4..6),
		num(6..8),
		num(9..11),
		num(11..13),
		num(13..15),
	) else {
		return false;
	};
	year >= 1970
		&& (1..=12).contains(&month)
		&& (1..=31).contains(&day)
		&& hour < 24
		&& minute < 60
		&& second < 60
}

impl BuildId {
	/// Builds an identifier from a UTC timestamp `yyyymmddThhmmssZ` and the 40-digit engine commit.
	///
	/// # Errors
	///
	/// Returns [`BuildIdError`] when either part is malformed.
	pub fn from_parts(utc: &str, commit: &str) -> Result<Self, BuildIdError> {
		if !valid_utc_stamp(utc) {
			return Err(BuildIdError(format!("bad timestamp {utc:?}")));
		}
		if !is_lower_hex(commit, 40) {
			return Err(BuildIdError(
				"commit must be 40 lowercase hex digits".into(),
			));
		}
		let short = commit.get(..8).unwrap_or_default();
		Ok(Self(format!("bld-{utc}-{short}")))
	}

	/// Parses the textual form.
	///
	/// # Errors
	///
	/// Returns [`BuildIdError`] when the text is not a valid identifier.
	pub fn parse(s: &str) -> Result<Self, BuildIdError> {
		let rest = s
			.strip_prefix("bld-")
			.ok_or_else(|| BuildIdError("missing bld- prefix".into()))?;
		let (stamp, short) = rest
			.split_once('-')
			.ok_or_else(|| BuildIdError("missing commit part".into()))?;
		if !valid_utc_stamp(stamp) {
			return Err(BuildIdError(format!("bad timestamp {stamp:?}")));
		}
		if !is_lower_hex(short, 8) {
			return Err(BuildIdError(
				"commit part must be 8 lowercase hex digits".into(),
			));
		}
		Ok(Self(s.to_owned()))
	}

	/// Textual form.
	#[must_use]
	pub fn as_str(&self) -> &str {
		&self.0
	}

	/// UTC timestamp part, `yyyymmddThhmmssZ`.
	#[must_use]
	pub fn utc_stamp(&self) -> &str {
		self.0.get(4..20).unwrap_or_default()
	}
}

impl fmt::Display for BuildId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

/// Directories an engine works in; all under the data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineDirs {
	/// `engine/<commit>/`.
	pub engine_root: PathBuf,
	/// `builds/<GameId>/`.
	pub builds_root: PathBuf,
	/// `cache/`.
	pub cache_root: PathBuf,
	/// `logs/`.
	pub logs_root: PathBuf,
}

impl EngineDirs {
	/// Data directory, derived as the parent of `builds/`.
	#[must_use]
	pub fn data_dir(&self) -> Option<&Path> {
		self.builds_root.parent()?.parent()
	}
}

/// Limits applied to every child process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessLimits {
	/// Wall-clock budget.
	pub wall_clock: Duration,
	/// Log byte budget.
	pub log_bytes: u64,
}

impl Default for ProcessLimits {
	fn default() -> Self {
		Self {
			wall_clock: Duration::from_hours(1),
			log_bytes: 64 * 1024 * 1024,
		}
	}
}

/// A read-only copy of a disc image owned by the project.
///
/// The only way to put a disc path in a request; see [`PrivateDisc::adopt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateDisc {
	pub(crate) path: PathBuf,
	pub(crate) size_bytes: u64,
	pub(crate) sha256: String,
	pub(crate) modified: Option<SystemTime>,
}

impl PrivateDisc {
	/// Path of the private copy.
	#[must_use]
	pub fn path(&self) -> &Path {
		&self.path
	}

	/// SHA-256 of the image, lowercase hexadecimal.
	#[must_use]
	pub fn sha256(&self) -> &str {
		&self.sha256
	}

	/// Size in bytes recorded when the copy was adopted.
	#[must_use]
	pub fn size_bytes(&self) -> u64 {
		self.size_bytes
	}
}

/// Options of one build; only what the user asked for is passed to the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOptions {
	/// Compiler parallelism; 0 keeps the engine default.
	pub jobs: u32,
	/// Skip the browser build (always true for this engine).
	pub native_only: bool,
	/// Exploration frames per round.
	pub frames: Option<u32>,
	/// Maximum exploration rounds.
	pub rounds: Option<u32>,
	/// Whether to explore.
	pub explore: bool,
}

impl Default for BuildOptions {
	fn default() -> Self {
		Self {
			jobs: 0,
			native_only: true,
			frames: None,
			rounds: None,
			explore: true,
		}
	}
}

/// Input of an engine build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildRequest {
	/// Game being built.
	pub game_id: GameId,
	/// Identity of this build.
	pub build_id: BuildId,
	/// Private copy of the disc image.
	pub disc: PrivateDisc,
	/// Build options.
	pub options: BuildOptions,
	/// Process limits.
	pub limits: ProcessLimits,
}

/// Graphics backend preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
	/// Direct3D 12.
	Dx12,
	/// Vulkan.
	Vulkan,
	/// Metal.
	Metal,
	/// Engine's choice.
	Auto,
}

/// Options of one run (`docs/engine/runner-options.md`). `scale` is passed as `PS2_SCALE`
/// (the runner limits it to 1 to 4) and `fullscreen` as `--fullscreen`. `backend` is carried
/// but not passed yet: the runner takes it from `PS2_GPU_BACKEND`, and `Metal` is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOptions {
	/// Backend preference.
	pub backend: Backend,
	/// Resolution scale, exported as `PS2_SCALE`.
	pub scale: u32,
	/// Fullscreen preference.
	pub fullscreen: bool,
}

impl Default for RunOptions {
	fn default() -> Self {
		Self {
			backend: Backend::Auto,
			scale: 1,
			fullscreen: false,
		}
	}
}

/// File name of the settings snapshot inside `games/<GameId>/`.
pub const SETTINGS_SNAPSHOT_FILE: &str = "runtime-settings.json";

/// Input of an engine run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
	/// Game to run.
	pub game_id: GameId,
	/// Build to run.
	pub build_id: BuildId,
	/// Private copy of the disc image.
	pub disc: PrivateDisc,
	/// Memory card file, under `games/<GameId>/saves/`.
	pub memory_card: PathBuf,
	/// Run options.
	pub options: RunOptions,
	/// Effective-settings snapshot of the in-game menu (`games/<GameId>/runtime-settings.json`),
	/// passed to the runner as the `REFORGEON_SETTINGS_SNAPSHOT` environment variable. A run
	/// without it has no overlay channel: the output tap stays off.
	pub settings_snapshot: Option<PathBuf>,
}

/// Result of a successful build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOutcome {
	/// Path of `build-manifest.json`.
	pub manifest_path: PathBuf,
	/// Non-fatal observations.
	pub warnings: Vec<String>,
}

/// Result of a run that exited zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutcome {
	/// Exit code.
	pub exit_code: Option<i32>,
	/// Wall time.
	pub duration_ms: u64,
}

/// Input of `prepare`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrepareRequest {
	/// Refuse any network use (also implied by `RunCtx::offline`).
	pub offline: bool,
}

/// Preparation state of an engine directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
	/// Nothing is placed.
	NotPrepared,
	/// Something is placed but the record is missing or stale.
	Partial,
	/// Record matches the pin and files are present.
	Prepared,
	/// Prepared once; files are now missing or modified.
	Drifted,
}

/// Result of `status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineStatus {
	/// State.
	pub state: EngineState,
	/// Identity this engine is pinned to.
	pub engine_ref: EngineRef,
	/// Whether the recorded translator tools exist.
	pub tools_ok: bool,
}

/// Result of `verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyReport {
	/// True when every item matched.
	pub ok: bool,
	/// Items that did not match.
	pub mismatches: Vec<String>,
}

#[cfg(test)]
mod tests {
	use super::*;

	const COMMIT: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";

	#[test]
	fn build_id_round_trips() {
		let id = BuildId::from_parts("20261128T140307Z", COMMIT).unwrap();
		assert_eq!(id.as_str(), "bld-20261128T140307Z-a1b2c3d4");
		assert_eq!(id.to_string(), "bld-20261128T140307Z-a1b2c3d4");
		assert_eq!(id.utc_stamp(), "20261128T140307Z");
		assert_eq!(BuildId::parse(id.as_str()).unwrap(), id);
	}

	#[test]
	fn build_id_rejects_bad_parts() {
		for utc in [
			"",
			"20261128T140307",
			"20261328T140307Z",
			"20261128T250307Z",
			"20261128T146007Z",
			"2026112aT140307Z",
			"20261128 140307Z",
			"19691128T140307Z",
		] {
			assert!(BuildId::from_parts(utc, COMMIT).is_err(), "{utc}");
		}
		for commit in [
			"",
			"a1b2c3d4",
			"A1B2C3D4E5F60718293A4B5C6D7E8F9012345678",
			"g1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
		] {
			assert!(
				BuildId::from_parts("20261128T140307Z", commit).is_err(),
				"{commit}"
			);
		}
		for s in [
			"",
			"bld-",
			"bld-20261128T140307Z",
			"bld-20261128T140307Z-a1b2c3d",
			"bld-20261128T140307Z-a1b2c3dg",
			"bld-20261128T140307Z-A1B2C3D4",
			"xyz-20261128T140307Z-a1b2c3d4",
			"bld-20261128T140307Z-a1b2c3d4-x",
		] {
			assert!(BuildId::parse(s).is_err(), "{s}");
		}
	}

	#[test]
	fn limits_default_to_sixty_minutes_and_64_mib() {
		let l = ProcessLimits::default();
		assert_eq!(l.wall_clock, Duration::from_secs(3600));
		assert_eq!(l.log_bytes, 64 * 1024 * 1024);
	}

	#[test]
	fn data_dir_is_two_levels_above_the_game_builds() {
		let dirs = EngineDirs {
			engine_root: "d/engine/x".into(),
			builds_root: PathBuf::from("d").join("builds").join("SCUS-97481"),
			cache_root: "d/cache".into(),
			logs_root: "d/logs".into(),
		};
		assert_eq!(dirs.data_dir(), Some(Path::new("d")));
	}

	#[test]
	fn option_defaults_are_conservative() {
		let b = BuildOptions::default();
		assert!(b.native_only && b.explore);
		assert_eq!((b.jobs, b.frames, b.rounds), (0, None, None));
		assert_eq!(RunOptions::default().backend, Backend::Auto);
	}
}
