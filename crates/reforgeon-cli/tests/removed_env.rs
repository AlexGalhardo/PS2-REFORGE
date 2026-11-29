//! EPIC-028, D-134, D-135, D-136, D-052: the variables `REFORGE_DATA_DIR` and `REFORGE_OFFLINE`
//! are no longer read, and a program that finds one of them set stops before it opens, creates,
//! moves or migrates any folder. The tests start the real binary with a controlled environment:
//! every location variable of the child points into its own temporary folder, so no test can see
//! the real data folders. Nothing here changes the environment of the test process.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn text(bytes: &[u8]) -> String {
	String::from_utf8_lossy(bytes).into_owned()
}

/// The folder in which the default data directory lives when only `home` is set.
fn default_parent(home: &Path) -> PathBuf {
	if cfg!(windows) {
		home.to_path_buf()
	} else if cfg!(target_os = "macos") {
		home.join("Library").join("Application Support")
	} else {
		home.join(".local").join("share")
	}
}

/// A synthetic home with an old data folder and no new one, so that a start that is not stopped
/// would migrate.
struct Home {
	root: tempfile::TempDir,
}

impl Home {
	fn new() -> Self {
		let root = tempfile::tempdir().unwrap();
		let home = Self { root };
		let old = home.parent().join("ps2-reforge");
		fs::create_dir_all(old.join("games")).unwrap();
		fs::write(old.join("note.txt"), "kept").unwrap();
		fs::create_dir_all(home.temp()).unwrap();
		home
	}

	fn home(&self) -> PathBuf {
		self.root.path().join("home")
	}

	fn parent(&self) -> PathBuf {
		default_parent(&self.home())
	}

	fn temp(&self) -> PathBuf {
		self.root.path().join("temp")
	}

	/// Every file, directory and content under the temporary root, for a before and after check.
	fn tree(&self) -> BTreeMap<String, Option<Vec<u8>>> {
		fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
			let Ok(entries) = fs::read_dir(dir) else {
				return;
			};
			for entry in entries.flatten() {
				let path = entry.path();
				let name = path
					.strip_prefix(base)
					.unwrap()
					.to_string_lossy()
					.replace('\\', "/");
				if path.is_dir() {
					out.insert(name, None);
					walk(base, &path, out);
				} else {
					out.insert(name, Some(fs::read(&path).unwrap()));
				}
			}
		}
		let mut out = BTreeMap::new();
		walk(self.root.path(), self.root.path(), &mut out);
		out
	}

	/// A command of the real binary whose whole environment points into this home.
	fn command(&self, args: &[&str]) -> Command {
		let mut command = Command::new(env!("CARGO_BIN_EXE_reforgeon"));
		command
			.args(args)
			.env_clear()
			.env("LOCALAPPDATA", self.home())
			.env("HOME", self.home())
			.env("USERPROFILE", self.home())
			.env("TEMP", self.temp())
			.env("TMP", self.temp())
			.env("TMPDIR", self.temp());
		if cfg!(windows) {
			// The program needs the system folder to start on Windows; it holds no data.
			if let Some(root) = std::env::var_os("SystemRoot") {
				command.env("SystemRoot", root);
			}
		}
		command
	}
}

fn run(command: &mut Command) -> Output {
	command.output().unwrap()
}

/// A value that is not valid Unicode, where the platform has such values.
fn not_unicode() -> OsString {
	#[cfg(windows)]
	{
		use std::os::windows::ffi::OsStringExt;
		OsString::from_wide(&[0x0031, 0xD800])
	}
	#[cfg(unix)]
	{
		use std::os::unix::ffi::OsStringExt;
		OsString::from_vec(vec![b'1', 0xFF])
	}
}

fn assert_stopped(
	home: &Home,
	before: &BTreeMap<String, Option<Vec<u8>>>,
	out: &Output,
	case: &str,
) {
	let stderr = text(&out.stderr);
	assert_eq!(out.status.code(), Some(2), "{case}: {stderr}");
	assert!(stderr.contains("RF-CFG-002"), "{case}: {stderr}");
	assert!(stderr.contains("no longer reads"), "{case}: {stderr}");
	assert!(
		text(&out.stdout).is_empty(),
		"{case}: {}",
		text(&out.stdout)
	);
	assert_eq!(
		&home.tree(),
		before,
		"{case}: nothing may be created, moved or changed"
	);
	assert!(
		home.parent().join("ps2-reforge").join("note.txt").is_file(),
		"{case}: the old folder is still in place"
	);
	assert!(
		!home.parent().join("reforgeon").exists(),
		"{case}: no new folder was made"
	);
}

