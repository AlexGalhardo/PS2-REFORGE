// Test helpers run outside #[test] functions, where clippy.toml does not relax unwrap_used.
#![allow(clippy::unwrap_used)]

use std::process::{Command, Output};

/// Every run gets its own data directory: wired commands open it, and a test must never touch
/// the real one.
fn reforge(args: &[&str]) -> Output {
	let dir = tempfile::tempdir().unwrap();
	Command::new(env!("CARGO_BIN_EXE_reforge"))
		.args(args)
		.env("REFORGE_DATA_DIR", dir.path().join("data"))
		.env_remove("REFORGE_OFFLINE")
		.output()
		.unwrap()
}

fn text(bytes: &[u8]) -> String {
	String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn version_prints_and_succeeds() {
	let out = reforge(&["--version"]);
	assert_eq!(out.status.code(), Some(0));
	assert_eq!(
		text(&out.stdout).trim(),
		format!("reforge {}", env!("CARGO_PKG_VERSION"))
	);
}

#[test]
fn help_lists_every_command() {
	let out = reforge(&["--help"]);
	assert_eq!(out.status.code(), Some(0));
	let help = text(&out.stdout);
	for word in [
		"identify",
		"analyze",
		"library",
		"engine",
		"build",
		"run",
		"report",
		"config",
		"doctor",
		"--json",
		"--data-dir",
		"--offline",
	] {
		assert!(help.contains(word), "help is missing {word}");
	}
}

#[test]
fn every_command_is_wired_and_report_answers_from_the_core() {
	// `unimplemented_commands_fail_explicitly` pinned the interim "not implemented" answer of
	// `report`; with the report module wired, the real binary answers with the core's error.
	let out = reforge(&["--json", "report", "SLUS-21672"]);
	assert_eq!(out.status.code(), Some(1));
	let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
	assert_eq!(doc["error"]["code"], "RF-LIB-001");
	assert!(!text(&out.stderr).contains("not implemented"));
}

#[test]
fn usage_errors_exit_2() {
	for args in [
		&[][..],
		&["frobnicate"],
		&["identify"],
		&["build", "bad-id"],
		&["--no-such-flag"],
		&["library", "add"],
	] {
		let out = reforge(args);
		assert_eq!(out.status.code(), Some(2), "{args:?}");
		assert!(!out.stderr.is_empty(), "{args:?}");
	}
}
