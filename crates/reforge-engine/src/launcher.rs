//! Building the command lines of the engine, never running them.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::EngineError;
use crate::process::ProcessSpec;
use crate::types::{BuildRequest, EngineDirs, RunRequest};

/// Runner location inside a build directory, relative, without the platform suffix.
pub const RUNNER_STEM: &str = "native/ps2run";

/// Path of the runner executable relative to a build directory.
#[must_use]
pub fn runner_relative_path() -> String {
	format!("{RUNNER_STEM}{}", std::env::consts::EXE_SUFFIX)
}

/// Toolchain directories that form the child `PATH` (SDD-030 section 8.1).
///
/// The real layout of the pinned toolchain is not known until the fork exists
/// (roadmap B-1); this is the one place to change it.
#[must_use]
pub fn toolchain_dirs(engine_root: &Path) -> Vec<PathBuf> {
	vec![engine_root.join("tools").join("portable").join("bin")]
}

/// Where the runner and the game directory of a build are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunLayout {
	/// Runner executable.
	pub runner: PathBuf,
	/// Game directory, also the working directory of the runner.
	pub game_dir: PathBuf,
}

impl RunLayout {
	/// Layout of a relocated build: `native/<runner>` and `game/` inside the build directory.
	#[must_use]
	pub fn in_build_dir(build_dir: &Path) -> Self {
		Self {
			runner: build_dir.join(runner_relative_path()),
			game_dir: build_dir.join("game"),
		}
	}
}

/// Produces the process specifications for building and running a game.
pub trait Launcher: Send + Sync {
	/// Specification of the build script invocation. `scratch` is the per-job scratch directory.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] when an argument would leave the data directory.
	fn build_spec(
		&self,
		req: &BuildRequest,
		dirs: &EngineDirs,
		scratch: &Path,
	) -> Result<ProcessSpec, EngineError>;

	/// Specification of the runner invocation for the given layout.
	///
	/// # Errors
	///
	/// Returns [`EngineError`] when an argument would leave the data directory.
	fn run_spec(
		&self,
		req: &RunRequest,
		dirs: &EngineDirs,
		layout: &RunLayout,
		scratch: &Path,
	) -> Result<ProcessSpec, EngineError>;
}

/// Game name rule of the engine script: letters, digits, `.`, `_`, `-`, no leading dot.
pub(crate) fn validate_game_name(name: &str) -> Result<(), EngineError> {
	let ok = !name.is_empty()
		&& !name.starts_with('.')
		&& name
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
	if ok {
		Ok(())
	} else {
		Err(EngineError::UnknownEngine(format!(
			"game name {name:?} is not accepted by the engine script"
		)))
	}
}

/// Fails unless `path` resolves to a location under the data directory.
pub(crate) fn ensure_under_data_dir(dirs: &EngineDirs, path: &Path) -> Result<(), EngineError> {
	let data = dirs
		.data_dir()
		.ok_or_else(|| EngineError::DiscStaging("data directory cannot be derived".into()))?;
	let data =
		fs::canonicalize(data).map_err(|e| EngineError::io("resolving data directory", &e))?;
	let real =
		fs::canonicalize(path).map_err(|e| EngineError::io("resolving argument path", &e))?;
	if real.starts_with(&data) {
		Ok(())
	} else {
		Err(EngineError::DiscStaging(
			"a path argument lies outside the data directory".into(),
		))
	}
}

/// Drives the engine through `scripts/port.sh` and the built runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortScriptLauncher {
	bash: PathBuf,
}

impl PortScriptLauncher {
	/// Creates a launcher that runs the script with the given bash executable.
	#[must_use]
	pub fn new(bash: PathBuf) -> Self {
		Self { bash }
	}
}