#[test]
fn an_old_offline_variable_with_any_value_stops_before_the_data_folder_is_touched() {
	for value in ["1", "true", "0", "false", " ", "yes", "garbage-value-1234"] {
		let home = Home::new();
		let before = home.tree();
		let out = run(home
			.command(&["library", "list"])
			.env("REFORGE_OFFLINE", value));
		assert_stopped(&home, &before, &out, value);
		let stderr = text(&out.stderr);
		assert!(stderr.contains("REFORGE_OFFLINE"), "{stderr}");
		assert!(stderr.contains("REFORGEON_OFFLINE"), "{stderr}");
		assert!(!stderr.contains("garbage-value-1234"), "no value: {stderr}");
		assert!(!stderr.contains("REFORGE_DATA_DIR"), "{stderr}");
	}
}

#[test]
fn an_old_data_dir_variable_stops_before_the_data_folder_is_touched() {
	let home = Home::new();
	let elsewhere = home.root.path().join("elsewhere-secret-name");
	fs::create_dir_all(&elsewhere).unwrap();
	let before = home.tree();
	let out = run(home
		.command(&["library", "list"])
		.env("REFORGE_DATA_DIR", &elsewhere));
	assert_stopped(&home, &before, &out, "data dir");
	let stderr = text(&out.stderr);
	assert!(stderr.contains("REFORGE_DATA_DIR"), "{stderr}");
	assert!(stderr.contains("REFORGEON_DATA_DIR"), "{stderr}");
	assert!(
		!stderr.contains("elsewhere-secret-name"),
		"no value: {stderr}"
	);
	assert!(!stderr.contains("REFORGE_OFFLINE"), "{stderr}");
}

#[test]
fn both_old_variables_are_both_named() {
	let home = Home::new();
	let before = home.tree();
	let out = run(home
		.command(&["library", "list"])
		.env("REFORGE_DATA_DIR", home.root.path().join("d"))
		.env("REFORGE_OFFLINE", "1"));
	assert_stopped(&home, &before, &out, "both");
	let stderr = text(&out.stderr);
	for name in [
		"REFORGE_DATA_DIR",
		"REFORGE_OFFLINE",
		"REFORGEON_DATA_DIR",
		"REFORGEON_OFFLINE",
	] {
		assert!(stderr.contains(name), "{name}: {stderr}");
	}
}

/// A name, the variables to set and the arguments of one case.
type Case = (&'static str, Vec<(&'static str, String)>, Vec<&'static str>);

#[test]
fn the_new_name_or_an_explicit_flag_does_not_cancel_the_old_one() {
	let cases: [Case; 4] = [
		(
			"new offline set too",
			vec![
				("REFORGEON_OFFLINE", "1".into()),
				("REFORGE_OFFLINE", "1".into()),
			],
			vec!["library", "list"],
		),
		(
			"--offline",
			vec![("REFORGE_OFFLINE", "1".into())],
			vec!["--offline", "library", "list"],
		),
		(
			"new data dir set too",
			vec![
				("REFORGEON_DATA_DIR", "NEWDIR".into()),
				("REFORGE_DATA_DIR", "OLDDIR".into()),
			],
			vec!["library", "list"],
		),
		(
			"--data-dir",
			vec![("REFORGE_DATA_DIR", "OLDDIR".into())],
			vec!["--data-dir", "FLAGDIR", "library", "list"],
		),
	];
	for (case, vars, args) in cases {
		let home = Home::new();
		let before = home.tree();
		let at = |name: &str| home.root.path().join(name).to_string_lossy().into_owned();
		let args: Vec<String> = args
			.iter()
			.map(|a| match *a {
				"FLAGDIR" => at("flag-dir"),
				other => other.to_owned(),
			})
			.collect();
		let args: Vec<&str> = args.iter().map(String::as_str).collect();
		let mut command = home.command(&args);
		for (name, value) in &vars {
			let value = match value.as_str() {
				"NEWDIR" => at("new-dir"),
				"OLDDIR" => at("old-dir"),
				other => other.to_owned(),
			};
			command.env(name, value);
		}
		let out = run(&mut command);
		assert_stopped(&home, &before, &out, case);
	}
}

