//! The engine service: resolving the engine, its directories, and mapping its events.
//!
//! Core never runs an engine inline. `engine_prepare` and `engine_verify` are jobs; build
//! and run live in their own modules and use the helpers here.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use reforgeon_disc::GameId;
use reforgeon_engine::{
	Engine, EngineDirs, EngineError, EngineEvent, EngineEventSink, EngineRef, EngineState,
	EngineStatus, LogStream, PinSet, PrepareRequest, RunCtx, StageStatus as EngineStage, TapStats,
	engine_for,
};
use serde_json::{Value, json};

use crate::adapters::from_engine;
use crate::core::{Core, Services};
use crate::error::{CoreError, ErrorCode};
use crate::events::{EventBody, LogLevel, LogSource, StageStatus};
use crate::locks::{LockManager, LockName};
use crate::overlay_events::{OverlayHandler, OverlayReport};
use crate::scheduler::{JobCtx, JobHandle};
use crate::settings::Source;
use crate::state::JobKind;

impl Services {
	/// The engine to use: the one a caller supplied, or the pinned engine of the settings.
	pub(crate) fn engine(&self) -> Result<Arc<dyn Engine>, CoreError> {
		self.engine_from(None)
	}

	/// [`Services::engine`] with the pins given by the caller: the plan of the simple flow reads
	/// the state of the engine of a pin that is not the built-in one in its tests.
	pub(crate) fn engine_with_pins(&self, pins: &PinSet) -> Result<Arc<dyn Engine>, CoreError> {
		self.engine_from(Some(pins))
	}

	/// The built-in pins are read only when they are needed, as `engine` always did.
	fn engine_from(&self, pins: Option<&PinSet>) -> Result<Arc<dyn Engine>, CoreError> {
		if let Some(engine) = &self.engine {
			return Ok(Arc::clone(engine));
		}
		let setting = |key: &str| self.settings.get(key, None).map(|v| v.value);
		let kind = setting("engine.kind")?;
		let commit = setting("engine.commit")?;
		let (Some(kind), Some(commit)) = (kind.as_str(), commit.as_str()) else {
			return Err(from_engine(&EngineError::UnknownEngine(
				"no engine commit is configured (engine.commit)".into(),
			)));
		};
		let builtin;
		let pins = if let Some(pins) = pins {
			pins
		} else {
			builtin = PinSet::builtin();
			&builtin
		};
		let engine = engine_for(kind, commit, pins).map_err(|e| from_engine(&e))?;
		Ok(Arc::from(engine))
	}

	/// The folder where verified archives of the engine are kept between runs.
	pub(crate) fn downloads_dir(&self) -> std::path::PathBuf {
		self.layout.cache_dir().join("downloads")
	}

	/// The directories `engine` works in; `game` selects the builds folder.
	pub(crate) fn engine_dirs(
		&self,
		engine: &EngineRef,
		game: Option<&GameId>,
	) -> Result<EngineDirs, CoreError> {
		let configured = self.settings.get("engine.commit", None)?;
		// The default is the release pin; only a commit the user chose can disagree with an
		// engine that a caller supplied.
		if configured.source != Source::Default
			&& let Some(commit) = configured.value.as_str()
			&& commit != engine.commit
		{
			return Err(from_engine(&EngineError::UnknownEngine(
				"the configured engine commit differs from the engine in use".into(),
			)));
		}
		let builds_root = match game {
			Some(id) => self.layout.builds_dir(id),
			// Operations without a game only need a location two levels below the data dir.
			None => self.layout.root().join("builds").join("-"),
		};
		Ok(EngineDirs {
			engine_root: self.layout.engine_dir(&engine.commit)?,
			builds_root,
			cache_root: self.layout.cache_dir(),
			logs_root: self.layout.logs_dir(),
		})
	}

	pub(crate) fn lock_manager(&self) -> LockManager {
		LockManager::new(&self.layout).with_timeout(self.lock_timeout)
	}
}

/// Maps the events of an engine operation onto the events of the running job.
pub(crate) struct JobSink<'a, 'b> {
	ctx: &'a JobCtx<'b>,
	build_id: Option<String>,
	command_id: String,
	/// Called with the pid of a started game process, to record it for crash recovery.
	on_run_started: Option<&'a (dyn Fn(u32) + Send + Sync)>,
	/// The in-game menu channel of a run that has a settings snapshot.
	overlay: Option<&'a OverlayHandler>,
	/// What the handler reported when the run's output ended.
	overlay_report: Mutex<Option<OverlayReport>>,
}

