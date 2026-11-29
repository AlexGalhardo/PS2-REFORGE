//! `NativeRecompEngine`: the engine driven through its port script.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use crate::contract::{Engine, EngineRef, RunCtx};
use crate::disc::link_into_engine_root;
use crate::error::EngineError;
use crate::events::{EngineEvent, StageName};
use crate::launcher::{
	Launcher, PortScriptLauncher, RunLayout, SetupScripts, runner_relative_path,
};
use crate::manifest::{BuildEnd, MANIFEST_FILE, finalize_outputs, write_manifest};
use crate::pin::{EnginePin, PinSet};
use crate::prepare::{ArtifactSource, CurlSource, Extractor, SystemTarExtractor};
use crate::prepared::{compute_status, read_record, verify_tree};
use crate::process::{
	LogOverflow, OverlayHook, ProcessOutcome, SinkOverlay, SuperviseError, Supervision, supervise,
	supervise_with_overlay,
};
use crate::stages::BuildTracker;
use crate::types::{
	BuildOutcome, BuildRequest, EngineDirs, EngineState, EngineStatus, PrepareRequest,
	ProcessLimits, RunOutcome, RunRequest, VerifyReport,
};

/// The native recompilation engine, driven as a separate process.
pub struct NativeRecompEngine {
	pub(crate) pin: EnginePin,
	pub(crate) engine_ref: EngineRef,
	pub(crate) launcher: Box<dyn Launcher>,
	pub(crate) source: Box<dyn ArtifactSource>,
	pub(crate) extractor: Box<dyn Extractor>,
	/// The engine's own set-up scripts; `None` unpacks toolchain archives in this crate
	/// (the fake engines of the test suite).
	pub(crate) scripts: Option<SetupScripts>,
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

/// Locations a helper program is taken from; never the working directory, the extraction
/// destination or a `PATH` search. System32 is excluded for `bash` (it is the WSL launcher).
fn trusted_candidates(name: &str) -> Vec<PathBuf> {
	let mut out = Vec::new();
	if cfg!(windows) {
		let env_dir = |var: &str| {
			std::env::var_os(var)
				.map(PathBuf::from)
				.filter(|p| p.is_absolute())
		};
		if name == "bash" {
			for var in ["ProgramFiles", "ProgramW6432"] {
				if let Some(pf) = env_dir(var) {
					out.push(pf.join("Git").join("bin").join("bash.exe"));
					out.push(pf.join("Git").join("usr").join("bin").join("bash.exe"));
				}
			}
		} else if name == "powershell" {
			if let Some(root) = env_dir("SystemRoot") {
				out.push(
					root.join("System32")
						.join("WindowsPowerShell")
						.join("v1.0")
						.join("powershell.exe"),
				);
			}
		} else if let Some(root) = env_dir("SystemRoot") {
			out.push(root.join("System32").join(format!("{name}.exe")));
		}
	} else {
		for dir in ["/usr/bin", "/bin", "/usr/local/bin"] {
			out.push(Path::new(dir).join(name));
		}
	}
	out
}

/// First existing candidate, else the first one (absolute, so a missing tool is a clear
/// start failure and never a search). `None` when no trusted location is known: inventing
/// a path would point at a folder another local account may be able to create.
fn resolve_in(candidates: &[PathBuf]) -> Option<PathBuf> {
	candidates
		.iter()
		.find(|c| c.is_file())
		.or_else(|| candidates.first())
		.cloned()
}

/// Absolute path of a helper program (`curl`, `tar`, `bash`) from the trusted locations.
///
/// # Errors
///
/// Returns [`EngineError::NotPrepared`] when no trusted location is known (for example
/// `SystemRoot` or `ProgramFiles` is unset or relative).
pub(crate) fn trusted_program(name: &str) -> Result<PathBuf, EngineError> {
	resolve_in(&trusted_candidates(name)).ok_or_else(|| {
		EngineError::NotPrepared(format!("no trusted location is known for the {name} tool"))
	})
}

impl NativeRecompEngine {
	/// Creates an engine for a validated pin and a launcher, using the system `curl` and
	/// `tar` to obtain and unpack archives.
	///
	/// # Errors
	///
	/// Returns [`EngineError::UnknownEngine`] when the pin is invalid, and
	/// [`EngineError::NotPrepared`] when no trusted location is known for `curl` or `tar`.
	pub fn new(pin: EnginePin, launcher: Box<dyn Launcher>) -> Result<Self, EngineError> {
		Self::with_parts(
			pin,
			launcher,
			Box::new(CurlSource::new(trusted_program("curl")?)),
			Box::new(SystemTarExtractor::new(trusted_program("tar")?)),
		)
	}