#[test]
fn the_error_follows_the_json_mode_and_holds_no_value() {
	let home = Home::new();
	let before = home.tree();
	let out = run(home
		.command(&["--json", "library", "list"])
		.env("REFORGE_OFFLINE", "secret-value-77"));
	assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
	let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
	assert_eq!(doc["error"]["code"], "RF-CFG-002");
	let message = doc["error"]["message"].as_str().unwrap();
	assert!(message.contains("REFORGE_OFFLINE") && message.contains("REFORGEON_OFFLINE"));
	assert!(!text(&out.stdout).contains("secret-value-77"));
	assert!(!text(&out.stderr).contains("secret-value-77"));
	assert_eq!(home.tree(), before);
}

#[test]
fn a_value_that_is_not_valid_unicode_is_set_and_stops_the_program() {
	for name in ["REFORGE_OFFLINE", "REFORGE_DATA_DIR"] {
		let home = Home::new();
		let before = home.tree();
		let out = run(home.command(&["library", "list"]).env(name, not_unicode()));
		assert_stopped(&home, &before, &out, name);
		assert!(text(&out.stderr).contains(name));
	}
}

#[test]
fn an_empty_value_counts_as_not_set() {
	let home = Home::new();
	let out = run(home
		.command(&["--json", "config", "list"])
		.env("REFORGE_OFFLINE", "")
		.env("REFORGE_DATA_DIR", ""));
	assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
	// The normal start of this version: the old folder is migrated.
	assert!(home.parent().join("reforgeon").join("note.txt").is_file());
}

#[test]
fn help_and_version_still_work_and_open_nothing() {
	for args in [&["--version"][..], &["--help"], &["--json", "--version"]] {
		let home = Home::new();
		let before = home.tree();
		let out = run(home
			.command(args)
			.env("REFORGE_OFFLINE", "1")
			.env("REFORGE_DATA_DIR", home.root.path().join("d")));
		assert_eq!(
			out.status.code(),
			Some(0),
			"{args:?}: {}",
			text(&out.stderr)
		);
		assert!(!text(&out.stdout).is_empty(), "{args:?}");
		assert_eq!(home.tree(), before, "{args:?}");
	}
}

#[test]
fn the_old_log_and_reduced_motion_names_are_ignored_without_a_warning() {
	let home = Home::new();
	let out = run(home
		.command(&["--json", "config", "list"])
		.env("REFORGEON_DATA_DIR", home.root.path().join("chosen"))
		.env("REFORGE_LOG", "not-a-level")
		.env("REFORGE_REDUCED_MOTION", "1"));
	assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
	assert!(text(&out.stderr).is_empty(), "{}", text(&out.stderr));
}

#[test]
fn the_new_names_work_as_before() {
	let home = Home::new();
	let data = home.root.path().join("chosen");
	let out = run(home
		.command(&["--json", "config", "list"])
		.env("REFORGEON_DATA_DIR", &data)
		.env("REFORGEON_OFFLINE", "1"));
	assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
	assert!(data.is_dir(), "REFORGEON_DATA_DIR chose the folder");
	assert!(
		home.parent().join("ps2-reforge").join("note.txt").is_file(),
		"an explicit folder never migrates"
	);
	let list: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
	let offline = list.to_string();
	assert!(
		offline.contains("network.allow_toolchain_download"),
		"{offline}"
	);
}

#[test]
fn the_old_variable_is_not_read_as_a_value_when_it_is_not_one_of_the_two() {
	// Only the two named variables stop the program; nothing else with the old prefix does.
	let home = Home::new();
	let out = run(home
		.command(&["--json", "config", "list"])
		.env("REFORGE_SOMETHING_ELSE", "1"));
	assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}
