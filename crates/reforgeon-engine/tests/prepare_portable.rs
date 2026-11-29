//! The engine's portable toolchain script, run as a supervised child (a fixture stands in).
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::path::Path;

use reforgeon_engine::{EngineEvent, EngineState, SetupScripts};

#[path = "support/script_world.rs"]
#[allow(dead_code, reason = "shared by the script-driven prepare tests")]
mod script_world;
use script_world::{engine, prepare, world};

fn names_in(dir: &Path) -> Vec<String> {
	let mut names: Vec<String> = fs::read_dir(dir)
		.unwrap()
		.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
		.collect();
	names.sort();
	names
}

#[test]
fn the_script_gets_the_documented_arguments() {
	let w = world("");
	let e = engine(&w);
	let (result, _) = prepare(&e, &w, false);
	assert_eq!(result.unwrap().state, EngineState::Prepared);
	let recorded = fs::read_to_string(w.dirs.engine_root.join("portable-args.txt")).unwrap();
	let tools = w.dirs.engine_root.join("tools").join("portable");
	let expected = [
		"-NoProfile",
		"-ExecutionPolicy",
		"Bypass",
		"-File",
		r"scripts\portable.ps1",
		"-Dir",
		&tools.to_string_lossy(),
		"-KeepArchives",
		"-ForApp",
	];
	assert_eq!(recorded.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn the_spec_is_fixed_and_runs_in_the_engine_root() {
	let root = Path::new("data").join("engine").join("955a12562134");
	let spec = SetupScripts::new(Path::new("ps").to_path_buf(), None)
		.portable_spec(&root, Path::new("scratch"));
	assert_eq!(spec.cwd, root);
	assert_eq!(spec.args.len(), 9);
	assert_eq!(
		spec.path_dirs.first().unwrap(),
		&root
			.join("tools")
			.join("portable")
			.join("llvm-mingw")
			.join("bin")
	);
}

#[test]
fn only_the_engine_directory_and_the_shared_folders_are_written() {
	let w = world("");
	let e = engine(&w);
	prepare(&e, &w, false).0.unwrap();
	let data = w.dirs.engine_root.parent().unwrap().parent().unwrap();
	assert_eq!(names_in(data), ["cache", "engine", "logs"]);
	assert_eq!(names_in(&data.join("engine")), ["955a12562134"]);
	let cache = names_in(&data.join("cache"));
	assert!(
		cache
			.iter()
			.all(|n| ["downloads", "locks", "scratch"].contains(&n.as_str())),
		"{cache:?}"
	);
	let scratch = data.join("cache").join("scratch");
	assert!(!scratch.join("prepare-portable").exists());
}

#[test]
fn progress_lines_become_download_events() {
	let w = world("");
	let e = engine(&w);
	let (result, events) = prepare(&e, &w, false);
	result.unwrap();
	assert!(events.iter().any(|e| matches!(
		e,
		EngineEvent::DownloadProgress { item, bytes_done: 10, bytes_total: 100 } if item == "toolchain"
	)));
}

#[test]
fn a_missing_marker_fails_naming_the_tool() {
	for name in [
		"llvm-mingw",
		"cmake",
		"ninja",
		"python",
		"mingit",
		"busybox",
	] {
		let w = world(&format!("skip-marker:{name}"));
		let e = engine(&w);
		let (result, _) = prepare(&e, &w, false);
		let err = result.unwrap_err();
		assert_eq!(err.code(), Some("RF-ENGINE-003"), "{name}");
		assert!(err.to_string().contains(name), "{err}");
		assert_eq!(e.status(&w.dirs).unwrap().state, EngineState::Partial);
		assert!(w.dirs.logs_root.join("engine-portable.log").is_file());
	}
}

#[test]
fn a_failing_script_keeps_its_log_and_leaves_no_record() {
	let w = world("fail-portable");
	let e = engine(&w);
	let (result, _) = prepare(&e, &w, false);
	let err = result.unwrap_err();
	assert_eq!(err.code(), Some("RF-ENGINE-003"));
	let log = fs::read_to_string(w.dirs.logs_root.join("engine-portable.log")).unwrap();
	assert!(log.contains("portable script failed"), "{log}");
	assert_eq!(e.status(&w.dirs).unwrap().state, EngineState::Partial);
	assert!(!w.dirs.engine_root.join(".reforge-prepared.json").exists());
}
