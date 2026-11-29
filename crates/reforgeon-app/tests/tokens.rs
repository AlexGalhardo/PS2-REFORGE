//! The generated Slint tokens equal the DTCG files, and the colour pairs keep their contrast
//! (EPIC-008 section 6.4, AC-6).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design; emptiness checks read best as asserts"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

const MODES: [&str; 3] = ["light", "dark", "high-contrast"];

fn repo() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source(name: &str) -> Value {
	let text =
		fs::read_to_string(repo().join("docs/design/tokens/b").join(name)).expect("token file");
	serde_json::from_str(&text).expect("DTCG JSON")
}

fn generated(name: &str) -> String {
	fs::read_to_string(
		Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("ui/tokens")
			.join(name),
	)
	.expect("generated file")
}

/// Leaves of a DTCG tree as `(dash-joined path, node)`.
fn leaves(node: &Value, path: &mut Vec<String>, out: &mut Vec<(String, Value)>) {
	if let Some(map) = node.as_object() {
		if map.contains_key("$value") {
			out.push((path.join("-"), node.clone()));
			return;
		}
		for (key, child) in map {
			if !key.starts_with('$') {
				path.push(key.clone());
				leaves(child, path, out);
				path.pop();
			}
		}
	}
}

fn tokens(file: &str, root: Option<&str>) -> Vec<(String, Value)> {
	let data = source(file);
	let node = root.map_or(&data, |r| &data[r]);
	let mut out = Vec::new();
	leaves(node, &mut Vec::new(), &mut out);
	out
}

fn property_lines(text: &str, ty: &str) -> BTreeMap<String, String> {
	let prefix = format!("out property <{ty}> ");
	text.lines()
		.filter_map(|l| l.trim().strip_prefix(&prefix))
		.filter_map(|l| l.split_once(": "))
		.map(|(n, v)| (n.to_owned(), v.trim_end_matches(';').to_owned()))
		.collect()
}

fn palette_name(token: &str) -> String {
	match token.strip_prefix("compat-") {
		Some(rest) => {
			let (level, part) = rest.split_once('-').expect("compat-Cn-part");
			format!("level-{part}-{}", &level[1..])
		}
		None => token.to_owned(),
	}
}

fn palette() -> BTreeMap<String, [String; 3]> {
	let text = generated("colors.slint");
	let mut out = BTreeMap::new();
	for (name, expr) in property_lines(&text, "color") {
		let parts: Vec<&str> = expr
			.split(" : ")
			.map(|p| p.rsplit(' ').next().unwrap_or_default())
			.collect();
		assert_eq!(parts.len(), 3, "{name}: {expr}");
		out.insert(
			name,
			[
				parts[0].to_owned(),
				parts[1].to_owned(),
				parts[2].to_owned(),
			],
		);
	}
	out
}

#[test]
fn colours_equal_the_tokens_in_every_mode() {
	let palette = palette();
	let mut seen = 0;
	for (i, mode) in MODES.iter().enumerate() {
		let list = tokens(&format!("color.{mode}.json"), Some("color"));
		for (name, node) in &list {
			let key = palette_name(name);
			let want = node["$value"].as_str().expect("hex").to_uppercase();
			let got = palette
				.get(&key)
				.unwrap_or_else(|| panic!("{key} is not generated"));
			assert_eq!(got[i], want, "{key} in {mode}");
		}
		seen = list.len();
	}
	assert_eq!(palette.len(), seen, "a generated colour has no token");
}

/// Tokens that exist only on the Slint side, by decision, with their value (see `gen_tokens.py`):
/// structural constants the design text fixes but the DTCG files do not carry.
const SLINT_ONLY_METRICS: [(&str, &str); 3] = [
	("border-width", "1"),
	("window-width", "1280"),
	("window-height", "720"),
];

