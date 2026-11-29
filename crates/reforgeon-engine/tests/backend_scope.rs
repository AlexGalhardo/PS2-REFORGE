//! `PS2_GPU_BACKEND` belongs to a game run only. The specs of a build, a preparation, a download
//! and an extraction are made in several places (some of them inside private code, out of reach of
//! a test), so this test reads the sources and pins where a back end may be set.

#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::path::Path;

fn sources() -> Vec<(String, String)> {
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
	let mut out = Vec::new();
	for entry in fs::read_dir(dir).unwrap() {
		let path = entry.unwrap().path();
		if path.extension().is_some_and(|e| e == "rs") {
			let name = path.file_name().unwrap().to_string_lossy().into_owned();
			out.push((name, fs::read_to_string(&path).unwrap()));
		}
	}
	out
}

#[test]
fn only_the_two_game_run_specs_take_the_backend_from_the_typed_choice() {
	let mut from_choice = 0;
	for (name, text) in sources() {
		for line in text.lines().map(str::trim) {
			if line.starts_with("gpu_backend: gpu_backend_value(") {
				assert_eq!(name, "launcher.rs", "{line}");
				from_choice += 1;
			}
		}
	}
	// `PortScriptLauncher::run_spec` and `FakeLauncher::run_spec`.
	assert_eq!(from_choice, 2);
}

#[test]
fn no_other_spec_sets_a_backend_literal() {
	for (name, text) in sources() {
		// The unit tests of `process.rs` build a spec with a value on purpose.
		if name == "process.rs" {
			continue;
		}
		for line in text.lines().map(str::trim) {
			assert!(
				!line.starts_with("gpu_backend: Some("),
				"{name}: a spec sets the back end from a literal: {line}"
			);
		}
	}
}

#[test]
fn the_build_and_setup_specs_name_no_backend() {
	for (name, text) in sources() {
		if name != "launcher.rs" {
			continue;
		}
		// Every `ProcessSpec` of this file but the two run specs ends with `gpu_backend: None`.
		let specs = text.matches("ProcessSpec {").count();
		let none = text.matches("gpu_backend: None,").count();
		let choice = text.matches("gpu_backend: gpu_backend_value(").count();
		// The `Launcher` trait and the `impl` headers also contain the words, but not a literal
		// with a `gpu_backend:` field; compare the literals only.
		assert!(specs >= none + choice, "{specs} < {none} + {choice}");
		assert_eq!(choice, 2);
		assert_eq!(
			none, 4,
			"portable, setup, the build specs of both launchers"
		);
	}
}
