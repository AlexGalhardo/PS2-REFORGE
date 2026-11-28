//! The extension stays outside the core's workspace and adds nothing the root checks do not
//! cover (EPIC-020 D-2, `FR-GH-001`, `FR-VISION-011`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

const ALLOW_LIST: &[&str] = &["serde", "serde_json", "toml", "clap", "sha2", "thiserror"];
const DEV_ALLOW_LIST: &[&str] = &["proptest", "tempfile"];

fn ext_dir() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn repo_root() -> PathBuf {
	ext_dir().join("..").join("..")
}

fn read_table(path: &Path) -> Table {
	let text = fs::read_to_string(path).expect("read file");
	text.parse::<Table>().expect("valid toml")
}

fn pinned_version(spec: &Value) -> Option<String> {
	match spec {
		Value::String(s) => Some(s.clone()),
		Value::Table(t) => t.get("version").and_then(Value::as_str).map(str::to_owned),
		_ => None,
	}
}

fn section<'a>(table: &'a Table, name: &str) -> Vec<(&'a String, &'a Value)> {
	table
		.get(name)
		.and_then(Value::as_table)
		.map_or_default(|t| t.iter().collect())
}

#[test]
fn no_core_manifest_names_the_extension() {
	let crates = repo_root().join("crates");
	let mut seen = 0;
	for entry in fs::read_dir(&crates).expect("crates dir") {
		let manifest = entry.expect("entry").path().join("Cargo.toml");
		if !manifest.is_file() {
			continue;
		}
		seen += 1;
		let text = fs::read_to_string(&manifest).expect("read manifest");
		assert!(
			!text.contains("reforge-gh3"),
			"{manifest:?} names the extension"
		);
		assert!(
			!text.contains("extensions/"),
			"{manifest:?} points into extensions/"
		);
	}
	assert!(seen >= 5, "expected the core crates, found {seen}");
}

#[test]
fn root_workspace_does_not_include_the_extension() {
	let root = read_table(&repo_root().join("Cargo.toml"));
	let members: Vec<&str> = root
		.get("workspace")
		.and_then(Value::as_table)
		.and_then(|w| w.get("members"))
		.and_then(Value::as_array)
		.expect("members")
		.iter()
		.filter_map(Value::as_str)
		.collect();
	assert_eq!(members, ["crates/*"]);
	assert!(
		root.get("workspace")
			.and_then(|w| w.get("exclude"))
			.is_none()
	);
	let own = read_table(&ext_dir().join("Cargo.toml"));
	assert!(
		own.contains_key("workspace"),
		"the extension needs its own [workspace]"
	);
}

#[test]
fn dependencies_are_allow_listed_and_pinned_like_the_core() {
	let own = read_table(&ext_dir().join("Cargo.toml"));
	let core = read_table(
		&repo_root()
			.join("crates")
			.join("reforge-core")
			.join("Cargo.toml"),
	);
	let mut core_pins: BTreeMap<String, String> = BTreeMap::new();
	for table in ["dependencies", "dev-dependencies"] {
		for (name, spec) in section(&core, table) {
			if let Some(v) = pinned_version(spec) {
				core_pins.insert(name.clone(), v);
			}
		}
	}
	// The other core crates pin `clap` or `thiserror` nowhere; the root lock does not hold
	// them either (see the lock test), so they may not appear until that is decided.
	let mut core_path = 0;
	for (table, allowed) in [
		("dependencies", ALLOW_LIST),
		("dev-dependencies", DEV_ALLOW_LIST),
	] {
		for (name, spec) in section(&own, table) {
			if name == "reforge-core" {
				let path = spec.get("path").and_then(Value::as_str);
				assert_eq!(path, Some("../../crates/reforge-core"));
				core_path += 1;
				continue;
			}
			assert!(
				allowed.contains(&name.as_str()),
				"{name} is not allow-listed in [{table}]"
			);
			let version = pinned_version(spec).expect("version");
			assert!(version.starts_with('='), "{name} is not pinned with =");
			assert_eq!(
				core_pins.get(name.as_str()),
				Some(&version),
				"{name} differs from the version the core pins"
			);
		}
	}
	assert_eq!(core_core_count(core_path), 1);
}

fn core_core_count(n: usize) -> usize {
	n
}

fn lock_packages(path: &Path) -> BTreeMap<String, Vec<(String, Option<String>, bool)>> {
	let lock = read_table(path);
	let mut out: BTreeMap<String, Vec<(String, Option<String>, bool)>> = BTreeMap::new();
	for pkg in lock
		.get("package")
		.and_then(Value::as_array)
		.expect("packages")
	{
		let name = pkg
			.get("name")
			.and_then(Value::as_str)
			.expect("name")
			.to_owned();
		let version = pkg
			.get("version")
			.and_then(Value::as_str)
			.expect("version")
			.to_owned();
		let checksum = pkg
			.get("checksum")
			.and_then(Value::as_str)
			.map(str::to_owned);
		let from_registry = pkg.get("source").is_some();
		out.entry(name)
			.or_default()
			.push((version, checksum, from_registry));
	}
	out
}

#[test]
fn extension_lock_is_a_subset_of_the_root_lock() {
	let own = lock_packages(&ext_dir().join("Cargo.lock"));
	let root = lock_packages(&repo_root().join("Cargo.lock"));
	assert!(own.len() > 10, "the extension lock looks empty");
	for (name, versions) in &own {
		for (version, checksum, from_registry) in versions {
			if name == "reforge-gh3" || !from_registry {
				continue;
			}
			let found = root.get(name).is_some_and(|candidates| {
				candidates
					.iter()
					.any(|(v, c, _)| v == version && c == checksum)
			});
			assert!(
				found,
				"{name} {version} is not in the root lock with the same checksum"
			);
		}
	}
}
