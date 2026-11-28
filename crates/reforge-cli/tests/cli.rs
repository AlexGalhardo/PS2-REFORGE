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

fn non_unicode_arg() -> std::ffi::OsString {
	#[cfg(unix)]
	{
		use std::os::unix::ffi::OsStringExt;
		std::ffi::OsString::from_vec(b"caf\xe9.iso".to_vec())
	}
	#[cfg(windows)]
	{
		use std::os::windows::ffi::OsStringExt;
		std::ffi::OsString::from_wide(&[0x0061, 0xD800, 0x0062])
	}
}

#[test]
fn non_unicode_argument_is_a_coded_usage_error_never_a_panic() {
	for json in [false, true] {
		let dir = tempfile::tempdir().unwrap();
		let mut cmd = Command::new(env!("CARGO_BIN_EXE_reforge"));
		if json {
			cmd.arg("--json");
		}
		let out = cmd
			.arg("identify")
			.arg(non_unicode_arg())
			.env("REFORGE_DATA_DIR", dir.path().join("data"))
			.output()
			.unwrap();
		assert_eq!(out.status.code(), Some(2), "json={json}");
		let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
		assert!(all.contains("RF-CFG-004"), "json={json}: {all}");
		assert!(!all.contains("panicked"), "json={json}: {all}");
	}
}

#[test]
fn empty_data_dir_flag_exits_2_and_creates_nothing() {
	for args in [
		&["--data-dir", "", "library", "list"][..],
		&["--data-dir=", "library", "list"],
	] {
		let cwd = tempfile::tempdir().unwrap();
		let out = Command::new(env!("CARGO_BIN_EXE_reforge"))
			.args(args)
			.current_dir(cwd.path())
			.env_remove("REFORGE_DATA_DIR")
			.env_remove("REFORGE_OFFLINE")
			.output()
			.unwrap();
		assert_eq!(out.status.code(), Some(2), "{args:?}");
		assert!(text(&out.stderr).contains("RF-CFG-004"), "{args:?}");
		assert_eq!(
			std::fs::read_dir(cwd.path()).unwrap().count(),
			0,
			"{args:?}"
		);
	}
}
