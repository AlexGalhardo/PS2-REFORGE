//! An in-process fake of the engine contract for the build and run tests.
//!
//! `CARGO_BIN_EXE_*` exists only inside the package that owns a binary, so these tests
//! cannot start `reforgeon-fake-engine` of `reforgeon-engine`. This type implements the same
//! `Engine` trait in process: hermetic, no child process, identical on Windows and Linux.
//! It writes `build-manifest.json` in the shape the real engine writes.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use reforgeon_core::engine::{
	BuildOutcome, BuildRequest, Engine, EngineDirs, EngineError, EngineEvent, EngineKind,
	EngineRef, EngineState, EngineStatus, PrepareRequest, RunCtx, RunOutcome, RunRequest,
	StageName, StageStatus, VerifyReport,
};
use serde_json::json;

pub const COMMIT: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildScript {
	Succeed,
	/// Succeeds, but the manifest says the emulator fallback built it (no measured C3).
	SucceedViaEmulator,
	FailAtStage(u8),
	/// Waits for `open_gate`, then succeeds.
	Gate,
	/// Runs until the cancellation flag is set.
	WaitForCancel,
	/// The supervisor stops the script at a time or output limit (`RF-ENGINE-007`).
	Limit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunScript {
	Exit(i32),
	/// The runner cannot start or exits non-zero.
	Fail,
	/// Waits for `open_gate`, then exits zero.
	Gate,
	/// Runs until the cancellation flag is set.
	WaitForCancel,
	/// Prints what a runtime with the in-game menu prints, through the real output routing.
	Overlay(OverlayPlay),
	/// The supervisor stops the runner at a time or output limit (`RF-ENGINE-007`).
	Limit,
}

/// What the overlay fake prints (the lines are the shared script of the engine tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayPlay {
	Ok,
	Hostile,
	/// Only the line at this position of the hostile script.
	One(usize),
	/// This many filler lines first, so that the run log budget is gone before the event.
	Fill(usize),
	Burst,
	Distinct,
	/// 100,000 prefixed lines of about 200 bytes; paced at 5,000 lines a second, or not.
	Long(bool),
	/// The same lines without the prefix, unpaced: the baseline for the tap's cost.
	LongPlain,
}

#[path = "../../../reforgeon-engine/tests/support/overlay_script.rs"]
pub mod overlay_script;

/// The run log budget of the overlay fake: small, so that a fill exhausts it.
pub const OVERLAY_LOG_BUDGET: u64 = 16 * 1024;

pub struct FakeEngine {
	reference: EngineRef,
	prepared: AtomicBool,
	pub build_script: Mutex<BuildScript>,
	pub run_script: Mutex<RunScript>,
	/// `Debug` text of every request and directory set the engine received.
	pub requests: Mutex<Vec<String>>,
	pub builds_started: AtomicUsize,
	pub runs_started: AtomicUsize,
	pub in_operation: AtomicBool,
	/// The tap counters of the last overlay play.
	pub tap_stats: Mutex<Option<reforgeon_core::engine::TapStats>>,
	/// The token of the last overlay play, so that tests can look for it in outputs.
	pub last_token: Mutex<Option<String>>,
	/// `verify` reports a mismatch of the item `fork`.
	pub verify_fails: AtomicBool,
	/// The artifact source needs the network: `prepare` refuses when offline, else fetches.
	pub needs_network: AtomicBool,
	/// Number of fetches `prepare` performed.
	pub fetches: AtomicUsize,
	/// `prepare` stops at a limit (`RF-ENGINE-007`).
	pub prepare_limit: AtomicBool,
	gate: AtomicBool,
}

impl FakeEngine {
	pub fn new(prepared: bool) -> Self {
		Self {
			reference: EngineRef::new(EngineKind::NativeRecomp, COMMIT, &"b".repeat(64))
				.expect("valid reference"),
			prepared: AtomicBool::new(prepared),
			build_script: Mutex::new(BuildScript::Succeed),
			run_script: Mutex::new(RunScript::Exit(0)),
			requests: Mutex::new(Vec::new()),
			builds_started: AtomicUsize::new(0),
			runs_started: AtomicUsize::new(0),
			in_operation: AtomicBool::new(false),
			tap_stats: Mutex::new(None),
			last_token: Mutex::new(None),
			verify_fails: AtomicBool::new(false),
			needs_network: AtomicBool::new(false),
			fetches: AtomicUsize::new(0),
			prepare_limit: AtomicBool::new(false),
			gate: AtomicBool::new(false),
		}
	}