impl Launcher for PortScriptLauncher {
	fn build_spec(
		&self,
		req: &BuildRequest,
		dirs: &EngineDirs,
		scratch: &Path,
	) -> Result<ProcessSpec, EngineError> {
		validate_game_name(req.game_id.as_str())?;
		ensure_under_data_dir(dirs, req.disc.path())?;
		let mut args: Vec<OsString> = vec![
			"scripts/port.sh".into(),
			req.game_id.as_str().into(),
			req.disc.path().as_os_str().to_owned(),
			"--native-only".into(),
		];
		if let Some(n) = req.options.frames {
			args.extend(["--frames".into(), n.to_string().into()]);
		}
		if let Some(n) = req.options.rounds {
			args.extend(["--rounds".into(), n.to_string().into()]);
		}
		if !req.options.explore {
			args.push("--no-explore".into());
		}
		Ok(ProcessSpec {
			program: self.bash.clone(),
			args,
			cwd: dirs.engine_root.clone(),
			path_dirs: toolchain_dirs(&dirs.engine_root),
			scratch: scratch.to_path_buf(),
			jobs: (req.options.jobs > 0).then_some(req.options.jobs),
			scale: None,
		})
	}

	fn run_spec(
		&self,
		req: &RunRequest,
		dirs: &EngineDirs,
		layout: &RunLayout,
		scratch: &Path,
	) -> Result<ProcessSpec, EngineError> {
		validate_game_name(req.game_id.as_str())?;
		ensure_under_data_dir(dirs, req.disc.path())?;
		let args: Vec<OsString> = vec![
			"--disc".into(),
			req.disc.path().as_os_str().to_owned(),
			"--window".into(),
			"--game-dir".into(),
			layout.game_dir.as_os_str().to_owned(),
			"--memcard".into(),
			req.memory_card.as_os_str().to_owned(),
		];
		Ok(ProcessSpec {
			program: layout.runner.clone(),
			args,
			cwd: layout.game_dir.clone(),
			path_dirs: toolchain_dirs(&dirs.engine_root),
			scratch: scratch.to_path_buf(),
			jobs: None,
			scale: Some(req.options.scale),
		})
	}
}

/// Launcher that runs the fake engine binary of the test suite instead of the script.
#[cfg(feature = "test-support")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeLauncher {
	/// Path of the `reforge-fake-engine` binary.
	pub program: PathBuf,
	/// Mode passed for builds, for example `success`.
	pub build_mode: String,
	/// Mode passed for runs, for example `run-ok`.
	pub run_mode: String,
}

#[cfg(feature = "test-support")]
impl Launcher for FakeLauncher {
	fn build_spec(
		&self,
		req: &BuildRequest,
		dirs: &EngineDirs,
		scratch: &Path,
	) -> Result<ProcessSpec, EngineError> {
		validate_game_name(req.game_id.as_str())?;
		ensure_under_data_dir(dirs, req.disc.path())?;
		let mut args: Vec<OsString> = vec![
			self.build_mode.clone().into(),
			req.game_id.as_str().into(),
			req.disc.path().as_os_str().to_owned(),
		];
		if let Some(n) = req.options.frames {
			args.extend(["--frames".into(), n.to_string().into()]);
		}
		Ok(ProcessSpec {
			program: self.program.clone(),
			args,
			cwd: dirs.engine_root.clone(),
			path_dirs: toolchain_dirs(&dirs.engine_root),
			scratch: scratch.to_path_buf(),
			jobs: (req.options.jobs > 0).then_some(req.options.jobs),
			scale: None,
		})
	}

	fn run_spec(
		&self,
		req: &RunRequest,
		dirs: &EngineDirs,
		layout: &RunLayout,
		scratch: &Path,
	) -> Result<ProcessSpec, EngineError> {
		validate_game_name(req.game_id.as_str())?;
		ensure_under_data_dir(dirs, req.disc.path())?;
		Ok(ProcessSpec {
			program: self.program.clone(),
			args: vec![
				self.run_mode.clone().into(),
				req.memory_card.as_os_str().to_owned(),
			],
			cwd: layout.game_dir.clone(),
			path_dirs: toolchain_dirs(&dirs.engine_root),
			scratch: scratch.to_path_buf(),
			jobs: None,
			scale: Some(req.options.scale),
		})
	}
}
