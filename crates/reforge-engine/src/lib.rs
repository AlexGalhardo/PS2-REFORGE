//! Engine contract: the `Engine` trait and parsing of engine output.

mod stage;

pub use stage::StageLine;

use std::fmt;
use std::path::PathBuf;

use reforge_disc::GameId;

/// Error reported by an engine implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
	/// The engine and its toolchain are not prepared (exit code 20).
	NotPrepared,
	/// The build failed (exit code 21).
	BuildFailed(String),
	/// The built game exited abnormally (exit code 22).
	RunFailed(String),
}

impl fmt::Display for EngineError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::NotPrepared => f.write_str("engine is not prepared"),
			Self::BuildFailed(m) => write!(f, "engine build failed: {m}"),
			Self::RunFailed(m) => write!(f, "engine run failed: {m}"),
		}
	}
}

impl std::error::Error for EngineError {}

/// Input of an engine build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildRequest {
	/// Game being built.
	pub game_id: GameId,
	/// Disc image, opened read-only.
	pub disc_path: PathBuf,
	/// Directory receiving the build output.
	pub output_dir: PathBuf,
}

/// Input of an engine run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
	/// Directory of the build to start.
	pub build_dir: PathBuf,
	/// Disc image path handed to the built game.
	pub disc_path: PathBuf,
	/// Memory card path.
	pub memory_card_path: PathBuf,
}

/// A recompilation engine driven as a separate process.
///
/// The progress callback receives each parsed stage line while a build runs.
pub trait Engine {
	/// Engine kind, for example `native-recomp`.
	fn kind(&self) -> &str;

	/// Whether the pinned engine and toolchain are ready to use.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] if the state cannot be determined.
	fn is_prepared(&self) -> Result<bool, EngineError>;

	/// Places the pinned engine snapshot and toolchain, verifying checksums.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] if preparation fails.
	fn prepare(&mut self) -> Result<(), EngineError>;

	/// Recompiles a game, reporting stages through `on_stage`.
	///
	/// # Errors
	///
	/// Returns [`EngineError::NotPrepared`] or [`EngineError::BuildFailed`].
	fn build(
		&mut self,
		request: &BuildRequest,
		on_stage: &mut dyn FnMut(&StageLine),
	) -> Result<(), EngineError>;

	/// Starts a built game and waits for it to exit.
	///
	/// # Errors
	///
	/// Returns [`EngineError::RunFailed`] if the game exits abnormally.
	fn run(&mut self, request: &RunRequest) -> Result<(), EngineError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Fake {
		prepared: bool,
	}

	impl Engine for Fake {
		fn kind(&self) -> &'static str {
			"fake"
		}
		fn is_prepared(&self) -> Result<bool, EngineError> {
			Ok(self.prepared)
		}
		fn prepare(&mut self) -> Result<(), EngineError> {
			self.prepared = true;
			Ok(())
		}
		fn build(
			&mut self,
			_request: &BuildRequest,
			on_stage: &mut dyn FnMut(&StageLine),
		) -> Result<(), EngineError> {
			if !self.prepared {
				return Err(EngineError::NotPrepared);
			}
			for l in ["== [1/6] disc", "noise", "== [2/6] executable"] {
				if let Some(s) = StageLine::parse(l) {
					on_stage(&s);
				}
			}
			Ok(())
		}
		fn run(&mut self, _request: &RunRequest) -> Result<(), EngineError> {
			Err(EngineError::RunFailed("fake".into()))
		}
	}

	#[test]
	fn trait_is_object_safe_and_drives_stage_callback() {
		let mut engine: Box<dyn Engine> = Box::new(Fake { prepared: false });
		let request = BuildRequest {
			game_id: GameId::new("SLUS-21672").unwrap(),
			disc_path: "disc.iso".into(),
			output_dir: "out".into(),
		};
		let mut seen = Vec::new();
		assert_eq!(
			engine.build(&request, &mut |s| seen.push(s.index)),
			Err(EngineError::NotPrepared)
		);
		engine.prepare().unwrap();
		assert!(engine.is_prepared().unwrap());
		engine.build(&request, &mut |s| seen.push(s.index)).unwrap();
		assert_eq!(seen, [1, 2]);
		assert_eq!(engine.kind(), "fake");
	}
}
