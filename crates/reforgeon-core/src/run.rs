//! The run job: start a built game on its private disc copy and wait for it to exit.
//!
//! A run holds the game lock for its whole length, so removal, build and a second run of the
//! same game are refused while it lasts. The game's `run.*` events come from the engine; the
//! pid of the game process is recorded for crash recovery.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

use reforgeon_disc::GameId;
use reforgeon_engine::{
	Backend, BuildId, Engine, EngineDirs, EngineError, RunCtx, RunOptions, RunRequest,
};
use serde_json::{Value, json};

use crate::adapters::from_engine;
use crate::analyze::GameRef;
use crate::build::{BuildManifest, private_disc};
use crate::core::{Core, Services};
use crate::engine_service::{JobSink, require_prepared};
use crate::error::{CoreError, ErrorCode, HasErrorCode};
use crate::events::LogLevel;
use crate::layout::create_private_dir;
use crate::locks::{LockGuard, LockName};
use crate::overlay_events::OverlayHandler;
use crate::runtime_settings::{SnapshotGuard, write_snapshot};
use crate::scheduler::{JobCtx, JobHandle};
use crate::state::{GameEvent, JobKind};
use crate::time::utc_now;

/// The pre-launch card check (FR-SAVE-007): an invalid card stops the run before the engine
/// can touch it, and the error names the newest backup to restore from.
fn refuse_a_bad_card(svc: &Services, game: &GameId) -> Result<(), CoreError> {
	let card = crate::saves::card::check_card(svc, game)?;
	if !card.present || card.valid {
		return Ok(());
	}
	let reason = card
		.reason
		.unwrap_or_else(|| "the card failed validation".to_owned());
	let hint = crate::saves::ops::newest_valid_backup(svc, game).map_or_else(
		|| "no backup is available".to_owned(),
		|id| format!("restore available: {id}"),
	);
	Err(CoreError::storage(
		ErrorCode::IO_VALIDATION,
		"the memory card failed validation; the game was not started",
	)
	.with_detail(format!("{reason}; {hint}")))
}

fn no_build() -> CoreError {
	CoreError::library(ErrorCode::LIB_NO_BUILD, "no successful build to run")
}

fn backend_of(name: &str) -> Backend {
	match name {
		"dx12" => Backend::Dx12,
		"vulkan" => Backend::Vulkan,
		"metal" => Backend::Metal,
		_ => Backend::Auto,
	}
}

impl Core {
	/// The run options the settings give for `game`.
	///
	/// # Errors
	/// `RF-LIB-001` when the game directory is gone; `RF-CFG-002` when `run.backend` is not
	/// available on this platform; `RF-CFG-003` when a settings file is bad.
	pub fn run_options(&self, game: &GameId) -> Result<RunOptions, CoreError> {
		let settings = &self.services.settings;
		let get = |key: &str| settings.get(key, Some(game)).map(|v| v.value);
		let backend = settings.get("run.backend", Some(game))?;
		settings.require_backend_available(&backend)?;
		Ok(RunOptions {
			backend: backend_of(backend.value.as_str().unwrap_or("auto")),
			scale: get("run.scale")?
				.as_u64()
				.and_then(|n| u32::try_from(n).ok())
				.unwrap_or(1),
			fullscreen: get("run.fullscreen")?.as_bool().unwrap_or(false),
		})
	}