	/// With `needs_network`, a verify, build or run fetches on demand: it refuses when the
	/// context is offline and counts a fetch otherwise.
	fn network_gate(&self, ctx: &RunCtx<'_>) -> Result<(), EngineError> {
		if self.needs_network.load(Ordering::SeqCst) {
			if ctx.offline {
				return Err(EngineError::Offline("fork".into()));
			}
			self.fetches.fetch_add(1, Ordering::SeqCst);
		}
		Ok(())
	}

	pub fn set_prepared(&self, prepared: bool) {
		self.prepared.store(prepared, Ordering::SeqCst);
	}

	pub fn set_build(&self, script: BuildScript) {
		*self.build_script.lock().expect("lock") = script;
	}

	pub fn set_run(&self, script: RunScript) {
		*self.run_script.lock().expect("lock") = script;
	}

	pub fn open_gate(&self) {
		self.gate.store(true, Ordering::SeqCst);
	}

	pub fn wait_in_operation(&self) {
		for _ in 0..2000 {
			if self.in_operation.load(Ordering::SeqCst) {
				return;
			}
			thread::sleep(Duration::from_millis(5));
		}
		assert!(
			self.in_operation.load(Ordering::SeqCst),
			"the engine never started its operation"
		);
	}

	/// Feeds the lines of `play` through `RunOutput`, the routing the real supervisor uses, with
	/// the token of the request's snapshot.
	fn play_overlay(
		&self,
		req: &RunRequest,
		dirs: &EngineDirs,
		ctx: &RunCtx<'_>,
		play: OverlayPlay,
	) {
		use reforgeon_core::engine::{
			LineAssembler, LogOverflow, LogStream, OverlayHook, ProcessLimits, RunOutput,
			SinkOverlay,
		};
		let path = req.settings_snapshot.as_ref().expect("a snapshot path");
		let doc: serde_json::Value =
			serde_json::from_slice(&fs::read(path).expect("the snapshot")).expect("json");
		let token = doc["token"].as_str().expect("token").to_owned();
		*self.last_token.lock().expect("lock") = Some(token.clone());
		let emits: Box<dyn Iterator<Item = overlay_script::Emit>> = match play {
			OverlayPlay::Ok => Box::new(overlay_script::ok(&token).into_iter()),
			OverlayPlay::Hostile => Box::new(overlay_script::hostile(&token).into_iter()),
			OverlayPlay::One(i) => {
				Box::new(overlay_script::hostile(&token).into_iter().skip(i).take(1))
			}
			OverlayPlay::Fill(n) => {
				Box::new(overlay_script::fill_then_event(&token, n).into_iter())
			}
			OverlayPlay::Burst => Box::new(overlay_script::flood_burst(&token).into_iter()),
			OverlayPlay::Distinct => Box::new(overlay_script::flood_distinct(&token).into_iter()),
			OverlayPlay::Long(paced) => {
				Box::new((0..overlay_script::LONG_FLOOD_LINES).map(move |i| {
					if paced && i % 500 == 499 {
						thread::sleep(Duration::from_millis(100));
					}
					overlay_script::long_flood_line(&token, i)
				}))
			}
			OverlayPlay::LongPlain => {
				Box::new((0..overlay_script::LONG_FLOOD_LINES).map(move |i| {
					let mut line = overlay_script::long_flood_line(&token, i);
					line.bytes.drain(..=overlay_script::PREFIX.len());
					line
				}))
			}
		};
		let sink = ctx.sink;
		let mut hook = SinkOverlay(sink);
		let mut on_line = |stream: LogStream, line: &str| {
			sink.emit(EngineEvent::Log {
				stream,
				line: line.to_owned(),
			});
		};
		let log_path = dirs
			.logs_root
			.join(format!("run-{}.log", req.build_id.as_str()));
		let mut out = RunOutput::open(
			Some(&log_path),
			ProcessLimits {
				log_bytes: OVERLAY_LOG_BUDGET,
				..ProcessLimits::default()
			},
			LogOverflow::Truncate,
			Some(&mut hook as &mut dyn OverlayHook),
			&mut on_line,
		)
		.expect("the run log");
		let mut assembler = LineAssembler::new();
		let mut lines = Vec::new();
		for emit in emits {
			let stream = if emit.stderr {
				LogStream::Stderr
			} else {
				LogStream::Stdout
			};
			assembler.push(&emit.bytes, &mut lines);
			assembler.push(b"\n", &mut lines);
			for line in lines.drain(..) {
				out.line(stream, &line).expect("a line");
			}
		}
		*self.tap_stats.lock().expect("lock") = Some(out.stats().clone());
		out.finish().expect("the log");
	}