/// A number in its shortest form, so `4`, `4.0` and `4.00` compare equal.
fn canon(v: f64) -> String {
	let text = format!("{v:.4}");
	text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn number(text: &str) -> f64 {
	let digits = text
		.trim()
		.trim_end_matches(|c: char| c.is_ascii_alphabetic());
	digits.parse().expect("a number")
}

/// What is wrong between what the tokens say and what Slint has, in both directions.
fn diff(expected: &BTreeMap<String, String>, actual: &BTreeMap<String, String>) -> Vec<String> {
	let mut out = Vec::new();
	for (name, want) in expected {
		match actual.get(name) {
			None => out.push(format!("{name}: missing in Slint")),
			Some(got) if got != want => out.push(format!("{name}: Slint {got}, token {want}")),
			Some(_) => {}
		}
	}
	for name in actual.keys() {
		if !expected.contains_key(name) {
			out.push(format!("{name}: in Slint, no token"));
		}
	}
	out
}

fn numeric(lines: BTreeMap<String, String>) -> BTreeMap<String, String> {
	lines
		.into_iter()
		.map(|(k, v)| (k, canon(number(&v))))
		.collect()
}

#[test]
fn tokens_dimensions_equal_the_files_in_both_directions() {
	let mut expected = BTreeMap::new();
	for file in ["dimension.json", "dimension.v2.json"] {
		for (name, node) in tokens(file, None) {
			let v = &node["$value"];
			assert_eq!(v["unit"], "px", "{name}");
			expected.insert(name, canon(v["value"].as_f64().expect("number")));
		}
	}
	let mut actual = numeric(property_lines(&generated("metrics.slint"), "length"));
	for (name, value) in SLINT_ONLY_METRICS {
		assert_eq!(
			actual.remove(name).as_deref(),
			Some(value),
			"documented exception {name}"
		);
	}
	let wrong = diff(&expected, &actual);
	assert!(wrong.is_empty(), "{wrong:#?}");
	assert!(
		expected.contains_key("size-flow-width"),
		"the v2 sizes are compared too"
	);
}

#[test]
fn tokens_typography_equals_the_files_in_both_directions() {
	let text = generated("typography.slint");
	let lengths = property_lines(&text, "length");
	let weights = property_lines(&text, "int");
	let strings = property_lines(&text, "string");
	let mut expected: BTreeMap<String, String> = BTreeMap::new();
	for file in ["typography.json", "typography.v2.json"] {
		for (name, node) in tokens(file, None) {
			let v = &node["$value"];
			if let Some(style) = name.strip_prefix("typography-") {
				let size = v["fontSize"]["value"].as_f64().expect("size");
				let ratio = v["lineHeight"].as_f64().expect("line height");
				// The files keep the line height as a ratio rounded to four places; the pixel
				// value is the design's whole number.
				let line = (size * ratio * 100.0).round() / 100.0;
				assert!((line - size * ratio).abs() < 0.01, "{style}");
				assert!(
					(line - line.round()).abs() < 1e-9,
					"{style}: {line} is not whole"
				);
				expected.insert(format!("{style}-size"), canon(size));
				expected.insert(format!("{style}-line"), canon(line));
				expected.insert(
					format!("{style}-tracking"),
					canon(v["letterSpacing"]["value"].as_f64().expect("tracking")),
				);
				expected.insert(format!("{style}-weight"), v["fontWeight"].to_string());
				expected.insert(
					format!("{style}-family"),
					v["fontFamily"].as_str().expect("family").to_owned(),
				);
			} else if name.starts_with("font-") {
				expected.insert(name, node["$value"].as_str().expect("family").to_owned());
			}
		}
	}
	let mut actual = numeric(lengths);
	actual.extend(weights);
	for (k, v) in strings {
		actual.insert(k, v.trim_matches('"').to_owned());
	}
	let wrong = diff(&expected, &actual);
	assert!(wrong.is_empty(), "{wrong:#?}");
	assert!(
		expected.contains_key("lead-strong-size"),
		"the v2 styles are compared too"
	);
}

#[test]
fn tokens_motion_equals_the_files_in_both_directions() {
	let text = generated("motion.slint");
	let mut expected = BTreeMap::new();
	let mut easings = Vec::new();
	for (name, node) in tokens("motion.json", None) {
		let short = name.strip_prefix("motion-").unwrap_or(&name).to_owned();
		match node["$type"].as_str() {
			Some("duration") => {
				let ms = node["$value"]["value"].as_f64().expect("ms");
				expected.insert(short, canon(ms));
			}
			Some("number") => {
				expected.insert(short, canon(node["$value"].as_f64().expect("number")));
			}
			Some("cubicBezier") => easings.push((short, node["$value"].clone())),
			_ => {}
		}
	}
	// Reduced motion zeroes every duration and sets the focus scale to 1: both are in the
	// expression of each property, which is how the tokens' `reduced` mode reads.
	let mut actual = BTreeMap::new();
	for (ty, under_reduced) in [("duration", 0.0), ("float", 1.0)] {
		for (k, v) in property_lines(&text, ty) {
			let (reduced, normal) = v
				.strip_prefix("reduced ? ")
				.and_then(|r| r.split_once(" : "))
				.expect("reduced ? a : b");
			assert!(
				(number(reduced) - under_reduced).abs() < 1e-9,
				"{k} under reduced motion"
			);
			actual.insert(k, canon(number(normal)));
		}
	}
	let wrong = diff(&expected, &actual);
	assert!(wrong.is_empty(), "{wrong:#?}");
	// Slint has no easing property: the curves are comments, and they must equal the tokens.
	for (name, curve) in easings {
		let n = |i: usize| canon(curve[i].as_f64().expect("number"));
		let comment = format!(
			"{name}: cubic-bezier({}, {}, {}, {})",
			n(0),
			n(1),
			n(2),
			n(3)
		);
		assert!(text.contains(&comment), "{comment}");
	}
}

#[test]
fn tokens_elevation_equals_the_files_in_both_directions() {
	let text = generated("elevation.slint");
	let mut expected = BTreeMap::new();
	for (name, node) in tokens("shadow.json", Some("shadow")) {
		let v = &node["$value"];
		for (part, key) in [
			("offset-x", "offsetX"),
			("offset-y", "offsetY"),
			("blur", "blur"),
			("spread", "spread"),
		] {
			expected.insert(
				format!("shadow-{name}-{part}"),
				canon(v[key]["value"].as_f64().expect("number")),
			);
		}
		expected.insert(
			format!("shadow-{name}-color"),
			v["color"].as_str().expect("colour").to_uppercase(),
		);
	}
	let mut actual = numeric(property_lines(&text, "length"));
	actual.extend(property_lines(&text, "color"));
	let wrong = diff(&expected, &actual);
	assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn tokens_the_comparison_catches_a_changed_a_missing_and_an_extra_value() {
	let base: BTreeMap<String, String> = [("a", "1"), ("b", "2")]
		.into_iter()
		.map(|(k, v)| (k.to_owned(), v.to_owned()))
		.collect();
	assert!(diff(&base, &base).is_empty());
	let mut changed = base.clone();
	changed.insert("a".to_owned(), "9".to_owned());
	assert_eq!(diff(&base, &changed).len(), 1, "a changed value");
	let mut missing = base.clone();
	missing.remove("b");
	assert_eq!(diff(&base, &missing).len(), 1, "a token missing in Slint");
	let mut extra = base.clone();
	extra.insert("c".to_owned(), "3".to_owned());
	assert_eq!(diff(&base, &extra).len(), 1, "a value with no token");
	assert_eq!(canon(4.0), canon(4.000_01));
	assert_ne!(canon(4.0), canon(4.01));
}

fn channel(c: u8) -> f64 {
	let v = f64::from(c) / 255.0;
	if v <= 0.039_28 {
		v / 12.92
	} else {
		((v + 0.055) / 1.055).powf(2.4)
	}
}

fn luminance(hex: &str) -> f64 {
	let n = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex");
	0.2126 * channel(n(1)) + 0.7152 * channel(n(3)) + 0.0722 * channel(n(5))
}

fn ratio(a: &str, b: &str) -> f64 {
	let (la, lb) = (luminance(a), luminance(b));
	(la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[test]
fn text_and_focus_pairs_keep_their_contrast_in_every_mode() {
	let p = palette();
	let text_pairs = [
		("text-primary", "bg-base"),
		("text-primary", "surface-default"),
		("text-secondary", "bg-base"),
		("text-secondary", "surface-default"),
		("text-muted", "bg-base"),
		("text-muted", "surface-default"),
		("text-muted", "surface-sunken"),
		("text-primary", "surface-selected"),
		("text-on-accent", "accent-default"),
		("text-on-accent", "accent-hover"),
		("text-on-accent", "accent-pressed"),
		("accent-default", "surface-default"),
		("status-success", "surface-default"),
		("status-warning", "surface-default"),
		("status-danger", "surface-default"),
		("status-info", "surface-default"),
		// Version 2 (EPIC-030): the surfaces the simple flow adds or uses for text.
		("text-primary", "surface-sunken"),
		("text-secondary", "surface-sunken"),
		("text-primary", "bg-raised"),
		("text-secondary", "bg-raised"),
		("text-muted", "bg-raised"),
		("text-primary", "surface-hover"),
		("text-secondary", "surface-hover"),
		("text-secondary", "surface-selected"),
		("accent-default", "surface-selected"),
		("accent-default", "surface-sunken"),
		("status-success", "bg-base"),
		("status-warning", "bg-base"),
		("status-danger", "bg-base"),
		("status-info", "bg-base"),
		("status-danger", "surface-sunken"),
		("status-warning", "surface-sunken"),
	];
	let ui_pairs = [
		("focus-ring", "bg-base"),
		("focus-ring", "surface-default"),
		("border-strong", "surface-default"),
		("focus-ring", "surface-sunken"),
		("focus-ring", "surface-selected"),
		("accent-default", "surface-sunken"),
	];
	for (i, mode) in MODES.iter().enumerate() {
		for (fg, bg) in text_pairs {
			let r = ratio(&p[fg][i], &p[bg][i]);
			assert!(r >= 4.5, "{fg} on {bg} in {mode}: {r:.2}");
		}
		for (fg, bg) in ui_pairs {
			let r = ratio(&p[fg][i], &p[bg][i]);
			assert!(r >= 3.0, "{fg} on {bg} in {mode}: {r:.2}");
		}
		for level in 0..10 {
			let r = ratio(
				&p[&format!("level-fg-{level}")][i],
				&p[&format!("level-bg-{level}")][i],
			);
			assert!(r >= 4.5, "C{level} badge in {mode}: {r:.2}");
		}
	}
}
