//! Building the command lines of the engine, never running them.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::EngineError;
use crate::process::ProcessSpec;
use crate::types::{Backend, BuildRequest, EngineDirs, RunRequest};

/// Runner location inside a build directory, relative, without the platform suffix.
pub const RUNNER_STEM: &str = "native/ps2run";

/// Path of the runner executable relative to a build directory.
#[must_use]
pub fn runner_relative_path() -> String {
	format!("{RUNNER_STEM}{}", std::env::consts::EXE_SUFFIX)
}

/// Directories of the portable toolchain relative to `tools/portable`, in the order of the
/// engine's own `env.ps1` (`scripts/portable.ps1` at the pinned commit).
const TOOLCHAIN_DIRS: [&[&str]; 7] = [
	&["llvm-mingw", "bin"],
	&["cmake", "bin"],
	&["ninja"],
	&["python"],
	&["mingit", "cmd"],
	&["mingit", "usr", "bin"],
	&["busybox"],
];

/// Where the engine's portable script puts the toolchain.
pub(crate) fn portable_dir(engine_root: &Path) -> PathBuf {
	engine_root.join("tools").join("portable")
}

/// The seven toolchain directories of the child `PATH` (SDD-030 section 8.1), in the order of
/// the engine's `env.ps1`. See [`child_path_dirs`] for the whole list a child gets.
#[must_use]
pub fn toolchain_dirs(engine_root: &Path) -> Vec<PathBuf> {
	let base = portable_dir(engine_root);
	TOOLCHAIN_DIRS
		.iter()
		.map(|parts| parts.iter().fold(base.clone(), |p, part| p.join(part)))
		.collect()
}

/// The bash program of the portable toolchain (`MinGit`), used on Windows.
#[must_use]
pub fn bash_path(engine_root: &Path) -> PathBuf {
	portable_dir(engine_root)
		.join("mingit")
		.join("usr")
		.join("bin")
		.join("bash.exe")
}

/// `PATH` of every engine child: the toolchain directories, then, on Windows, only the
/// operating system's `System32` as the engine's `env.ps1` does.
#[must_use]
pub fn child_path_dirs(engine_root: &Path) -> Vec<PathBuf> {
	let mut dirs = toolchain_dirs(engine_root);
	if cfg!(windows)
		&& let Some(root) = std::env::var_os("SystemRoot")
			.map(PathBuf::from)
			.filter(|p| p.is_absolute())
	{
		dirs.push(root.join("System32"));
	}
	dirs
}

/// Commands of the engine's two set-up scripts. Arguments are fixed: nothing the caller
/// passes reaches them, and `--native-only` is always present (without it `setup.sh` clones
/// a toolchain from the network that no pin covers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupScripts {
	powershell: PathBuf,
	bash: Option<PathBuf>,
}

impl SetupScripts {
	/// `powershell` runs the portable script; `bash` runs the setup script, or the `MinGit` bash
	/// of the engine's own toolchain when `None`.
	#[must_use]
	pub fn new(powershell: PathBuf, bash: Option<PathBuf>) -> Self {
		Self { powershell, bash }
	}

	/// `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\portable.ps1 -Dir
	/// <tools/portable> -KeepArchives -ForApp`. The bypass applies to this one process and the
	/// script comes from the verified snapshot.
	#[must_use]
	pub fn portable_spec(&self, engine_root: &Path, scratch: &Path) -> ProcessSpec {
		let args: Vec<OsString> = vec![
			"-NoProfile".into(),
			"-ExecutionPolicy".into(),
			"Bypass".into(),
			"-File".into(),
			r"scripts\portable.ps1".into(),
			"-Dir".into(),
			portable_dir(engine_root).into_os_string(),
			"-KeepArchives".into(),
			"-ForApp".into(),
		];
		ProcessSpec {
			program: self.powershell.clone(),
			args,
			cwd: engine_root.to_path_buf(),
			path_dirs: child_path_dirs(engine_root),
			scratch: scratch.to_path_buf(),
			jobs: None,
			scale: None,
			gpu_backend: None,
			settings_snapshot: None,
		}
	}