	pub fn recorded(&self) -> Vec<String> {
		self.requests.lock().expect("lock").clone()
	}

	fn wait(&self, ctx: &RunCtx<'_>, until_cancelled: bool) -> Result<(), EngineError> {
		self.in_operation.store(true, Ordering::SeqCst);
		loop {
			if ctx.cancel.load(Ordering::Relaxed) {
				return Err(EngineError::Cancelled);
			}
			if !until_cancelled && self.gate.load(Ordering::SeqCst) {
				return Ok(());
			}
			thread::sleep(Duration::from_millis(5));
		}
	}

	fn stage(ctx: &RunCtx<'_>, name: StageName, status: StageStatus) {
		ctx.sink.emit(EngineEvent::BuildStage {
			n: name.number(),
			name,
			status,
			duration_ms: (status != StageStatus::Started).then_some(7),
		});
	}

	fn write_manifest(
		req: &BuildRequest,
		dirs: &EngineDirs,
		failed_stage: Option<u8>,
		fallback_kind: &str,
	) -> std::path::PathBuf {
		let dir = dirs.builds_root.join(req.build_id.as_str());
		fs::create_dir_all(&dir).expect("build dir");
		let stages: Vec<_> = StageName::ALL
			.iter()
			.map(|s| {
				let status = match failed_stage {
					Some(f) if s.number() == f => "failed",
					Some(f) if s.number() > f => "skipped",
					_ => "ok",
				};
				json!({"stage": s.number(), "name": s.as_str(), "status": status, "duration_ms": 7})
			})
			.collect();
		let ok = failed_stage.is_none();
		let manifest = json!({
			"schema_version": 1,
			"build_id": req.build_id.as_str(),
			"game_id": req.game_id.as_str(),
			"image_sha256": req.disc.sha256(),
			"engine": {"kind": "native-recomp", "commit": COMMIT, "toolchain_manifest_sha256": "b".repeat(64)},
			"engine_contract_version": 1,
			"host": {"os": "test", "arch": "test"},
			"options": {"native_only": true, "jobs": 0, "frames": null, "rounds": null, "explore": true},
			"started_at": "2026-11-28T12:00:00Z",
			"finished_at": "2026-11-28T12:00:07Z",
			"duration_ms": 7000,
			"stages": stages,
			"exploration": {"rounds": 1, "new_entry_points": 0, "round_results": [], "halt_reason": null},
			"vu_programs_translated": null,
			"fallback_kind": fallback_kind,
			"outcome": if ok { "succeeded" } else { "failed" },
			"error_code": if ok { json!(null) } else { json!("RF-ENGINE-004") },
			"failed_stage": failed_stage,
			"cancelled": false,
			"artifacts": if ok { json!({"executable": "native/ps2run", "executable_size_bytes": 1, "executable_sha256": "c".repeat(64), "in_place": false}) } else { json!(null) },
			"log": "build.log",
			"warnings": [],
		});
		let path = dir.join("build-manifest.json");
		fs::write(&path, serde_json::to_vec_pretty(&manifest).expect("json")).expect("manifest");
		path
	}
}

impl Engine for FakeEngine {
	fn reference(&self) -> EngineRef {
		self.reference.clone()
	}

	fn status(&self, _dirs: &EngineDirs) -> Result<EngineStatus, EngineError> {
		Ok(EngineStatus {
			state: if self.prepared.load(Ordering::SeqCst) {
				EngineState::Prepared
			} else {
				EngineState::NotPrepared
			},
			engine_ref: self.reference(),
			tools_ok: true,
		})
	}