	/// Runs a built game: the latest successful build, or `build` when given. An interactive
	/// job holding the game lock. The result holds `build_id`, `exit_code` and `duration_ms`.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-LIB-004` when there is no successful build to
	/// run; `RF-LIB-006` when the game's state does not allow a run. The job fails with
	/// `RF-ENGINE-001` (engine not prepared), `RF-ENGINE-006` (the game exited abnormally),
	/// `RF-LIB-007` (the image changed) or `RF-LIB-006` (the game is busy in another process).
	pub fn run(&self, game: &GameRef, build: Option<&BuildId>) -> Result<JobHandle, CoreError> {
		let svc = Arc::clone(&self.services);
		let entry = crate::analyze::resolve_entry(&svc, game)?;
		let id = GameId::new(&entry.game_id)
			.map_err(|_| CoreError::library(ErrorCode::LIB_NOT_FOUND, "game not found"))?;

		let build_id = match build {
			Some(b) => b.clone(),
			None => entry
				.latest_build_id
				.as_deref()
				.and_then(|b| BuildId::parse(b).ok())
				.ok_or_else(no_build)?,
		};
		let manifest_path = svc
			.layout
			.builds_dir(&id)
			.join(build_id.as_str())
			.join("build-manifest.json");
		let manifest = BuildManifest::read(&manifest_path).map_err(|_| no_build())?;
		if !manifest.succeeded() {
			return Err(no_build());
		}

		let engine = svc.engine()?;
		let dirs = svc.engine_dirs(&engine.reference(), Some(&id))?;
		// Validates the transition without storing it: `running` is never persisted.
		svc.library.set_state(&id, GameEvent::RunStarted)?;
		let options = self.run_options(&id)?;
		let job = RunJob {
			svc,
			engine,
			dirs,
			id: id.clone(),
			build_id,
			options,
		};
		let args = json!({ "build_id": job.build_id.as_str() });
		self.scheduler()
			.submit_with_args(JobKind::Run, Some(id), args, move |ctx| job.run(ctx))
	}
}

/// The paused time comes from the game process, so it is never more than the run lasted.
fn believable_pause(reported_ms: u64, duration_ms: u64) -> u64 {
	reported_ms.min(duration_ms)
}

struct RunJob {
	svc: Arc<Services>,
	engine: Arc<dyn Engine>,
	dirs: EngineDirs,
	id: GameId,
	build_id: BuildId,
	options: RunOptions,
}

impl RunJob {
	fn run(&self, ctx: &JobCtx<'_>) -> Result<Value, CoreError> {
		let status = self
			.engine
			.status(&self.dirs)
			.map_err(|e| from_engine(&e))?;
		require_prepared(&status)?;

		let mut started = false;
		let result = self.run_locked(ctx, &mut started);
		if started {
			// The stored state never changed (`running` is derived), so only the record of
			// the last play moves.
			let now = utc_now();
			// Best effort: a failed bookkeeping write must not hide how the run ended.
			let _ = self
				.svc
				.library
				.update_entry(&self.id, |e| e.last_played_at = Some(now));
		}
		result
	}

	fn run_locked(&self, ctx: &JobCtx<'_>, started: &mut bool) -> Result<Value, CoreError> {
		let svc = &self.svc;
		let game_lock = svc
			.lock_manager()
			.acquire(&LockName::Game(self.id.clone()))?;
		let entry = svc.library.get(&self.id)?;
		refuse_a_bad_card(svc, &self.id)?;
		self.auto_backup(ctx, &game_lock);
		let disc = private_disc(svc, &entry, ctx)?;
		let saves = svc.layout.saves_dir(&self.id);
		create_private_dir(&saves)
			.map_err(|e| CoreError::from_io(&e, "create the saves folder"))?;
		ctx.check_cancelled()?;

		// The snapshot of the in-game menu: written for this run, removed when this function
		// ends, whatever the result. A failure only costs the menu its channel.
		let (overlay, _snapshot_guard) = match write_snapshot(&svc.layout, &svc.settings, &self.id)
		{
			Ok((path, token)) => (
				Some((
					path.clone(),
					OverlayHandler::new(token, self.id.clone(), &svc.settings),
				)),
				Some(SnapshotGuard::new(path)),
			),
			Err(e) => {
				ctx.log(
					LogLevel::Warn,
					format!(
						"the in-game menu has no settings snapshot: {}",
						e.code().unwrap_or("RF-IO-001")
					),
				);
				(None, None)
			}
		};
		let request = RunRequest {
			game_id: self.id.clone(),
			build_id: self.build_id.clone(),
			disc,
			memory_card: saves.join(crate::saves::CARD_FILE),
			options: self.options,
			settings_snapshot: overlay.as_ref().map(|(path, _)| path.clone()),
		};
		let command_id = format!(
			"scale{}-{:?}-{}",
			self.options.scale,
			self.options.backend,
			if self.options.fullscreen {
				"fullscreen"
			} else {
				"windowed"
			}
		)
		.to_lowercase();
		let record_pid = |pid: u32| ctx.record_child(pid);
		let mut sink = JobSink::new(ctx).for_run(self.build_id.as_str(), command_id, &record_pid);
		if let Some((_, handler)) = &overlay {
			sink = sink.with_overlay(handler);
		}
		let mut run = RunCtx {
			sink: &sink,
			cancel: ctx.cancel_flag(),
			offline: svc.settings.toolchain_download_blocked()?,
		};
		*started = true;
		let began = utc_now();
		let clock = Instant::now();
		let outcome = self.engine.run(&request, &self.dirs, &mut run);
		let duration_ms = u64::try_from(clock.elapsed().as_millis()).unwrap_or(u64::MAX);

		// The line is written while the game lock is held, in one call (SDD-040 section 10).
		let exit_code = outcome.as_ref().ok().and_then(|o| o.exit_code);
		let paused_ms = sink
			.take_overlay_report()
			.map_or(0, |r| believable_pause(r.paused_ms, duration_ms));
		if !matches!(outcome, Err(EngineError::Cancelled))
			&& let Err(e) = self.append_run_record(&began, duration_ms, exit_code, paused_ms)
		{
			// The engine's outcome is what the caller needs; a lost history line is not.
			ctx.log(
				LogLevel::Warn,
				format!(
					"the run could not be recorded: {}",
					e.code().unwrap_or("RF-IO-001")
				),
			);
		}
		let outcome = outcome.map_err(|e| from_engine(&e))?;
		Ok(json!({
			"build_id": self.build_id.as_str(),
			"exit_code": outcome.exit_code,
			"duration_ms": outcome.duration_ms,
		}))
	}

