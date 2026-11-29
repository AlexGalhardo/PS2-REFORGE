//! The generic conformance suite against `NativeRecompEngine`, plus a negative control.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use reforgeon_engine::conformance::{
	Fixture, Scenario, check_engine_contract, engine_contract_tests,
};
use reforgeon_engine::test_support::FakeEngineRoot;
use reforgeon_engine::{
	BuildOutcome, BuildRequest, Engine, EngineDirs, EngineError, EngineEvent, EngineRef,
	EngineState, EngineStatus, NativeRecompEngine, PrepareRequest, RunCtx, RunOutcome, RunRequest,
	StageName, StageStatus, VerifyReport,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

fn native_fixture(scenario: Scenario) -> Fixture<NativeRecompEngine> {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let build_mode = match scenario {
		Scenario::Success => "success",
		Scenario::FailingBuild => "fail-stage-3",
		Scenario::HangingBuild => "hang",
		Scenario::DumpEnv => "dump-env",
	};
	Fixture {
		engine: root.engine(build_mode, "run-ok").unwrap(),
		dirs: root.dirs.clone(),
		build: root.build_request(),
		run: root.run_request(),
		original_image: root.original.clone(),
		keepalive: Box::new(dir),
	}
}

#[test]
fn native_engine_satisfies_the_contract() {
	engine_contract_tests(native_fixture);
}

/// An engine that breaks every rule the suite checks.
struct Broken {
	original: String,
	engine_ref: EngineRef,
}

impl Engine for Broken {
	fn reference(&self) -> EngineRef {
		self.engine_ref.clone()
	}
	fn status(&self, _: &EngineDirs) -> Result<EngineStatus, EngineError> {
		Ok(EngineStatus {
			state: EngineState::Prepared,
			engine_ref: self.engine_ref.clone(),
			tools_ok: true,
		})
	}
	fn prepare(
		&self,
		_: &PrepareRequest,
		d: &EngineDirs,
		_: &mut RunCtx<'_>,
	) -> Result<EngineStatus, EngineError> {
		self.status(d)
	}
	fn verify(&self, _: &EngineDirs, _: &mut RunCtx<'_>) -> Result<VerifyReport, EngineError> {
		Ok(VerifyReport {
			ok: true,
			mismatches: Vec::new(),
		})
	}
	fn build(
		&self,
		req: &BuildRequest,
		dirs: &EngineDirs,
		ctx: &mut RunCtx<'_>,
	) -> Result<BuildOutcome, EngineError> {
		// Finishes a stage that never started, leaks the original path, ignores
		// cancellation and always succeeds.
		ctx.sink.emit(EngineEvent::BuildStage {
			n: 1,
			name: StageName::Disc,
			status: StageStatus::Finished,
			duration_ms: Some(0),
		});
		ctx.sink.emit(EngineEvent::Log {
			stream: reforgeon_engine::LogStream::Stdout,
			line: format!("reading {}", self.original),
		});
		let _ = req;
		Ok(BuildOutcome {
			manifest_path: dirs.builds_root.join("build-manifest.json"),
			warnings: Vec::new(),
		})
	}
	fn run(
		&self,
		_: &RunRequest,
		_: &EngineDirs,
		_: &mut RunCtx<'_>,
	) -> Result<RunOutcome, EngineError> {
		Ok(RunOutcome {
			exit_code: Some(0),
			duration_ms: 0,
		})
	}
}

fn broken_fixture(scenario: Scenario) -> Fixture<Broken> {
	let native = native_fixture(scenario);
	let engine_ref = native.engine.reference();
	let original = native.original_image.to_string_lossy().into_owned();
	Fixture {
		engine: Broken {
			original,
			engine_ref,
		},
		dirs: native.dirs,
		build: native.build,
		run: native.run,
		original_image: native.original_image,
		keepalive: native.keepalive,
	}
}

#[test]
fn the_suite_detects_a_broken_engine() {
	let violations = check_engine_contract(broken_fixture);
	let all = violations.join("\n");
	assert!(all.contains("finished without being open"), "{all}");
	assert!(all.contains("original image path"), "{all}");
	assert!(all.contains("RunStarted"), "{all}");
	assert!(
		all.contains("failing scenario: build reported success"),
		"{all}"
	);
	assert!(all.contains("cancellation must return Cancelled"), "{all}");
}
