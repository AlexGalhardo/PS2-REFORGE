//! Source guard: a process started by the launcher must not open a terminal on Windows.
//!
//! The launcher becomes a graphical program (EPIC-040 `TASK-843`). A child process that it starts
//! without `CREATE_NO_WINDOW` would then open its own console window. This test reads the
//! non-test code of the three crates that can start a process, lists every `Command::new`, and
//! requires each one to be either gated away from Windows or to set the flag in its function.
//! A new place that is not in `EXPECTED` fails, so it has to be classified here.

use std::fs;
use std::path::{Path, PathBuf};

/// How a place that starts a process is allowed to pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
	/// The function sets `CREATE_NO_WINDOW` for Windows.
	Hidden,
	/// A `cfg` attribute keeps the call off Windows.
	NotWindows,
}

/// Every place that starts a process in non-test code: file under `crates/`, function, class.
const EXPECTED: [(&str, &str, Class); 4] = [
	(
		"reforgeon-core/src/process.rs",
		"terminate",
		Class::NotWindows,
	),
	("reforgeon-engine/src/process.rs", "command", Class::Hidden),
	(
		"reforgeon-engine/src/process.rs",
		"run_utility",
		Class::Hidden,
	),
	(
		"reforgeon-engine/src/process.rs",
		"process_list",
		Class::NotWindows,
	),
];

const CRATES: [&str; 3] = ["reforgeon-core", "reforgeon-engine", "reforgeon-app"];

#[derive(Debug, PartialEq, Eq)]
struct Site {
	file: String,
	function: String,
	class: Option<Class>,
}

fn crates_dir() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
	let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
	for entry in entries {
		let path = entry.map_err(|e| e.to_string())?.path();
		if path.is_dir() {
			rust_files(&path, out)?;
		} else if path.extension().is_some_and(|e| e == "rs") {
			out.push(path);
		}
	}
	Ok(())
}

fn function_name(line: &str) -> Option<String> {
	let trimmed = line.trim_start();
	let pos = trimmed.find("fn ")?;
	let before = &trimmed[..pos];
	if !before
		.split_whitespace()
		.all(|w| matches!(w, "pub" | "const" | "async" | "unsafe") || w.starts_with("pub("))
	{
		return None;
	}
	let name: String = trimmed[pos + 3..]
		.chars()
		.take_while(|c| c.is_alphanumeric() || *c == '_')
		.collect();
	(!name.is_empty()).then_some(name)
}

/// The sites of one file's non-test code. Test code starts at the first column-0 `#[cfg(test)]`.
fn sites_in(file: &str, source: &str) -> Vec<Site> {
	let lines: Vec<&str> = source
		.lines()
		.take_while(|l| *l != "#[cfg(test)]")
		.collect();
	let mut out = Vec::new();
	for (i, line) in lines.iter().enumerate() {
		let code = line.split("//").next().unwrap_or_default();
		if !code.contains("Command::new(") {
			continue;
		}
		let start = (0..=i)
			.rev()
			.find(|&k| function_name(lines[k]).is_some())
			.unwrap_or(0);
		let end = (i + 1..lines.len())
			.find(|&k| function_name(lines[k]).is_some())
			.unwrap_or(lines.len());
		let function = function_name(lines[start]).unwrap_or_default();
		let before = lines[start.saturating_sub(4)..=i].join("\n");
		let window = lines[start..end].join("\n");
		let off_windows = before.contains("#[cfg(unix)]")
			|| before.contains("#[cfg(target_os = \"linux\")]")
			|| before.contains("#[cfg(not(windows))]");
		let class = if off_windows {
			Some(Class::NotWindows)
		} else if window.contains("CREATE_NO_WINDOW") {
			Some(Class::Hidden)
		} else {
			None
		};
		out.push(Site {
			file: file.to_owned(),
			function,
			class,
		});
	}
	out
}

fn all_sites() -> Result<Vec<Site>, String> {
	let mut sites = Vec::new();
	for krate in CRATES {
		let mut files = Vec::new();
		rust_files(&crates_dir().join(krate).join("src"), &mut files)?;
		files.sort();
		for path in files {
			let source = fs::read_to_string(&path).map_err(|e| e.to_string())?;
			let rel = path
				.strip_prefix(crates_dir())
				.map_err(|e| e.to_string())?
				.to_string_lossy()
				.replace('\\', "/");
			sites.extend(sites_in(&rel, &source));
		}
	}
	Ok(sites)
}

#[test]
fn hidden_window_every_process_start_is_classified() -> Result<(), String> {
	let sites = all_sites()?;
	for s in &sites {
		eprintln!(
			"hidden_window: checked {}::{} -> {:?}",
			s.file, s.function, s.class
		);
	}
	let found: Vec<(&str, &str)> = sites
		.iter()
		.map(|s| (s.file.as_str(), s.function.as_str()))
		.collect();
	let expected: Vec<(&str, &str)> = EXPECTED.iter().map(|(f, n, _)| (*f, *n)).collect();
	let mut found_sorted = found.clone();
	found_sorted.sort_unstable();
	let mut expected_sorted = expected.clone();
	expected_sorted.sort_unstable();
	if found_sorted != expected_sorted {
		return Err(format!(
			"the places that start a process changed: found {found_sorted:?}, expected {expected_sorted:?}; classify the new place in EXPECTED"
		));
	}
	Ok(())
}

#[test]
fn hidden_window_no_windows_start_without_the_flag() -> Result<(), String> {
	let sites = all_sites()?;
	let bad: Vec<String> = sites
		.iter()
		.filter(|s| s.class.is_none())
		.map(|s| format!("{}::{}", s.file, s.function))
		.collect();
	if bad.is_empty() {
		Ok(())
	} else {
		Err(format!(
			"these places start a process on Windows without CREATE_NO_WINDOW: {bad:?}"
		))
	}
}

#[test]
fn hidden_window_classes_match_the_table() -> Result<(), String> {
	let sites = all_sites()?;
	for (file, function, class) in EXPECTED {
		let site = sites
			.iter()
			.find(|s| s.file == file && s.function == function)
			.ok_or_else(|| format!("{file}::{function} not found"))?;
		if site.class != Some(class) {
			return Err(format!(
				"{file}::{function} is {:?}, expected {class:?}",
				site.class
			));
		}
	}
	Ok(())
}

#[test]
fn hidden_window_the_scanner_finds_a_start_without_the_flag() {
	let src = "fn start() {\n\tlet c = std::process::Command::new(\"x\");\n}\n";
	let sites = sites_in("x.rs", src);
	assert_eq!(sites.len(), 1);
	assert_eq!(sites[0].function, "start");
	assert_eq!(sites[0].class, None);
	let hidden = "fn start() {\n\tlet c = Command::new(\"x\");\n\t#[cfg(windows)]\n\t{ c.creation_flags(CREATE_NO_WINDOW); }\n}\n";
	assert_eq!(sites_in("x.rs", hidden)[0].class, Some(Class::Hidden));
	let unix = "#[cfg(unix)]\nfn start() {\n\tCommand::new(\"x\");\n}\n";
	assert_eq!(sites_in("x.rs", unix)[0].class, Some(Class::NotWindows));
	let tests = "fn a() {}\n#[cfg(test)]\nmod t { fn b() { Command::new(\"x\"); } }\n";
	assert_eq!(sites_in("x.rs", tests).len(), 0);
}