impl<'a, 'b> JobSink<'a, 'b> {
	pub(crate) fn new(ctx: &'a JobCtx<'b>) -> Self {
		Self {
			ctx,
			build_id: None,
			command_id: String::new(),
			on_run_started: None,
			overlay: None,
			overlay_report: Mutex::new(None),
		}
	}

	/// Routes the overlay lines of the run to `handler` (EPIC-021).
	pub(crate) fn with_overlay(mut self, handler: &'a OverlayHandler) -> Self {
		self.overlay = Some(handler);
		self
	}

	/// The end-of-run report of the overlay handler, once the output has ended.
	pub(crate) fn take_overlay_report(&self) -> Option<OverlayReport> {
		self.overlay_report
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.take()
	}

	fn announce_changes(&self, keys: Vec<String>) {
		if !keys.is_empty() {
			let _ = self.ctx.emit(EventBody::ConfigChanged { keys });
		}
	}

	/// A sink for a run: stamps `run.*` events with the build and records the game's pid.
	pub(crate) fn for_run(
		mut self,
		build_id: &str,
		command_id: String,
		on_run_started: &'a (dyn Fn(u32) + Send + Sync),
	) -> Self {
		self.build_id = Some(build_id.to_owned());
		self.command_id = command_id;
		self.on_run_started = Some(on_run_started);
		self
	}
}

impl EngineEventSink for JobSink<'_, '_> {
	fn overlay_line(&self, line: &str) -> bool {
		let Some(handler) = self.overlay else {
			return false;
		};
		let outcome = handler.handle_line(line, Instant::now());
		self.announce_changes(outcome.changed);
		outcome.accepted
	}

	fn overlay_idle(&self) {
		if let Some(handler) = self.overlay {
			self.announce_changes(handler.idle(Instant::now()));
		}
	}

	fn overlay_secret(&self) -> Option<&str> {
		self.overlay.map(OverlayHandler::secret)
	}

	fn overlay_finished(&self, stats: &TapStats) {
		let Some(handler) = self.overlay else {
			return;
		};
		let (report, changed) = handler.finish(Some(stats));
		self.announce_changes(changed);
		if report.dropped() > 0 {
			let _ = self.ctx.emit(EventBody::RunOverlayDropped {
				build_id: self.build_id.clone().unwrap_or_default(),
				dropped: report.dropped(),
				reasons: report.reasons.clone(),
			});
		}
		*self
			.overlay_report
			.lock()
			.unwrap_or_else(PoisonError::into_inner) = Some(report);
	}

	fn emit(&self, event: EngineEvent) {
		match event {
			EngineEvent::DownloadProgress {
				item,
				bytes_done,
				bytes_total,
			} => {
				let _ = self.ctx.emit(EventBody::EngineDownloadProgress {
					artifact: item,
					bytes_done,
					bytes_total: (bytes_total > 0).then_some(bytes_total),
					index: 1,
					count: 1,
				});
			}
			EngineEvent::VerifyResult {
				item,
				ok,
				expected,
				found,
			} => {
				let _ = self.ctx.emit(EventBody::EngineVerifyResult {
					artifact: item,
					ok,
					expected_sha256: expected.unwrap_or_default(),
					actual_sha256: found.unwrap_or_default(),
					index: 1,
					count: 1,
				});
			}
			EngineEvent::BuildStage {
				n,
				name,
				status,
				duration_ms,
			} => {
				let _ = self.ctx.emit(EventBody::BuildStage {
					stage: n,
					name: name.as_str().to_owned(),
					status: match status {
						EngineStage::Started => StageStatus::Started,
						EngineStage::Finished => StageStatus::Ok,
						EngineStage::Failed => StageStatus::Failed,
					},
					duration_ms,
					engine_line: format!("== [{n}/6] {}", name.as_str()),
				});
			}
			EngineEvent::Progress {
				fraction, message, ..
			} => {
				self.ctx.progress(
					fraction.map(|f| (f64::from(f) * 100.0).clamp(0.0, 100.0)),
					message,
				);
			}
			EngineEvent::Log { stream, line } => {
				let _ = self.ctx.emit(EventBody::JobLog {
					level: match stream {
						LogStream::Stdout => LogLevel::Info,
						LogStream::Stderr => LogLevel::Warn,
					},
					message: line,
					source: LogSource::Engine,
				});
			}
			EngineEvent::RunStarted { pid } => {
				if let Some(record) = self.on_run_started {
					record(pid);
				}
				let _ = self.ctx.emit(EventBody::RunStarted {
					build_id: self.build_id.clone().unwrap_or_default(),
					pid,
					command_id: self.command_id.clone(),
				});
			}
			EngineEvent::RunExited {
				exit_code,
				duration_ms,
			} => {
				let _ = self.ctx.emit(EventBody::RunExited {
					build_id: self.build_id.clone().unwrap_or_default(),
					exit_status: exit_code,
					signal: None,
					duration_ms,
				});
			}
		}
	}
}