	fn prepare(
		&self,
		req: &PrepareRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<EngineStatus, EngineError> {
		if self.prepare_limit.load(Ordering::SeqCst) {
			return Err(EngineError::LimitExceeded(
				"a preparation script exceeded its wall-clock time".into(),
			));
		}
		if self.needs_network.load(Ordering::SeqCst) {
			if req.offline || ctx.offline {
				return Err(EngineError::Offline("fork".into()));
			}
			self.fetches.fetch_add(1, Ordering::SeqCst);
		}
		ctx.sink.emit(EngineEvent::DownloadProgress {
			item: "fork".into(),
			bytes_done: 10,
			bytes_total: 10,
		});
		self.prepared.store(true, Ordering::SeqCst);
		self.status(dirs)
	}

	fn verify(
		&self,
		_dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<VerifyReport, EngineError> {
		self.network_gate(ctx)?;
		let bad = self.verify_fails.load(Ordering::SeqCst);
		ctx.sink.emit(EngineEvent::VerifyResult {
			item: "fork".into(),
			ok: !bad,
			expected: Some("a".repeat(64)),
			found: Some(if bad { "c" } else { "a" }.repeat(64)),
		});
		Ok(VerifyReport {
			ok: !bad,
			mismatches: if bad { vec!["fork".into()] } else { Vec::new() },
		})
	}

	fn build(
		&self,
		req: &BuildRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<BuildOutcome, EngineError> {
		self.builds_started.fetch_add(1, Ordering::SeqCst);
		self.network_gate(ctx)?;
		self.requests
			.lock()
			.expect("lock")
			.push(format!("{req:?} {dirs:?}"));
		req.disc.validate()?;
		let script = *self.build_script.lock().expect("lock");
		match script {
			BuildScript::WaitForCancel => {
				self.wait(ctx, true)?;
			}
			BuildScript::Gate => self.wait(ctx, false)?,
			_ => {}
		}
		if script == BuildScript::Limit {
			return Err(EngineError::LimitExceeded(
				"build exceeded 3600 s of wall-clock time".into(),
			));
		}
		let fail_at = match script {
			BuildScript::FailAtStage(n) => Some(n),
			_ => None,
		};
		for name in StageName::ALL {
			if fail_at == Some(name.number()) {
				Self::stage(ctx, name, StageStatus::Started);
				Self::stage(ctx, name, StageStatus::Failed);
				Self::write_manifest(req, dirs, fail_at, "none");
				return Err(EngineError::BuildFailed {
					stage: Some(name.number()),
					detail: "scripted failure".into(),
				});
			}
			Self::stage(ctx, name, StageStatus::Started);
			Self::stage(ctx, name, StageStatus::Finished);
		}
		Ok(BuildOutcome {
			manifest_path: Self::write_manifest(
				req,
				dirs,
				None,
				if script == BuildScript::SucceedViaEmulator {
					"emulator"
				} else {
					"none"
				},
			),
			warnings: Vec::new(),
		})
	}

	fn run(
		&self,
		req: &RunRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<RunOutcome, EngineError> {
		self.runs_started.fetch_add(1, Ordering::SeqCst);
		self.network_gate(ctx)?;
		self.requests
			.lock()
			.expect("lock")
			.push(format!("{req:?} {dirs:?}"));
		req.disc.validate()?;
		let script = *self.run_script.lock().expect("lock");
		ctx.sink.emit(EngineEvent::RunStarted { pid: 4242 });
		if let RunScript::Overlay(play) = script {
			self.play_overlay(req, dirs, ctx, play);
		}
		match script {
			RunScript::WaitForCancel => self.wait(ctx, true)?,
			RunScript::Gate => self.wait(ctx, false)?,
			_ => {}
		}
		if script == RunScript::Limit {
			ctx.sink.emit(EngineEvent::RunExited {
				exit_code: None,
				duration_ms: 5,
			});
			return Err(EngineError::LimitExceeded(
				"run exceeded its output limit".into(),
			));
		}
		match script {
			RunScript::Fail | RunScript::Exit(1.. | ..=-1) => {
				let code = match script {
					RunScript::Exit(n) => n,
					_ => 3,
				};
				ctx.sink.emit(EngineEvent::RunExited {
					exit_code: Some(code),
					duration_ms: 5,
				});
				Err(EngineError::RunFailed(format!(
					"the runner exited with {code}"
				)))
			}
			_ => {
				ctx.sink.emit(EngineEvent::RunExited {
					exit_code: Some(0),
					duration_ms: 5,
				});
				Ok(RunOutcome {
					exit_code: Some(0),
					duration_ms: 5,
				})
			}
		}
	}
}
