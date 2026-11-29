//! No literal visual value and no user text outside the tokens and `@tr` in the components
//! and screens (EPIC-008 AC-4).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::{Path, PathBuf};

fn slint_files(dir: &Path, out: &mut Vec<PathBuf>) {
	let Ok(entries) = fs::read_dir(dir) else {
		return;
	};
	for entry in entries {
		let path = entry.expect("entry").path();
		if path.is_dir() {
			slint_files(&path, out);
		} else if path.extension().is_some_and(|e| e == "slint") {
			out.push(path);
		}
	}
}

fn code_lines(text: &str) -> Vec<(usize, String)> {
	text.lines()
		.enumerate()
		.map(|(i, l)| (i + 1, l.split("//").next().unwrap_or_default().to_owned()))
		.filter(|(_, l)| {
			!l.trim_start().starts_with("import ") && !l.trim_start().starts_with("export {")
		})
		.collect()
}

/// Removes `@tr(...)` calls, whose first string is translatable text.
fn strip_tr(line: &str) -> String {
	let mut out = String::new();
	let mut rest = line;
	while let Some(at) = rest.find("@tr(") {
		out.push_str(&rest[..at]);
		let after = &rest[at + 4..];
		let mut depth = 1;
		let mut end = after.len();
		let mut in_str = false;
		let mut prev = ' ';
		for (i, c) in after.char_indices() {
			if c == '"' && prev != '\\' {
				in_str = !in_str;
			} else if !in_str {
				if c == '(' {
					depth += 1;
				} else if c == ')' {
					depth -= 1;
					if depth == 0 {
						end = i + 1;
						break;
					}
				}
			}
			prev = c;
		}
		rest = &after[end..];
	}
	out.push_str(rest);
	out
}

fn quoted(line: &str) -> Vec<String> {
	let mut out = Vec::new();
	let mut cur: Option<String> = None;
	let mut prev = ' ';
	for c in line.chars() {
		match (&mut cur, c) {
			(None, '"') => cur = Some(String::new()),
			(Some(s), '"') if prev != '\\' => {
				out.push(std::mem::take(s));
				cur = None;
			}
			(Some(s), c) => s.push(c),
			_ => {}
		}
		prev = c;
	}
	out
}

fn is_colour_literal(line: &str) -> bool {
	for (i, c) in line.char_indices() {
		if c == '#' {
			let hex: String = line[i + 1..]
				.chars()
				.take_while(char::is_ascii_hexdigit)
				.collect();
			if matches!(hex.len(), 3 | 4 | 6 | 8) {
				return true;
			}
		}
	}
	["rgb(", "rgba(", "hsv(", "hsl("]
		.iter()
		.any(|f| line.contains(f))
}

fn has_unit_literal(line: &str, unit: &str) -> bool {
	let chars: Vec<char> = line.chars().collect();
	let u: Vec<char> = unit.chars().collect();
	let mut i = 1;
	while i + u.len() <= chars.len() {
		if chars[i..i + u.len()] == u[..]
			&& chars[i - 1].is_ascii_digit()
			&& chars
				.get(i + u.len())
				.is_none_or(|c| !c.is_ascii_alphanumeric())
		{
			return true;
		}
		i += 1;
	}
	false
}

fn scan(root: &Path) -> Vec<String> {
	let mut files = Vec::new();
	slint_files(&root.join("ui/components"), &mut files);
	slint_files(&root.join("ui/screens"), &mut files);
	let mut problems = Vec::new();
	for file in files {
		let text = fs::read_to_string(&file).expect("slint file");
		for (n, raw) in code_lines(&text) {
			let line = strip_tr(&raw);
			let at = format!("{}:{n}", file.display());
			if is_colour_literal(&line) {
				problems.push(format!("{at}: colour literal"));
			}
			for unit in ["px", "ms", "pt", "rem"] {
				if has_unit_literal(&line, unit) {
					problems.push(format!("{at}: {unit} literal"));
				}
			}
			for s in quoted(&line) {
				if s.chars().any(char::is_alphabetic) {
					problems.push(format!("{at}: user text outside @tr: {s:?}"));
				}
			}
		}
	}
	problems
}

#[test]
fn no_literal_visual_values_or_user_text_in_components_and_screens() {
	let problems = scan(Path::new(env!("CARGO_MANIFEST_DIR")));
	assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_scanner_finds_what_it_should() {
	assert!(is_colour_literal("background: #FF00AA;"));
	assert!(!is_colour_literal("background: Palette.bg-base;"));
	assert!(has_unit_literal("width: 12px;", "px"));
	assert!(!has_unit_literal("width: Metrics.space-2;", "px"));
	assert_eq!(
		quoted(&strip_tr("text: @tr(\"Hello\"); x: \"Bad\";")),
		vec!["Bad".to_owned()]
	);
}
