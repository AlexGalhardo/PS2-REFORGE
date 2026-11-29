//! The generated Slint tokens equal the DTCG files, and the colour pairs keep their contrast
//! (EPIC-008 section 6.4, AC-6).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

const MODES: [&str; 3] = ["light", "dark", "high-contrast"];
const EXTRA_METRICS: usize = 3;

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

#[test]
fn dimensions_typography_and_motion_equal_the_tokens() {
	let metrics = property_lines(&generated("metrics.slint"), "length");
	let dims = tokens("dimension.json", None);
	for (name, node) in &dims {
		let want = format!("{}px", node["$value"]["value"]);
		assert_eq!(metrics.get(name), Some(&want), "{name}");
	}
	assert_eq!(metrics.len(), dims.len() + EXTRA_METRICS);

	let type_text = generated("typography.slint");
	let lengths = property_lines(&type_text, "length");
	let weights = property_lines(&type_text, "int");
	let families = property_lines(&type_text, "string");
	let styles: Vec<_> = tokens("typography.json", None)
		.into_iter()
		.filter(|(n, _)| n.starts_with("typography-"))
		.collect();
	for (name, node) in &styles {
		let style = &name["typography-".len()..];
		let v = &node["$value"];
		let size = v["fontSize"]["value"].as_f64().expect("size");
		assert_eq!(
			lengths[&format!("{style}-size")],
			format!("{size}px"),
			"{style}"
		);
		assert_eq!(
			weights[&format!("{style}-weight")],
			v["fontWeight"].to_string()
		);
		assert_eq!(
			families[&format!("{style}-family")],
			v["fontFamily"]
				.as_str()
				.map(|f| format!("\"{f}\""))
				.expect("family")
		);
	}
	assert_eq!(weights.len(), styles.len());

	let motion = generated("motion.slint");
	for (name, node) in tokens("motion.json", None) {
		let short = name.strip_prefix("motion-").unwrap_or(&name);
		if node["$type"] == "duration" {
			let ms = &node["$value"]["value"];
			assert!(
				motion.contains(&format!("{short}: reduced ? 0ms : {ms}ms;")),
				"{short}"
			);
		}
	}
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
	];
	let ui_pairs = [
		("focus-ring", "bg-base"),
		("focus-ring", "surface-default"),
		("border-strong", "surface-default"),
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
