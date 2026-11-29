//! An in-process fake of the engine contract for the build and run tests.
//!
//! `CARGO_BIN_EXE_*` exists only inside the package that owns a binary, so these tests
//! cannot start `reforgeon-fake-engine` of `reforgeon-engine`. This type implements the same
//! `Engine` trait in process: hermetic, no child process, identical on Windows and Linux.
//! It writes `build-manifest.json` in the shape the real engine writes.

#![allow(
	clippy::expect_used,
	dead_code,
	reason = "test helpers fail loudly by design"
)]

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
}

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
	/// `verify` reports a mismatch of the item `fork`.
	pub verify_fails: AtomicBool,
	/// The artifact source needs the network: `prepare` refuses when offline, else fetches.
	pub needs_network: AtomicBool,
	/// Number of fetches `prepare` performed.
	pub fetches: AtomicUsize,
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
			verify_fails: AtomicBool::new(false),
			needs_network: AtomicBool::new(false),
			fetches: AtomicUsize::new(0),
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
		let started = std::time::Instant::now();
		while started.elapsed() < super::app::WAIT_DEADLINE {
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
		match script {
			RunScript::WaitForCancel => self.wait(ctx, true)?,
			RunScript::Gate => self.wait(ctx, false)?,
			_ => {}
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