	/// `bash scripts/setup.sh --native-only`.
	#[must_use]
	pub fn setup_spec(&self, engine_root: &Path, scratch: &Path) -> ProcessSpec {
		let args: Vec<OsString> = vec!["scripts/setup.sh".into(), "--native-only".into()];
		ProcessSpec {
			program: self.bash.clone().unwrap_or_else(|| bash_path(engine_root)),
			args,
			cwd: engine_root.to_path_buf(),
			path_dirs: child_path_dirs(engine_root),
			scratch: scratch.to_path_buf(),
			jobs: None,
			scale: None,
			gpu_backend: None,
			settings_snapshot: None,
		}
	}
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

/// Refuses a back end the pinned runner cannot use, before any process starts. The runner knows
/// Direct3D 12 and Vulkan only (`docs/engine/runner-options.md`); it ignores any other value
/// silently, so the check is made here. The message holds no path and no value from the user.
pub(crate) fn ensure_backend_supported(backend: Backend) -> Result<(), EngineError> {
	match backend {
		Backend::Auto | Backend::Dx12 | Backend::Vulkan => Ok(()),
		Backend::Metal => Err(EngineError::RunFailed(
			"the graphics back end is not supported by the runner".into(),
		)),
	}
}

/// The value of `PS2_GPU_BACKEND` for a back end, from the typed choice only. `Auto` sets nothing, so
/// the runner uses its own default. `Metal` has none: `ensure_backend_supported` refuses it first.
fn gpu_backend_value(backend: Backend) -> Option<&'static str> {
	match backend {
		Backend::Dx12 => Some("dx12"),
		Backend::Vulkan => Some("vulkan"),
		Backend::Auto | Backend::Metal => None,
	}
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
	bash: Option<PathBuf>,
}

impl PortScriptLauncher {
	/// Creates a launcher that runs the script with the given bash executable.
	#[must_use]
	pub fn new(bash: PathBuf) -> Self {
		Self { bash: Some(bash) }
	}

	/// Creates a launcher that runs the script with the bash of the engine's own portable
	/// toolchain (`tools/portable/mingit/usr/bin/bash.exe`).
	#[must_use]
	pub fn in_toolchain() -> Self {
		Self { bash: None }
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
			program: self
				.bash
				.clone()
				.unwrap_or_else(|| bash_path(&dirs.engine_root)),
			args,
			cwd: dirs.engine_root.clone(),
			path_dirs: child_path_dirs(&dirs.engine_root),
			scratch: scratch.to_path_buf(),
			jobs: (req.options.jobs > 0).then_some(req.options.jobs),
			scale: None,
			gpu_backend: None,
			settings_snapshot: None,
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
		ensure_backend_supported(req.options.backend)?;
		let args: Vec<OsString> = vec![
			"--disc".into(),
			req.disc.path().as_os_str().to_owned(),
			// `--fullscreen` also opens the window, so it replaces `--window`.
			if req.options.fullscreen {
				"--fullscreen"
			} else {
				"--window"
			}
			.into(),
			"--game-dir".into(),
			layout.game_dir.as_os_str().to_owned(),
			"--memcard".into(),
			req.memory_card.as_os_str().to_owned(),
		];
		Ok(ProcessSpec {
			program: layout.runner.clone(),
			args,
			cwd: layout.game_dir.clone(),
			path_dirs: child_path_dirs(&dirs.engine_root),
			scratch: scratch.to_path_buf(),
			jobs: None,
			scale: Some(req.options.scale),
			gpu_backend: gpu_backend_value(req.options.backend),
			settings_snapshot: req.settings_snapshot.clone(),
		})
	}
}

/// Launcher that runs the fake engine binary of the test suite instead of the script.
#[cfg(feature = "test-support")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeLauncher {
	/// Path of the `reforgeon-fake-engine` binary.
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
			path_dirs: child_path_dirs(&dirs.engine_root),
			scratch: scratch.to_path_buf(),
			jobs: (req.options.jobs > 0).then_some(req.options.jobs),
			scale: None,
			gpu_backend: None,
			settings_snapshot: None,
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
		ensure_backend_supported(req.options.backend)?;
		let mut args: Vec<OsString> = vec![
			self.run_mode.clone().into(),
			req.memory_card.as_os_str().to_owned(),
		];
		if req.options.fullscreen {
			args.push("--fullscreen".into());
		}
		Ok(ProcessSpec {
			program: self.program.clone(),
			args,
			cwd: layout.game_dir.clone(),
			path_dirs: child_path_dirs(&dirs.engine_root),
			scratch: scratch.to_path_buf(),
			jobs: None,
			scale: Some(req.options.scale),
			gpu_backend: gpu_backend_value(req.options.backend),
			settings_snapshot: req.settings_snapshot.clone(),
		})
	}
}