	/// Creates an engine with explicit artifact source and extractor.
	///
	/// # Errors
	///
	/// Returns [`EngineError::UnknownEngine`] when the pin is invalid.
	pub fn with_parts(
		pin: EnginePin,
		launcher: Box<dyn Launcher>,
		source: Box<dyn ArtifactSource>,
		extractor: Box<dyn Extractor>,
	) -> Result<Self, EngineError> {
		let engine_ref = pin.engine_ref()?;
		Ok(Self {
			pin,
			engine_ref,
			launcher,
			source,
			extractor,
			scripts: None,
		})
	}

	/// Prepares through the engine's own scripts instead of unpacking toolchain archives here:
	/// archives are verified, seeded under `downloads/`, then `scripts/portable.ps1` and
	/// `scripts/setup.sh --native-only` install them with no network use.
	#[must_use]
	pub fn with_scripts(mut self, scripts: SetupScripts) -> Self {
		self.scripts = Some(scripts);
		self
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

	/// Reports the preparation state without hashing.
	///
	/// # Errors
	///
	/// Returns [`EngineError::Io`] when the engine directory cannot be read.
	pub fn status(&self, dirs: &EngineDirs) -> Result<EngineStatus, EngineError> {
		compute_status(&dirs.engine_root, &self.engine_ref)
	}

	/// Re-hashes the recorded tree, emitting one `VerifyResult` per item.
	///
	/// A failing check leaves a marker so that `status` reports `Drifted` until
	/// `prepare` repairs the tree.
	///
	/// # Errors
	///
	/// Returns [`EngineError::NotPrepared`] without a record and [`EngineError::Cancelled`]
	/// when cancelled.
	pub fn verify(
		&self,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<VerifyReport, EngineError> {
		verify_tree(&dirs.engine_root, ctx)
	}

	/// Cheap precondition of build and run: the record matches this engine and the tree is intact.
	fn require_prepared(&self, dirs: &EngineDirs) -> Result<(), EngineError> {
		if let Some(rec) = read_record(&dirs.engine_root)?
			&& rec.engine_ref.commit != self.engine_ref.commit
		{
			return Err(EngineError::UnknownEngine(
				"the prepared commit differs from the requested one".into(),
			));
		}
		match self.status(dirs)?.state {
			EngineState::Prepared => Ok(()),
			EngineState::NotPrepared => Err(EngineError::NotPrepared(
				"the engine has not been prepared".into(),
			)),
			EngineState::Partial => Err(EngineError::NotPrepared(
				"the preparation is incomplete or stale".into(),
			)),
			EngineState::Drifted => Err(EngineError::NotPrepared(
				"the engine tree no longer matches its record; prepare again".into(),
			)),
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
		self.require_prepared(dirs)?;
		req.disc.validate()?;
		let started = Instant::now();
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
			overflow: LogOverflow::Terminate,
			pid_record: Some(&pid_record),
		};
		let mut tracker = BuildTracker::new(ctx.sink);
		let result = supervise(&spec, &sup, &mut |_| {}, &mut |stream, line| {
			tracker.on_line(stream, line);
		});
		// Scratch is per job; failing to remove it only wastes space.
		let _ = fs::remove_dir_all(&scratch);

		let mut failure = classify_outcome(result, &mut tracker, dirs, game);
		let mut artifacts = None;
		if failure.is_none() {
			match finalize_outputs(&dirs.engine_root, &build_dir, game, false) {
				Ok(a) => artifacts = Some(a),
				Err(e) => failure = Some(e),
			}
		}
		let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
		if let Some(err) = failure {
			// A failed build may have damaged the private copy; check it before reporting.
			let err = match &err {
				EngineError::BuildFailed { .. } => req.disc.verify_hash().err().unwrap_or(err),
				_ => err,
			};
			// The manifest of a failed build is best effort; the error itself is the result.
			let _ = write_manifest(
				&build_dir,
				req,
				&self.engine_ref,
				&tracker,
				duration_ms,
				&BuildEnd::Failed(&err),
			);
			return Err(err);
		}
		let artifacts = artifacts.ok_or_else(|| {
			EngineError::UnexpectedOutput("build finished without outputs".into())
		})?;
		let manifest_path = write_manifest(
			&build_dir,
			req,
			&self.engine_ref,
			&tracker,
			duration_ms,
			&BuildEnd::Succeeded(&artifacts),
		)?;
		let mut warnings = tracker.warnings;
		warnings.extend(artifacts.warnings);
		Ok(BuildOutcome {
			manifest_path,
			warnings,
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

/// Reads the manifest of a build and returns where its runner and game directory are.
fn run_layout(dirs: &EngineDirs, build_dir: &Path, game: &str) -> Result<RunLayout, EngineError> {
	let text = fs::read_to_string(build_dir.join(MANIFEST_FILE))
		.map_err(|e| EngineError::RunFailed(format!("the build has no readable manifest: {e}")))?;
	let manifest: serde_json::Value = serde_json::from_str(&text)
		.map_err(|e| EngineError::RunFailed(format!("the build manifest is invalid: {e}")))?;
	if manifest["outcome"] != "succeeded" {
		return Err(EngineError::RunFailed(
			"the build did not succeed; there is nothing to run".into(),
		));
	}
	if manifest["artifacts"]["in_place"] == true {
		let exe = manifest["artifacts"]["executable"]
			.as_str()
			.and_then(confined_executable)
			.ok_or_else(|| EngineError::RunFailed("the manifest names no runner".into()))?;
		return Ok(RunLayout {
			runner: dirs.engine_root.join(exe),
			game_dir: dirs.engine_root.join("games").join(game),
		});
	}
	Ok(RunLayout::in_build_dir(build_dir))
}

/// The executable named by an in-place manifest, only when it is a plain relative path
/// (an absolute or UNC path would replace the engine root in `join`).
fn confined_executable(exe: &str) -> Option<PathBuf> {
	let path = Path::new(exe);
	// A drive prefix or a backslash is a plain component on Unix, so reject them by name:
	// the manifest must hold the same portable relative path on every platform.
	let plain = path.components().all(|c| match c {
		Component::Normal(name) => name
			.to_str()
			.is_some_and(|n| !n.contains(':') && !n.contains('\\')),
		_ => false,
	});
	(plain && path.components().next().is_some()).then(|| path.to_path_buf())
}

/// Lexical confinement of the memory card to `<data>/games/<GameId>/saves/`.
fn confine_memory_card(dirs: &EngineDirs, game: &str, card: &Path) -> Result<(), EngineError> {
	let data = dirs
		.data_dir()
		.ok_or_else(|| EngineError::RunFailed("data directory cannot be derived".into()))?;
	let saves = data.join("games").join(game).join("saves");
	let clean = !card
		.components()
		.any(|c| matches!(c, Component::ParentDir | Component::CurDir));
	if clean && card.starts_with(&saves) && card != saves {
		Ok(())
	} else {
		Err(EngineError::RunFailed(
			"the memory card path is outside the game saves directory".into(),
		))
	}
}

/// The settings snapshot must be exactly `<data>/games/<GameId>/runtime-settings.json`: the
/// runner is handed no other path through this feature.
fn confine_snapshot(dirs: &EngineDirs, game: &str, snapshot: &Path) -> Result<(), EngineError> {
	let data = dirs
		.data_dir()
		.ok_or_else(|| EngineError::RunFailed("data directory cannot be derived".into()))?;
	let expected = data
		.join("games")
		.join(game)
		.join(crate::types::SETTINGS_SNAPSHOT_FILE);
	if snapshot == expected {
		Ok(())
	} else {
		Err(EngineError::RunFailed(
			"the settings snapshot path is not the one of this game".into(),
		))
	}
}

impl NativeRecompEngine {
	/// Starts a built game and waits for it to exit.
	///
	/// # Errors
	///
	/// Returns [`EngineError::RunFailed`] when the build is unusable, the memory card is
	/// outside the saves directory, the runner cannot start or exits non-zero, and
	/// [`EngineError::Cancelled`] when the caller cancels.
	pub fn run(
		&self,
		req: &RunRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<RunOutcome, EngineError> {
		// Before anything is read or made: a back end the runner lacks is no reason to touch the disk.
		crate::launcher::ensure_backend_supported(req.options.backend)?;
		self.require_prepared(dirs)?;
		req.disc.validate()?;
		let game = req.game_id.as_str();
		confine_memory_card(dirs, game, &req.memory_card)?;
		if let Some(snapshot) = &req.settings_snapshot {
			confine_snapshot(dirs, game, snapshot)?;
		}
		let build_dir = dirs.builds_root.join(req.build_id.as_str());
		let layout = run_layout(dirs, &build_dir, game)?;
		if !layout.runner.is_file() || !layout.game_dir.is_dir() {
			return Err(EngineError::RunFailed(
				"the runner or the game directory is missing".into(),
			));
		}
		if let Some(parent) = req.memory_card.parent() {
			fs::create_dir_all(parent)
				.map_err(|e| EngineError::io("creating the saves directory", &e))?;
		}
		let scratch = dirs
			.cache_root
			.join("scratch")
			.join(format!("run-{}", req.build_id.as_str()));
		let spec = self.launcher.run_spec(req, dirs, &layout, &scratch)?;
		let log_path = dirs
			.logs_root
			.join(format!("run-{}.log", req.build_id.as_str()));
		let pid_record = dirs
			.cache_root
			.join("locks")
			.join(format!("run-{game}.pid.json"));
		let sup = Supervision {
			limits: ProcessLimits {
				wall_clock: Duration::MAX,
				..ProcessLimits::default()
			},
			log_path: Some(&log_path),
			cancel: ctx.cancel,
			overflow: LogOverflow::Truncate,
			pid_record: Some(&pid_record),
		};
		let sink = ctx.sink;
		let started = Instant::now();
		// The overlay tap only exists for a run that was given a settings snapshot.
		let mut overlay = req.settings_snapshot.is_some().then_some(SinkOverlay(sink));
		let result = supervise_with_overlay(
			&spec,
			&sup,
			&mut |pid| sink.emit(EngineEvent::RunStarted { pid }),
			&mut |stream, line| {
				sink.emit(EngineEvent::Log {
					stream,
					line: line.to_owned(),
				});
			},
			overlay.as_mut().map(|o| o as &mut dyn OverlayHook),
		);
		let _ = fs::remove_dir_all(&scratch);
		let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
		match result {
			Ok(out) => {
				sink.emit(EngineEvent::RunExited {
					exit_code: out.exit_code,
					duration_ms,
				});
				if out.exit_code == Some(0) {
					Ok(RunOutcome {
						exit_code: out.exit_code,
						duration_ms,
					})
				} else {
					Err(EngineError::RunFailed(match out.exit_code {
						Some(c) => format!("the runner exited with code {c}"),
						None => "the runner was terminated by a signal".into(),
					}))
				}
			}
			Err(SuperviseError::Cancelled) => {
				sink.emit(EngineEvent::RunExited {
					exit_code: None,
					duration_ms,
				});
				Err(EngineError::Cancelled)
			}
			Err(SuperviseError::Spawn(d)) => Err(EngineError::RunFailed(format!(
				"the runner could not be started: {d}"
			))),
			Err(SuperviseError::Io(d)) => Err(EngineError::Io {
				detail: d,
				out_of_space: false,
			}),
			Err(e @ (SuperviseError::WallClock(_) | SuperviseError::LogBudget(_))) => {
				sink.emit(EngineEvent::RunExited {
					exit_code: None,
					duration_ms,
				});
				Err(EngineError::LimitExceeded(e.to_string()))
			}
		}
	}
}

impl Engine for NativeRecompEngine {
	fn reference(&self) -> EngineRef {
		self.engine_ref.clone()
	}

	fn status(&self, dirs: &EngineDirs) -> Result<EngineStatus, EngineError> {
		NativeRecompEngine::status(self, dirs)
	}

	fn prepare(
		&self,
		req: &PrepareRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<EngineStatus, EngineError> {
		NativeRecompEngine::prepare(self, req, dirs, ctx)
	}

	fn verify(&self, dirs: &EngineDirs, ctx: &mut RunCtx<'_>) -> Result<VerifyReport, EngineError> {
		NativeRecompEngine::verify(self, dirs, ctx)
	}

	fn build(
		&self,
		req: &BuildRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<BuildOutcome, EngineError> {
		NativeRecompEngine::build(self, req, dirs, ctx)
	}

	fn run(
		&self,
		req: &RunRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<RunOutcome, EngineError> {
		NativeRecompEngine::run(self, req, dirs, ctx)
	}
}

/// Picks the engine for a kind and commit; the commit must have a pin.
///
/// # Errors
///
/// Returns [`EngineError::UnknownEngine`] for an unknown kind or a commit without a pin.
pub fn engine_for(kind: &str, commit: &str, pins: &PinSet) -> Result<Box<dyn Engine>, EngineError> {
	let pin = pins.lookup(kind, commit)?.clone();
	if cfg!(windows) {
		// Windows: the engine's own scripts install the toolchain, and its MinGit bash runs the port
		// script, so no system bash is involved.
		let scripts = SetupScripts::new(trusted_program("powershell")?, None);
		return Ok(Box::new(
			NativeRecompEngine::new(pin, Box::new(PortScriptLauncher::in_toolchain()))?
				.with_scripts(scripts),
		));
	}
	Ok(Box::new(NativeRecompEngine::new(
		pin,
		Box::new(PortScriptLauncher::new(trusted_program("bash")?)),
	)?))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_in_place_executable_must_be_a_plain_relative_path() {
		for ok in ["build/native-g/runner.exe", "runner", "a/b"] {
			assert!(confined_executable(ok).is_some(), "{ok}");
		}
		for bad in [
			"",
			"..",
			"../x",
			"a/../b",
			"./x",
			"/etc/passwd",
			"C:/x/runner.exe",
			"C:runner.exe",
		] {
			assert!(confined_executable(bad).is_none(), "{bad} accepted");
		}
		#[cfg(windows)]
		for bad in [r"C:\x\runner.exe", r"\\host\share\x.exe", r"\runner.exe"] {
			assert!(confined_executable(bad).is_none(), "{bad} accepted");
		}
	}

	#[test]
	fn an_in_place_manifest_naming_an_absolute_runner_is_refused() {
		let dir = tempfile::tempdir().unwrap();
		let build = dir.path().join("build");
		fs::create_dir_all(&build).unwrap();
		let dirs = EngineDirs {
			engine_root: dir.path().join("engine"),
			builds_root: dir.path().join("data").join("builds").join("G"),
			cache_root: dir.path().join("cache"),
			logs_root: dir.path().join("logs"),
		};
		let write = |exe: &str| {
			let doc = serde_json::json!({
				"outcome": "succeeded",
				"artifacts": { "in_place": true, "executable": exe },
			});
			fs::write(build.join(MANIFEST_FILE), doc.to_string()).unwrap();
		};
		let outside = dir.path().join("outside.exe");
		write(&outside.to_string_lossy());
		assert!(run_layout(&dirs, &build, "G").is_err());
		write("build/native-G/runner.exe");
		let layout = run_layout(&dirs, &build, "G").unwrap();
		assert!(layout.runner.starts_with(&dirs.engine_root));
	}

	#[test]
	fn helper_programs_resolve_to_absolute_paths() {
		for name in ["curl", "tar", "bash"] {
			let p = trusted_program(name).unwrap();
			assert!(p.is_absolute(), "{name}: {}", p.display());
		}
	}

	#[test]
	fn windows_bash_is_never_taken_from_system32() {
		for c in trusted_candidates("bash") {
			assert!(c.is_absolute());
			assert!(
				!c.to_string_lossy()
					.to_ascii_lowercase()
					.contains("system32")
			);
		}
	}

	#[test]
	fn resolution_prefers_an_existing_file_and_never_invents_a_path() {
		let dir = tempfile::tempdir().unwrap();
		let missing = dir.path().join("missing");
		let present = dir.path().join("present");
		fs::write(&present, "").unwrap();
		assert_eq!(
			resolve_in(&[missing.clone(), present.clone()]),
			Some(present)
		);
		assert_eq!(resolve_in(std::slice::from_ref(&missing)), Some(missing));
		assert_eq!(resolve_in(&[]), None);
	}
}
