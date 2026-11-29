//! A fresh data directory builds with the engine pinned by the release: the default of
//! `engine.commit` equals the last `native-recomp` commit of the built-in pin (EPIC-025
//! TASK-471, AC-5). The test parses the pin file itself, so a new pin without a new default
//! fails here.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::Path;

use reforgeon_core::{Core, CoreOptions, HasErrorCode, Source, registry};
use reforgeon_engine::{PinSet, engine_for};
use serde_json::Value;

const KIND: &str = "native-recomp";

fn last_pinned_commit_from(text: &str) -> Result<String, String> {
	let doc: toml::Table = text.parse().map_err(|e| format!("pin file: {e}"))?;
	let pins = doc
		.get("pins")
		.and_then(toml::Value::as_array)
		.ok_or("pin file has no pins")?;
	pins.iter()
		.filter(|p| p.get("kind").and_then(toml::Value::as_str) == Some(KIND))
		.filter_map(|p| p.get("commit").and_then(toml::Value::as_str))
		.next_back()
		.map(str::to_owned)
		.ok_or_else(|| format!("no {KIND} pin in the pin file"))
}

fn last_pinned_commit() -> String {
	let path =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../reforgeon-engine/src/builtin_pin.toml");
	let text = fs::read_to_string(&path).expect("read the pin file");
	last_pinned_commit_from(&text).expect("the pin file holds a native-recomp pin")
}

fn open(root: &Path) -> Core {
	Core::open(CoreOptions {
		data_dir: root.join("data"),
		offline: false,
	})
	.expect("open")
}

#[test]
fn the_registry_default_is_the_last_built_in_pin() {
	let commit = last_pinned_commit();
	assert_eq!(commit.len(), 40, "the pin file holds a full commit");
	let key = registry()
		.into_iter()
		.find(|k| k.name == "engine.commit")
		.expect("engine.commit is in the registry");
	assert_eq!(key.default, Value::String(commit));
}

#[test]
fn a_fresh_data_directory_reports_the_pin_as_the_default() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	let value = core
		.settings()
		.get("engine.commit", None)
		.expect("get engine.commit");
	assert_eq!(value.source, Source::Default);
	assert_eq!(value.value, Value::String(last_pinned_commit()));
}

#[test]
fn the_default_names_an_engine_the_builder_accepts() {
	let commit = last_pinned_commit();
	engine_for(KIND, &commit, &PinSet::builtin()).expect("engine_for accepts the default");
}

#[test]
fn a_fresh_install_has_an_engine_status_instead_of_rf_engine_008() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	core.engine_status()
		.expect("status of the pinned engine on a fresh directory");
}

#[test]
fn an_explicit_pinned_choice_still_works() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	let commit = last_pinned_commit();
	core.settings()
		.set("engine.commit", &commit, None)
		.expect("set the pinned commit");
	core.engine_status().expect("status with the explicit pin");
}

#[test]
fn an_override_that_is_not_pinned_still_fails_with_rf_engine_008() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	core.settings()
		.set("engine.commit", &"0".repeat(40), None)
		.expect("a well-formed commit is accepted by the setting");
	let err = core.engine_status().expect_err("not a pinned commit");
	assert_eq!(err.code(), Some("RF-ENGINE-008"));
	assert_eq!(err.exit_code(), 20);
}

#[test]
fn a_malformed_override_is_refused_by_the_setting() {
	let dir = tempfile::tempdir().expect("temp dir");
	let core = open(dir.path());
	let err = core
		.settings()
		.set("engine.commit", "not-a-commit", None)
		.expect_err("bad value");
	assert_eq!(err.code(), Some("RF-CFG-002"));
}

#[test]
fn the_pin_parser_picks_the_last_native_recomp_entry() {
	let text = "schema_version = 1\n\
		[[pins]]\nkind = \"native-recomp\"\ncommit = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n\
		[[pins]]\nkind = \"other\"\ncommit = \"cccccccccccccccccccccccccccccccccccccccc\"\n\
		[[pins]]\nkind = \"native-recomp\"\ncommit = \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"\n";
	assert_eq!(
		last_pinned_commit_from(text).as_deref(),
		Ok("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
	);
	assert!(last_pinned_commit_from("schema_version = 1").is_err());
}
