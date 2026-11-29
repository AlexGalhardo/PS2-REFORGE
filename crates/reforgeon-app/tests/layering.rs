//! Layering and licence structure of the application crate (EPIC-008 AC-5, AC-11, AC-12).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const PINNED: &[&str] = &["slint", "slint-build", "i-slint-backend-testing"];
const PIN_VERSION: &str = "1.19.1";
const FORBIDDEN_FEATURES: &[&str] = &["mcp", "live-preview", "system-testing", "gettext"];

fn root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn metadata() -> Value {
	let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
	let out = Command::new(cargo)
		.args(["metadata", "--format-version", "1", "--locked", "--offline"])
		.current_dir(root())
		.output()
		.expect("cargo metadata starts");
	assert!(
		out.status.success(),
		"cargo metadata failed (run `cargo fetch --locked` once: the offline metadata needs every locked package, other targets included): {}",
		String::from_utf8_lossy(&out.stderr)
	);
	serde_json::from_slice(&out.stdout).expect("metadata is JSON")
}

fn members(meta: &Value) -> Vec<&Value> {
	let ids: Vec<&str> = meta["workspace_members"]
		.as_array()
		.expect("members")
		.iter()
		.filter_map(Value::as_str)
		.collect();
	meta["packages"]
		.as_array()
		.expect("packages")
		.iter()
		.filter(|p| ids.contains(&p["id"].as_str().unwrap_or_default()))
		.collect()
}

fn deps_of(package: &Value) -> Vec<(String, Option<String>, Vec<String>)> {
	package["dependencies"]
		.as_array()
		.expect("deps")
		.iter()
		.map(|d| {
			(
				d["name"].as_str().unwrap_or_default().to_owned(),
				d["kind"].as_str().map(str::to_owned),
				d["features"].as_array().map_or_default(|f| {
					f.iter()
						.filter_map(|x| x.as_str().map(str::to_owned))
						.collect()
				}),
			)
		})
		.collect()
}

fn is_slint(name: &str) -> bool {
	name == "reforgeon-app"
		|| name == "slint"
		|| name.starts_with("slint-")
		|| name.starts_with("i-slint-")
}

#[test]
fn no_other_workspace_crate_depends_on_the_app_or_slint() {
	let meta = metadata();
	for package in members(&meta) {
		let name = package["name"].as_str().unwrap_or_default();
		if name == "reforgeon-app" {
			continue;
		}
		for (dep, _, _) in deps_of(package) {
			assert!(!is_slint(&dep), "{name} depends on {dep}");
		}
	}
}

#[test]
fn the_app_depends_on_the_core_only_among_workspace_crates() {
	let meta = metadata();
	let all = members(&meta);
	let names: Vec<&str> = all.iter().filter_map(|p| p["name"].as_str()).collect();
	let app = all
		.iter()
		.find(|p| p["name"] == "reforgeon-app")
		.expect("app is a member");
	for (dep, kind, _) in deps_of(app) {
		if !names.contains(&dep.as_str()) {
			continue;
		}
		match kind.as_deref() {
			// Test fixtures only: the synthetic disc and ELF builders.
			Some("dev") => assert!(
				dep == "reforgeon-disc" || dep == "reforgeon-analysis",
				"unexpected dev-dependency {dep}"
			),
			_ => assert_eq!(dep, "reforgeon-core", "unexpected dependency {dep}"),
		}
	}
	assert_eq!(app["license"], "GPL-3.0-only");
}

#[test]
fn slint_features_exclude_the_debug_channels() {
	let meta = metadata();
	let all = members(&meta);
	let app = all
		.iter()
		.find(|p| p["name"] == "reforgeon-app")
		.expect("app is a member");
	for (dep, _, features) in deps_of(app) {
		if !is_slint(&dep) {
			continue;
		}
		for feature in features {
			assert!(
				!FORBIDDEN_FEATURES.contains(&feature.as_str())
					&& !feature.starts_with("unstable-"),
				"{dep} enables the forbidden feature {feature}"
			);
		}
	}
}

#[test]
fn slint_pins_are_exact_in_the_manifest_and_the_lock() {
	let meta = metadata();
	let all = members(&meta);
	let app = all
		.iter()
		.find(|p| p["name"] == "reforgeon-app")
		.expect("app is a member");
	for pin in PINNED {
		let req = app["dependencies"]
			.as_array()
			.expect("deps")
			.iter()
			.find(|d| d["name"] == *pin)
			.unwrap_or_else(|| panic!("{pin} is not a dependency"))["req"]
			.as_str()
			.unwrap_or_default()
			.to_owned();
		assert_eq!(req, format!("={PIN_VERSION}"), "{pin} is not pinned");
	}
	let lock = fs::read_to_string(root().join("Cargo.lock")).expect("lock");
	for pin in PINNED {
		let wanted = format!("name = \"{pin}\"\nversion = \"{PIN_VERSION}\"\n");
		assert!(
			lock.replace("\r\n", "\n").contains(&wanted),
			"{pin} {PIN_VERSION} missing from the lock"
		);
	}
	for line in lock.lines().filter(|l| l.starts_with("version = \"1.19")) {
		assert!(!line.contains('-'), "pre-release in the lock: {line}");
	}
}

fn section(text: &str, header: &str) -> Vec<String> {
	let mut lines = Vec::new();
	let mut inside = false;
	for line in text.lines() {
		let trimmed = line.trim();
		if trimmed.starts_with('[') {
			inside = trimmed == header;
			continue;
		}
		if inside && !trimmed.is_empty() && !trimmed.starts_with('#') {
			lines.push(trimmed.to_owned());
		}
	}
	lines
}

#[test]
fn lint_tables_deny_unsafe_and_match_the_workspace() {
	let workspace = fs::read_to_string(root().join("Cargo.toml")).expect("root manifest");
	let app = fs::read_to_string(root().join("crates/reforgeon-app/Cargo.toml")).expect("manifest");
	assert_eq!(
		section(&app, "[lints.rust]"),
		vec!["unsafe_code = \"deny\""]
	);
	let expected = section(&workspace, "[workspace.lints.clippy]");
	assert!(expected.len() > 1);
	assert_eq!(section(&app, "[lints.clippy]"), expected);
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
	for entry in fs::read_dir(dir).expect("dir") {
		let path = entry.expect("entry").path();
		if path.is_dir() {
			rust_files(&path, out);
		} else if path.extension().is_some_and(|e| e == "rs") {
			out.push(path);
		}
	}
}

#[test]
fn project_code_has_no_unsafe() {
	let base = Path::new(env!("CARGO_MANIFEST_DIR"));
	let mut files = vec![base.join("build.rs")];
	rust_files(&base.join("src"), &mut files);
	for file in files {
		let text = fs::read_to_string(&file).expect("source");
		for (n, line) in text.lines().enumerate() {
			let code = line.split("//").next().unwrap_or_default();
			assert!(
				!code.contains("unsafe") && !code.contains("allow(unsafe_code"),
				"{}:{} uses unsafe",
				file.display(),
				n + 1
			);
		}
	}
}
