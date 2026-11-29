//! The dependency review of `EPIC-019` section 6.2 as a test (`TASK-350`). It reads the manifest,
//! the lock file and the output of `cargo tree` with `--locked --offline`, so it needs no network.
#![expect(clippy::unwrap_used, reason = "test code")]

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

fn crate_dir() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lock_file() -> String {
	std::fs::read_to_string(crate_dir().join("../../Cargo.lock")).unwrap()
}

/// `(name, version)` of every package of the lock file.
fn locked_packages() -> Vec<(String, String)> {
	let mut out = Vec::new();
	let mut name = None;
	for line in lock_file().lines() {
		if let Some(n) = line.strip_prefix("name = \"") {
			name = Some(n.trim_end_matches('"').to_owned());
		} else if let (Some(v), Some(n)) = (line.strip_prefix("version = \""), name.take()) {
			out.push((n, v.trim_end_matches('"').to_owned()));
		}
	}
	out
}

fn cargo(args: &[&str]) -> String {
	let cargo = std::env::var_os("CARGO").unwrap();
	let output = Command::new(cargo)
		.args(args)
		.args(["--locked", "--offline"])
		.current_dir(crate_dir())
		.output()
		.unwrap();
	assert!(
		output.status.success(),
		"cargo {args:?}: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	String::from_utf8(output.stdout).unwrap()
}

/// Third-party `name version` pairs of the normal graph on every target.
fn normal_graph() -> BTreeSet<String> {
	cargo(&[
		"tree",
		"-p",
		"reforgeon-mcp",
		"-e",
		"normal",
		"--prefix",
		"none",
		"--target",
		"all",
	])
	.lines()
	.filter(|l| !l.starts_with("reforgeon-mcp "))
	.filter_map(|l| {
		let mut parts = l.split_whitespace();
		let name = parts.next()?;
		let version = parts.next()?.trim_start_matches('v');
		Some(format!("{name} {version}"))
	})
	.collect()
}

/// The packages of the normal dependency graph on every target, measured on 2026-11-29 at the
/// branch point. A difference is a review item, not something to edit away: see the hand-off.
const MEASURED: &[&str] = &[
	"block-buffer 0.12.1",
	"bytes 1.12.2",
	"cfg-if 1.0.5",
	"const-oid 0.10.3",
	"cpufeatures 0.3.1",
	"crypto-common 0.2.2",
	"digest 0.11.3",
	"dyn-clone 1.0.20",
	"equivalent 1.0.3",
	"futures 0.3.34",
	"futures-channel 0.3.34",
	"futures-core 0.3.34",
	"futures-executor 0.3.34",
	"futures-io 0.3.34",
	"futures-macro 0.3.34",
	"futures-sink 0.3.34",
	"futures-task 0.3.34",
	"futures-util 0.3.34",
	"getrandom 0.4.3",
	"hashbrown 0.17.2",
	"hybrid-array 0.4.15",
	"indexmap 2.14.2",
	"itoa 1.0.19",
	"jiff 1.0.3",
	"jiff-core 1.0.2",
	"jiff-static 1.0.3",
	"libc 0.2.191",
	"memchr 2.8.3",
	"mio 1.2.5",
	"once_cell 1.21.4",
	"pastey 0.2.3",
	"percent-encoding 2.3.2",
	"pin-project-lite 0.2.18",
	"portable-atomic 1.15.0",
	"portable-atomic-util 0.2.8",
	"proc-macro2 1.0.107",
	"quote 1.0.47",
	"ref-cast 1.0.27",
	"ref-cast-impl 1.0.27",
	"r-efi 6.0.0",
	"rmcp 3.12.0",
	"schemars 1.2.3",
	"schemars_derive 1.2.3",
	"serde 1.0.229",
	"serde_core 1.0.229",
	"serde_derive 1.0.229",
	"serde_derive_internals 0.30.0",
	"serde_json 1.0.154",
	"sha2 0.11.2",
	"slab 0.4.12",
	"socket2 0.6.5",
	"syn 2.0.119",
	"syn 3.0.10",
	"thiserror 2.0.21",
	"thiserror-impl 2.0.21",
	"tinyvec 1.13.3",
	"tokio 1.54.1",
	"tokio-macros 2.7.2",
	"tokio-util 0.7.20",
	"tracing 0.1.44",
	"tracing-attributes 0.1.31",
	"tracing-core 0.1.36",
	"typenum 1.20.1",
	"unicode-general-category 1.1.0",
	"unicode-ident 1.0.27",
	"unicode-normalization 0.1.26",
	"uuid 1.29.3",
	"wasi 0.11.1+wasi-snapshot-preview1",
	"windows-link 0.2.1",
	"windows-sys 0.61.2",
	"zmij 1.0.23",
];

const FORBIDDEN: &[&str] = &[
	"reqwest",
	"hyper",
	"axum",
	"http",
	"tonic",
	"native-tls",
	"rustls",
	"openssl",
	"tracing-subscriber",
];

#[test]
fn the_lock_file_has_the_two_approved_pins() {
	let packages = locked_packages();
	for (name, version) in [("rmcp", "3.12.0"), ("tokio", "1.54.1")] {
		let found: Vec<_> = packages.iter().filter(|(n, _)| n == name).collect();
		assert_eq!(found.len(), 1, "{name}: {found:?}");
		assert_eq!(found[0].1, version, "{name}");
	}
}

#[test]
fn the_manifest_declares_exact_pins_and_only_the_planned_features() {
	let manifest = std::fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
	let line = |prefix: &str| {
		manifest
			.lines()
			.find(|l| l.starts_with(prefix))
			.unwrap_or_default()
			.to_owned()
	};
	assert_eq!(
		line("rmcp ="),
		r#"rmcp = { version = "=3.12.0", default-features = false, features = ["server", "transport-io"] }"#
	);
	assert_eq!(
		line("tokio ="),
		r#"tokio = { version = "=1.54.1", default-features = false, features = ["rt", "io-std", "io-util", "sync", "time"] }"#
	);
	// Every dependency of the crate is an exact pin: no range, no path to the command line crate.
	let mut in_dependencies = false;
	for l in manifest.lines() {
		if l.starts_with('[') {
			in_dependencies = l == "[dependencies]" || l == "[dev-dependencies]";
		} else if in_dependencies && !l.trim().is_empty() {
			assert!(
				l.contains("\"=") || l.contains("path = \"../reforgeon-"),
				"not an exact pin: {l}"
			);
			assert!(!l.contains("reforgeon-cli"), "{l}");
		}
	}
}

#[test]
fn the_normal_graph_is_the_measured_set() {
	let measured: BTreeSet<String> = MEASURED.iter().map(|s| (*s).to_owned()).collect();
	let graph = normal_graph();
	let added: Vec<_> = graph.difference(&measured).collect();
	let removed: Vec<_> = measured.difference(&graph).collect();
	assert!(
		added.is_empty() && removed.is_empty(),
		"new packages: {added:?}; missing packages: {removed:?}"
	);
}

#[test]
fn no_network_stack_and_no_log_subscriber_is_in_the_graph() {
	let names: BTreeSet<String> = normal_graph()
		.iter()
		.filter_map(|p| p.split(' ').next().map(str::to_owned))
		.collect();
	for forbidden in FORBIDDEN {
		assert!(!names.contains(*forbidden), "{forbidden} is in the graph");
	}
}

#[test]
fn no_feature_outside_the_review_is_enabled() {
	let tree = cargo(&[
		"tree",
		"-p",
		"reforgeon-mcp",
		"-e",
		"features",
		"--target",
		"all",
	]);
	for feature in [
		"auth",
		"client",
		"reqwest",
		"server-side-http",
		"transport-child-process",
		"transport-streamable-http-server",
		"skills-fs",
		"elicitation",
		"request-state",
		"macros",
		"chrono",
		"base64",
	] {
		let needle = format!("rmcp feature \"{feature}\"");
		assert!(
			!tree.lines().any(|l| l.contains(&needle)),
			"rmcp feature {feature} is enabled"
		);
	}
	// What rmcp's own features pull from tokio is known (6.2): `net` and `macros` are active,
	// `rt-multi-thread`, `process`, `fs` and `signal` are not.
	for feature in ["rt-multi-thread", "process", "fs", "signal", "full"] {
		let needle = format!("tokio feature \"{feature}\"");
		assert!(
			!tree.lines().any(|l| l.contains(&needle)),
			"tokio feature {feature} is enabled"
		);
	}
}

#[test]
fn the_crate_source_has_no_unsafe_socket_or_subscriber() {
	let mut checked = 0;
	for entry in std::fs::read_dir(crate_dir().join("src")).unwrap() {
		let path = entry.unwrap().path();
		if path.extension().is_some_and(|e| e == "rs") {
			let text = std::fs::read_to_string(&path).unwrap();
			for word in [
				"unsafe",
				"tokio::net",
				"std::net",
				"TcpStream",
				"TcpListener",
				"UdpSocket",
				"UnixListener",
				"UnixStream",
				"tracing_subscriber",
				"set_global_default",
			] {
				assert!(!text.contains(word), "{} has {word}", path.display());
			}
			checked += 1;
		}
	}
	assert!(checked >= 2, "the scan found {checked} source files");
}
