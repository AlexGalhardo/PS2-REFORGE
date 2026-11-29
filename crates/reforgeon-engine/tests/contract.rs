//! End-to-end use of the public contract only: status, prepare, build, run.

use std::fs;
use std::sync::atomic::AtomicBool;

use reforgeon_engine::test_support::{CollectingSink, DirExtractor, FakeEngineRoot};
use reforgeon_engine::{
	ENGINE_CONTRACT_VERSION, Engine, EngineEvent, EngineKind, EngineState, FileSource,
	NativeRecompEngine, PinSet, PrepareRequest, RunCtx, StageName, StageStatus, engine_for,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

#[test]
fn status_prepare_build_run_end_to_end() {
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	// Start from nothing: the engine tree is created by prepare.
	fs::remove_dir_all(&root.dirs.engine_root).unwrap();
	let launcher = reforgeon_engine::FakeLauncher {
		program: FAKE.into(),
		build_mode: "success".into(),
		run_mode: "run-ok".into(),
	};
	let concrete = NativeRecompEngine::with_parts(
		root.pin.clone(),
		Box::new(launcher),
		Box::new(FileSource::new(root.artifacts.clone())),
		Box::new(DirExtractor),
	)
	.unwrap();
	let engine: &dyn Engine = &concrete;

	assert_eq!(ENGINE_CONTRACT_VERSION, 1);
	assert_eq!(engine.reference().kind, EngineKind::NativeRecomp);
	assert_eq!(engine.reference().commit, root.pin.commit);

	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: false,
	};
	assert_eq!(
		engine.status(&root.dirs).unwrap().state,
		EngineState::NotPrepared
	);
	let prepared = engine
		.prepare(&PrepareRequest { offline: false }, &root.dirs, &mut ctx)
		.unwrap();
	assert_eq!(prepared.state, EngineState::Prepared);
	assert!(engine.verify(&root.dirs, &mut ctx).unwrap().ok);

	let outcome = engine
		.build(&root.build_request(), &root.dirs, &mut ctx)
		.unwrap();
	assert!(outcome.manifest_path.is_file());
	let run = engine
		.run(&root.run_request(), &root.dirs, &mut ctx)
		.unwrap();
	assert_eq!(run.exit_code, Some(0));

	let events = sink.events();
	let finished: Vec<_> = events
		.iter()
		.filter_map(|e| match e {
			EngineEvent::BuildStage {
				name,
				status: StageStatus::Finished,
				..
			} => Some(*name),
			_ => None,
		})
		.collect();
	assert_eq!(finished, StageName::ALL);
	assert!(
		events
			.iter()
			.any(|e| matches!(e, EngineEvent::RunStarted { .. }))
	);
}

#[test]
fn the_registry_needs_a_pin() {
	let e = engine_for("native-recomp", &"a".repeat(40), &PinSet::builtin()).err();
	assert_eq!(e.unwrap().code(), Some("RF-ENGINE-008"));
	let dir = tempfile::tempdir().unwrap();
	let root = FakeEngineRoot::new(dir.path(), FAKE.as_ref()).unwrap();
	let text = format!(
		"schema_version = 1\n[[pins]]\nkind = \"native-recomp\"\ncommit = \"{}\"\n[pins.snapshot]\nname = \"fork\"\nfile = \"fork.tar\"\nsha256 = \"{}\"\n",
		root.pin.commit, root.pin.snapshot.sha256
	);
	let pins = PinSet::from_toml(&text).unwrap();
	let engine = engine_for("native-recomp", &root.pin.commit, &pins).unwrap();
	assert_eq!(engine.reference().commit, root.pin.commit);
	assert!(engine_for("unknown", &root.pin.commit, &pins).is_err());
}
