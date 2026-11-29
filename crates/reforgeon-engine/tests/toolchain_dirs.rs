//! The child `PATH` is the engine's own directory list, in its own order.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::path::{Path, PathBuf};

use reforgeon_engine::{bash_path, child_path_dirs, toolchain_dirs};

const PORTABLE: &str = include_str!("fixtures/fork-pins/portable.ps1.txt");

/// The entries of the `$env:Path = (@( ... ) -join ';')` assignment, as written in the script.
fn script_path_entries() -> Vec<String> {
	let start = PORTABLE
		.find("$env:Path = (@(")
		.expect("the fixture holds the PATH assignment");
	let text = &PORTABLE[start..];
	let end = text.find(") -join").expect("the assignment ends");
	text["$env:Path = (@(".len()..end]
		.split(',')
		.map(|e| e.trim().trim_matches('"').to_owned())
		.filter(|e| !e.is_empty())
		.collect()
}

fn engine_root() -> PathBuf {
	Path::new("data").join("engine").join("955a12562134")
}

#[test]
fn the_seven_directories_equal_the_script_assignment_in_order() {
	let entries = script_path_entries();
	assert_eq!(entries.len(), 8, "{entries:?}");
	assert_eq!(entries[7], r"$env:SystemRoot\System32");
	let root = engine_root();
	let base = root.join("tools").join("portable");
	let expected: Vec<PathBuf> = entries[..7]
		.iter()
		.map(|e| {
			let rel = e
				.strip_prefix(r"$root\")
				.expect("a path under the tools root");
			rel.split('\\').fold(base.clone(), |p, part| p.join(part))
		})
		.collect();
	assert_eq!(toolchain_dirs(&root), expected);
}

#[test]
fn only_system32_may_lie_outside_the_toolchain() {
	let root = engine_root();
	let base = root.join("tools").join("portable");
	let all = child_path_dirs(&root);
	let outside: Vec<&PathBuf> = all.iter().filter(|d| !d.starts_with(&base)).collect();
	if cfg!(windows) {
		assert_eq!(outside.len(), 1);
		assert!(outside[0].ends_with("System32"));
		assert_eq!(all.last(), outside.first().copied());
	} else {
		assert_eq!(outside.len(), 0);
	}
	assert!(toolchain_dirs(&root).iter().all(|d| d.starts_with(&base)));
}

#[test]
fn bash_is_the_mingit_bash() {
	let root = engine_root();
	assert_eq!(
		bash_path(&root),
		root.join("tools")
			.join("portable")
			.join("mingit")
			.join("usr")
			.join("bin")
			.join("bash.exe")
	);
	assert!(toolchain_dirs(&root).contains(&bash_path(&root).parent().unwrap().to_path_buf()));
}
