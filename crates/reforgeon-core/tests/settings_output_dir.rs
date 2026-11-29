//! The hidden key `paths.output_dir` (EPIC-025 `TASK-472`): absolute and screened paths only,
//! empty by default, global only, never in a diagnostic bundle.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::path::{Path, PathBuf};

use reforgeon_core::{Core, CoreOptions, GameId, HasErrorCode, Source, registry};
use serde_json::json;

fn open(root: &Path) -> Core {
	Core::open(CoreOptions {
		data_dir: root.join("data"),
		offline: false,
	})
	.expect("open")
}

fn absolute(name: &str) -> String {
	let base = if cfg!(windows) { "C:\u{5c}" } else { "/" };
	format!("{base}{name}")
}

#[test]
fn the_key_is_in_the_registry_as_a_hidden_global_path() {
	let key = registry()
		.into_iter()
		.find(|k| k.name == "paths.output_dir")
		.expect("paths.output_dir is registered");
	assert_eq!(key.value_type, "path");
	assert_eq!(key.default, json!(""));
	assert!(!key.per_game);
	assert!(key.applied);
}

#[test]
fn a_fresh_data_directory_has_an_empty_value() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	let value = core.settings().get("paths.output_dir", None).expect("get");
	assert_eq!(value.value, json!(""));
	assert_eq!(value.source, Source::Default);
}

#[test]
fn an_absolute_folder_is_stored_and_read_back() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	let path = absolute("Games");
	core.settings()
		.set("paths.output_dir", &path, None)
		.expect("set");
	let again = open(dir.path());
	let value = again.settings().get("paths.output_dir", None).expect("get");
	assert_eq!(value.value, json!(path));
	assert_eq!(value.source, Source::Global);
	let reset = again
		.settings()
		.set("paths.output_dir", "", None)
		.expect("an empty value clears the folder");
	assert_eq!(reset.value, json!(""));
}

#[test]
fn a_relative_or_screened_path_is_refused() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	let mut bad = vec![
		"relative/dir".to_owned(),
		"Games".to_owned(),
		"./here".to_owned(),
		format!("{}\nline", absolute("x")),
		format!("{}\0nul", absolute("x")),
	];
	if cfg!(windows) {
		let bs = '\u{5c}';
		for form in [
			format!("{bs}{bs}server{bs}share{bs}x"),
			format!("{bs}{bs}?{bs}C:{bs}x"),
			format!("{bs}{bs}.{bs}C:{bs}x"),
			format!("C:{bs}x{bs}NUL"),
			format!("C:{bs}x:stream"),
			format!("C:{bs}x{bs}a*b"),
		] {
			bad.push(form);
		}
	}
	for value in bad {
		let err = core
			.settings()
			.set("paths.output_dir", &value, None)
			.expect_err(&format!("{value:?} must be refused"));
		assert_eq!(err.code(), Some("RF-CFG-002"), "{value:?}");
	}
	let long = absolute(&"a".repeat(2000));
	assert!(
		core.settings()
			.set("paths.output_dir", &long, None)
			.is_err()
	);
	assert_eq!(
		core.settings()
			.get("paths.output_dir", None)
			.expect("get")
			.value,
		json!("")
	);
}

#[test]
fn the_key_is_global_only() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	let game = GameId::new("SLUS-00000").expect("id");
	let err = core
		.settings()
		.set("paths.output_dir", &absolute("x"), Some(&game))
		.expect_err("per game");
	assert_eq!(err.code(), Some("RF-CFG-004"));
}

#[test]
fn the_value_is_not_in_a_diagnostic_bundle() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	let marker = absolute("secret-output-folder");
	core.settings()
		.set("paths.output_dir", &marker, None)
		.expect("set");
	let report = core.doctor_bundle().expect("bundle");
	let bundle = PathBuf::from(report.bundle_path.expect("bundle path"));
	let mut found = 0;
	let mut stack = vec![bundle];
	while let Some(path) = stack.pop() {
		if path.is_dir() {
			for entry in std::fs::read_dir(&path).expect("list") {
				stack.push(entry.expect("entry").path());
			}
		} else {
			found += 1;
			let text = std::fs::read_to_string(&path).expect("read");
			assert!(!text.contains("secret-output-folder"), "{}", path.display());
			assert!(!text.contains("output_dir"), "{}", path.display());
		}
	}
	assert!(found > 0, "the bundle holds at least one file");
}
