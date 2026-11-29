//! The engine's set-up script after seeding: always `--native-only`, outputs checked.

use std::fs;
use std::path::Path;

use reforgeon_engine::{EngineState, SetupScripts};

#[path = "support/script_world.rs"]
#[allow(dead_code, reason = "shared by the script-driven prepare tests")]
mod script_world;
use script_world::{NAMES, archive_bytes, engine, file_of, prepare, world};

#[test]
fn the_command_line_always_carries_native_only() {
	let root = Path::new("data").join("engine").join("955a12562134");
	for bash in [None, Some(Path::new("bash").to_path_buf())] {
		let spec = SetupScripts::new(Path::new("ps").to_path_buf(), bash)
			.setup_spec(&root, Path::new("scratch"));
		let args: Vec<_> = spec.args.iter().map(|a| a.to_string_lossy()).collect();
		assert_eq!(args, ["scripts/setup.sh", "--native-only"]);
		assert_eq!(spec.cwd, root);
	}
}

#[test]
fn setup_runs_with_native_only_and_sees_all_nine_seeded_archives() {
	let w = world("");
	let e = engine(&w);
	let (result, _) = prepare(&e, &w, false);
	let status = result.unwrap();
	assert_eq!(status.state, EngineState::Prepared);
	assert!(status.tools_ok);
	let recorded = fs::read_to_string(w.dirs.engine_root.join("setup-args.txt")).unwrap();
	let lines: Vec<&str> = recorded.lines().collect();
	assert_eq!(lines, ["scripts/setup.sh", "--native-only", "seeded=9"]);
	for name in NAMES {
		let seeded = w.dirs.engine_root.join("downloads").join(file_of(name));
		assert_eq!(fs::read(seeded).unwrap(), archive_bytes(name), "{name}");
	}
	let suffix = std::env::consts::EXE_SUFFIX;
	for tool in ["eerecomp", "vurecomp"] {
		let path = w
			.dirs
			.engine_root
			.join("build")
			.join("tools")
			.join(format!("{tool}{suffix}"));
		assert!(path.is_file(), "{tool}");
	}
}

#[test]
fn a_failing_script_exit_fails_prepare_and_keeps_the_log() {
	let w = world("fail-setup");
	let e = engine(&w);
	let (result, _) = prepare(&e, &w, false);
	assert_eq!(result.unwrap_err().code(), Some("RF-ENGINE-004"));
	let log = fs::read_to_string(w.dirs.logs_root.join("engine-setup.log")).unwrap();
	assert!(log.contains("setup script failed"), "{log}");
	assert!(!w.dirs.engine_root.join(".reforge-prepared.json").exists());
	assert_eq!(e.status(&w.dirs).unwrap().state, EngineState::Partial);
}

#[test]
fn missing_library_folders_fail_prepare() {
	let w = world("skip-libraries");
	let e = engine(&w);
	let err = prepare(&e, &w, false).0.unwrap_err();
	assert_eq!(err.code(), Some("RF-ENGINE-004"));
	assert!(err.to_string().contains("wgpu-native"), "{err}");
}

#[test]
fn a_replaced_seeded_archive_is_detected() {
	let w = world(&format!("replace-seed:{}", file_of("dxc")));
	let e = engine(&w);
	let err = prepare(&e, &w, false).0.unwrap_err();
	assert_eq!(err.code(), Some("RF-ENGINE-004"));
	assert!(err.to_string().contains("dxc"), "{err}");
}