pub(crate) fn engine_ref_json(engine: &EngineRef) -> Value {
	json!({
		"kind": engine.kind.as_str(),
		"commit": engine.commit,
		"toolchain_manifest_sha256": engine.toolchain_manifest_sha256,
	})
}

/// The printed form of an [`EngineStatus`].
#[must_use]
pub fn status_json(status: &EngineStatus) -> Value {
	json!({
		"state": match status.state {
			EngineState::NotPrepared => "not-prepared",
			EngineState::Partial => "partial",
			EngineState::Prepared => "prepared",
			EngineState::Drifted => "drifted",
		},
		"engine": engine_ref_json(&status.engine_ref),
		"tools_ok": status.tools_ok,
	})
}

/// Fails with `RF-ENGINE-001` unless the engine is prepared.
pub(crate) fn require_prepared(status: &EngineStatus) -> Result<(), CoreError> {
	if status.state == EngineState::Prepared {
		return Ok(());
	}
	Err(from_engine(&EngineError::NotPrepared(
		match status.state {
			EngineState::NotPrepared => "the engine has not been prepared",
			EngineState::Partial => "the engine preparation is incomplete",
			EngineState::Drifted => "the prepared engine no longer matches its record",
			EngineState::Prepared => "prepared",
		}
		.into(),
	)))
}

impl Core {
	/// The preparation state of the engine. Cheap (no hashing), so it is not a job.
	///
	/// # Errors
	/// `RF-ENGINE-008` for an unknown or unpinned engine; `RF-IO-*` when the engine
	/// directory cannot be read.
	pub fn engine_status(&self) -> Result<EngineStatus, CoreError> {
		let engine = self.services.engine()?;
		let dirs = self.services.engine_dirs(&engine.reference(), None)?;
		engine.status(&dirs).map_err(|e| from_engine(&e))
	}

	/// Places the pinned engine and toolchain. A heavy job: it holds the `engine` lock.
	/// The result is [`status_json`] of the prepared engine.
	///
	/// # Errors
	/// As [`Core::engine_status`]; the job fails with `RF-ENGINE-*`, `RF-NET-001` when
	/// offline and a download is needed, or `RF-LIB-006` when another process holds the
	/// engine lock.
	pub fn engine_prepare(&self) -> Result<JobHandle, CoreError> {
		let engine = self.services.engine()?;
		let dirs = self.services.engine_dirs(&engine.reference(), None)?;
		let svc = Arc::clone(&self.services);
		self.scheduler()
			.submit(JobKind::EnginePrepare, None, move |ctx| {
				let _engine_lock = svc.lock_manager().acquire(&LockName::Engine)?;
				let sink = JobSink::new(ctx);
				let offline = svc.settings.toolchain_download_blocked()?;
				let mut run = RunCtx {
					sink: &sink,
					cancel: ctx.cancel_flag(),
					offline,
				};
				let status = engine
					.prepare(&PrepareRequest { offline }, &dirs, &mut run)
					.map_err(|e| from_engine(&e))?;
				Ok(status_json(&status))
			})
	}

	/// Re-hashes the prepared engine. A heavy job holding the `engine` lock. The result is
	/// `{ "ok": true, "mismatches": [] }`; a mismatch fails the job with `RF-ENGINE-002`.
	///
	/// # Errors
	/// As [`Core::engine_prepare`].
	pub fn engine_verify(&self) -> Result<JobHandle, CoreError> {
		let engine = self.services.engine()?;
		let dirs = self.services.engine_dirs(&engine.reference(), None)?;
		let svc = Arc::clone(&self.services);
		self.scheduler()
			.submit(JobKind::EnginePrepare, None, move |ctx| {
				let _engine_lock = svc.lock_manager().acquire(&LockName::Engine)?;
				let sink = JobSink::new(ctx);
				let mut run = RunCtx {
					sink: &sink,
					cancel: ctx.cancel_flag(),
					offline: svc.settings.toolchain_download_blocked()?,
				};
				let report = engine
					.verify(&dirs, &mut run)
					.map_err(|e| from_engine(&e))?;
				if !report.ok {
					// The per-item results were already emitted; a mismatch still fails the job.
					let code = ErrorCode::parse("RF-ENGINE-002").unwrap_or(ErrorCode::IO_GENERIC);
					return Err(CoreError::lower(
						code,
						"the prepared engine does not match its pinned hashes",
					)
					.with_detail(format!("mismatched: {}", report.mismatches.join(", "))));
				}
				Ok(json!({ "ok": true, "mismatches": report.mismatches }))
			})
	}
}