	/// The automatic backup before the first launch of a build (D-11). A failure only warns:
	/// refusing to play is worse than a missing convenience copy.
	fn auto_backup(&self, ctx: &JobCtx<'_>, lock: &LockGuard) {
		use crate::saves::ops::{backup_locked, has_pre_run_backup, prune};

		let svc = &self.svc;
		let enabled = svc
			.settings
			.get("saves.auto_backup", Some(&self.id))
			.ok()
			.and_then(|v| v.value.as_bool())
			.unwrap_or(true);
		let card_exists =
			std::fs::symlink_metadata(svc.layout.saves_dir(&self.id).join(crate::saves::CARD_FILE))
				.is_ok_and(|m| m.is_file());
		let build = self.build_id.as_str();
		if !enabled || !card_exists || has_pre_run_backup(svc, &self.id, build) {
			return;
		}
		let warn = |what: &str, e: &CoreError| {
			ctx.log(
				LogLevel::Warn,
				format!("{what}: {}", e.code().unwrap_or("RF-IO-001")),
			);
		};
		match backup_locked(
			svc,
			&self.id,
			lock,
			crate::saves::BackupReason::PreRun,
			Some(build),
			None,
		) {
			Ok(summary) => {
				let report = prune(svc, &self.id, lock, &[summary.backup_id]);
				for (_, e) in &report.failed {
					warn("an old backup could not be removed", e);
				}
			}
			Err(e) => warn("the automatic backup before the run was not made", &e),
		}
	}

	fn append_run_record(
		&self,
		started_at: &str,
		duration_ms: u64,
		exit_code: Option<i32>,
		paused_ms: u64,
	) -> Result<(), CoreError> {
		let reports = self.svc.layout.reports_dir(&self.id);
		create_private_dir(&reports)
			.map_err(|e| CoreError::from_io(&e, "create the reports folder"))?;
		let mut line = json!({
			"build_id": self.build_id.as_str(),
			"started_at": started_at,
			"duration_ms": duration_ms,
			"exit_code": exit_code,
			"paused_ms": paused_ms,
			"scale": self.options.scale,
			"backend": format!("{:?}", self.options.backend).to_lowercase(),
		})
		.to_string();
		line.push('\n');
		OpenOptions::new()
			.create(true)
			.append(true)
			.open(reports.join("runs.jsonl"))
			.and_then(|mut file| file.write_all(line.as_bytes()))
			.map_err(|e| CoreError::from_io(&e, "append to runs.jsonl"))
	}
}

#[cfg(test)]
mod tests {
	use super::believable_pause;

	#[test]
	fn a_reported_pause_never_exceeds_the_run() {
		assert_eq!(believable_pause(1200, 60_000), 1200);
		assert_eq!(believable_pause(u64::MAX, 60_000), 60_000);
	}
}
