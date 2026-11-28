//! `NativeRecompEngine`: the engine driven through its port script.

use std::fs;
use std::path::{Path, PathBuf};

use crate::contract::{EngineRef, RunCtx};
use crate::disc::link_into_engine_root;
use crate::error::EngineError;
use crate::events::StageName;
use crate::launcher::{Launcher, runner_relative_path};
use crate::pin::EnginePin;
use crate::process::{ProcessOutcome, SuperviseError, Supervision, supervise};
use crate::stages::BuildTracker;
use crate::types::{BuildOutcome, BuildRequest, EngineDirs};

/// The native recompilation engine, driven as a separate process.
pub struct NativeRecompEngine {
	pub(crate) pin: EnginePin,
	pub(crate) engine_ref: EngineRef,
	pub(crate) launcher: Box<dyn Launcher>,
}

/// Folders the engine script deletes and rebuilds per game, relative to the engine root.
pub(crate) fn per_game_dirs(game: &str) -> [PathBuf; 3] {
	[
		Path::new("games").join(game),
		Path::new("generated").join(game),
		Path::new("build").join(format!("native-{game}")),
	]
}

fn remove_dir_if_present(path: &Path) -> Result<(), EngineError> {
	match fs::remove_dir_all(path) {
		Ok(()) => Ok(()),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
		Err(e) => Err(EngineError::io("cleaning a per-game folder", &e)),
	}
}

impl NativeRecompEngine {
	/// Creates an engine for a validated pin and a launcher.
	///
	/// # Errors
	///
	/// Returns [`EngineError::UnknownEngine`] when the pin is invalid.
	pub fn new(pin: EnginePin, launcher: Box<dyn Launcher>) -> Result<Self, EngineError> {
		let engine_ref = pin.engine_ref()?;
		Ok(Self {
			pin,
			engine_ref,
			launcher,
		})
	}

	/// The pin this engine was created for.
	#[must_use]
	pub fn pin(&self) -> &EnginePin {
		&self.pin
	}

	/// Identity recorded in manifests.
	#[must_use]
	pub fn engine_ref(&self) -> &EngineRef {
		&self.engine_ref
	}

	/// Cheap precondition for a build: the engine tree is in place.
	fn require_prepared(dirs: &EngineDirs) -> Result<(), EngineError> {
		if dirs.engine_root.join("scripts").join("port.sh").is_file() {
			Ok(())
		} else {
			Err(EngineError::NotPrepared(
				"engine snapshot is not in place".into(),
			))
		}
	}

	/// Recompiles a game through the port script, emitting stage events.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] when the engine is not prepared, the private disc copy is
	/// invalid, the script fails or produces unexpected output, a limit is exceeded, or
	/// the build is cancelled.
	pub fn build(
		&self,
		req: &BuildRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<BuildOutcome, EngineError> {
		Self::require_prepared(dirs)?;
		req.disc.validate()?;
		let game = req.game_id.as_str();
		for rel in per_game_dirs(game) {
			if rel.starts_with("games") {
				// Remove the disc name first: never let a recursive delete touch the link target.
				match fs::remove_file(dirs.engine_root.join(&rel).join("disc.iso")) {
					Ok(()) => {}
					Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
					Err(e) => return Err(EngineError::io("removing the old disc link", &e)),
				}
			}
			remove_dir_if_present(&dirs.engine_root.join(rel))?;
		}
		link_into_engine_root(&req.disc, &dirs.engine_root, &req.game_id)?;

		let build_dir = dirs.builds_root.join(req.build_id.as_str());
		fs::create_dir_all(&build_dir)
			.map_err(|e| EngineError::io("creating build directory", &e))?;
		let scratch = dirs.cache_root.join("scratch").join(req.build_id.as_str());
		let spec = self.launcher.build_spec(req, dirs, &scratch)?;
		let pid_record = dirs
			.cache_root
			.join("locks")
			.join(format!("build-{game}.pid.json"));
		let log_path = build_dir.join("build.log");
		let sup = Supervision {
			limits: req.limits,
			log_path: Some(&log_path),
			cancel: ctx.cancel,
			pid_record: Some(&pid_record),
		};
		let mut tracker = BuildTracker::new(ctx.sink);
		let result = supervise(&spec, &sup, &mut |_| {}, &mut |stream, line| {
			tracker.on_line(stream, line);
		});
		// Scratch is per job; failing to remove it only wastes space.
		let _ = fs::remove_dir_all(&scratch);

		let failure = classify_outcome(result, &mut tracker, dirs, game);
		if let Some(err) = failure {
			// A failed build may have damaged the private copy; check it before reporting.
			if matches!(err, EngineError::BuildFailed { .. }) {
				req.disc.verify_hash()?;
			}
			return Err(err);
		}
		Ok(BuildOutcome {
			manifest_path: build_dir.join("build-manifest.json"),
			warnings: tracker.warnings,
		})
	}
}

/// Maps the supervised outcome of a build script to the error it represents, if any.
fn classify_outcome(
	result: Result<ProcessOutcome, SuperviseError>,
	tracker: &mut BuildTracker<'_>,
	dirs: &EngineDirs,
	game: &str,
) -> Option<EngineError> {
	match result {
		Ok(out) if out.exit_code == Some(0) => {
			tracker.finish_ok();
			if !tracker.stage_done(StageName::Build) {
				Some(EngineError::UnexpectedOutput(
					"the script exited without finishing stage 6".into(),
				))
			} else if !dirs
				.engine_root
				.join("build")
				.join(format!("native-{game}"))
				.join(
					Path::new(&runner_relative_path())
						.file_name()
						.unwrap_or_default(),
				)
				.is_file()
			{
				Some(EngineError::UnexpectedOutput(
					"the runner executable is missing after a successful build".into(),
				))
			} else {
				None
			}
		}
		Ok(out) => {
			let stage = tracker.finish_failed();
			Some(EngineError::BuildFailed {
				stage,
				detail: match out.exit_code {
					Some(c) => format!("script exited with code {c}"),
					None => "script was terminated by a signal".into(),
				},
			})
		}
		Err(SuperviseError::Cancelled) => {
			tracker.finish_failed();
			Some(EngineError::Cancelled)
		}
		Err(SuperviseError::WallClock(d)) => {
			tracker.finish_failed();
			Some(EngineError::LimitExceeded(format!(
				"build exceeded {} s of wall-clock time",
				d.as_secs()
			)))
		}
		Err(SuperviseError::LogBudget(n)) => {
			tracker.finish_failed();
			Some(EngineError::LimitExceeded(format!(
				"build output exceeded {n} bytes"
			)))
		}
		Err(SuperviseError::Spawn(d)) => Some(EngineError::BuildFailed {
			stage: None,
			detail: format!("could not start the script: {d}"),
		}),
		Err(SuperviseError::Io(d)) => Some(EngineError::Io {
			detail: d,
			out_of_space: false,
		}),
	}
}
