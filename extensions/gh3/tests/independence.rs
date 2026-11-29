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
			!text.contains("reforgeon-gh3"),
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
			.join("reforgeon-core")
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
			if name == "reforgeon-core" {
				let path = spec.get("path").and_then(Value::as_str);
				assert_eq!(path, Some("../../crates/reforgeon-core"));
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
	assert_eq!(core_path, 1);
}

/// `(version, checksum, source)` of every locked package, by name.
type Locked = BTreeMap<String, Vec<(String, Option<String>, Option<String>)>>;

fn parse_lock(text: &str) -> Locked {
	let lock: Table = text.parse().expect("valid lock");
	let mut out: Locked = BTreeMap::new();
	for pkg in lock
		.get("package")
		.and_then(Value::as_array)
		.expect("packages")
	{
		let field = |key: &str| pkg.get(key).and_then(Value::as_str).map(str::to_owned);
		out.entry(field("name").expect("name")).or_default().push((
			field("version").expect("version"),
			field("checksum"),
			field("source"),
		));
	}
	out
}

/// Registry and git packages of `own` that `root` does not lock with the same version,
/// checksum and source. Path packages (the extension itself, `reforgeon-core`) are skipped.
fn missing_from_root(own: &Locked, root: &Locked) -> Vec<String> {
	let mut missing = Vec::new();
	for (name, versions) in own {
		for (version, checksum, source) in versions {
			if source.is_none() {
				continue;
			}
			let found = root.get(name).is_some_and(|candidates| {
				candidates
					.iter()
					.any(|(v, c, s)| v == version && c == checksum && s == source)
			});
			if !found {
				missing.push(format!("{name} {version}"));
			}
		}
	}
	missing
}

#[test]
fn extension_lock_is_a_subset_of_the_root_lock() {
	let own = parse_lock(&fs::read_to_string(ext_dir().join("Cargo.lock")).expect("own lock"));
	let root = parse_lock(&fs::read_to_string(repo_root().join("Cargo.lock")).expect("root lock"));
	assert!(own.len() > 10, "the extension lock looks empty");
	assert!(
		own.values()
			.flatten()
			.any(|(_, _, source)| source.is_some()),
		"the extension lock holds no registry package: the check would compare nothing"
	);
	let missing = missing_from_root(&own, &root);
	assert!(
		missing.is_empty(),
		"not in the root lock with the same version, checksum and source: {missing:?}"
	);
}

#[test]
fn the_subset_check_fails_on_a_package_the_root_lock_lacks() {
	let registry = "registry+https://github.com/rust-lang/crates.io-index";
	let lock = |extra: &str| {
		format!(
			"version = 4
[[package]]
name = \"a\"
version = \"1.0.0\"
source = \"{registry}\"
checksum = \"aa\"
{extra}"
		)
	};
	let root = parse_lock(&lock(""));
	assert_eq!(
		missing_from_root(&parse_lock(&lock("")), &root),
		Vec::<String>::new()
	);
	let unknown = "[[package]]
name = \"b\"
version = \"1.0.0\"
source = \"registry+x\"
checksum = \"bb\"
";
	assert_eq!(
		missing_from_root(&parse_lock(&lock(unknown)), &root),
		["b 1.0.0"]
	);
	let other_version = lock("").replace("1.0.0", "1.0.1");
	assert_eq!(
		missing_from_root(&parse_lock(&other_version), &root),
		["a 1.0.1"]
	);
	let other_sum = lock("").replace("\"aa\"", "\"zz\"");
	assert_eq!(
		missing_from_root(&parse_lock(&other_sum), &root),
		["a 1.0.0"]
	);
	let other_source = lock("").replace(
		"registry+https://github.com/rust-lang/crates.io-index",
		"git+https://example.invalid/x",
	);
	assert_eq!(
		missing_from_root(&parse_lock(&other_source), &root),
		["a 1.0.0"]
	);
}
