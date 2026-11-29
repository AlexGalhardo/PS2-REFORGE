//! The built-in pin against the data lines of the pinned fork scripts.
//!
//! The fixtures hold only the data lines of the scripts at the pinned commit. A change in the
//! pin or in a fixture that is not matched by the other side fails with the archive's name.

#![expect(clippy::unwrap_used, reason = "test helpers fail loudly by design")]

use std::collections::BTreeMap;

use reforgeon_engine::{EnginePin, PinSet, PinnedArchive};

const COMMIT: &str = "955a125621343c5dfbb08d3e9724fea4d6bfb299";

const PORTABLE: &str = include_str!("fixtures/fork-pins/portable.ps1.txt");
const WGPU: &str = include_str!("fixtures/fork-pins/fetch_wgpu.sh.txt");
const SDL2: &str = include_str!("fixtures/fork-pins/fetch_sdl2.sh.txt");
const DXC: &str = include_str!("fixtures/fork-pins/fetch_dxc.sh.txt");

/// What one script says about one archive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Expected {
	file: String,
	url: String,
	sha256: String,
	size_bytes: Option<u64>,
}

fn pin() -> EnginePin {
	PinSet::builtin()
		.lookup("native-recomp", COMMIT)
		.unwrap()
		.clone()
}

/// `key = 'value'` anywhere in the line, with any spacing around the equals sign.
fn quoted(line: &str, key: &str) -> Option<String> {
	let at = line.find(key)?;
	let rest = line[at + key.len()..].trim_start().strip_prefix('=')?;
	let rest = rest.trim_start().strip_prefix('\'')?;
	rest.split_once('\'').map(|(v, _)| v.to_owned())
}

fn number(line: &str, key: &str) -> Option<u64> {
	let at = line.find(key)?;
	let rest = line[at + key.len()..].trim_start().strip_prefix('=')?;
	let digits: String = rest
		.trim_start()
		.chars()
		.take_while(char::is_ascii_digit)
		.collect();
	digits.parse().ok()
}

fn header_names(text: &str, commit: &str) -> Result<(), String> {
	let first = text.lines().next().unwrap_or_default();
	if first.contains(commit) {
		Ok(())
	} else {
		Err(format!("fixture header does not name commit {commit}"))
	}
}

fn portable_tools(text: &str) -> BTreeMap<String, Expected> {
	let mut out = BTreeMap::new();
	let mut current: Option<String> = None;
	for line in text.lines().filter(|l| !l.trim_start().starts_with('#')) {
		if let Some(name) = quoted(line, "Name") {
			out.insert(name.clone(), Expected::default());
			current = Some(name);
		}
		let Some(entry) = current.as_ref().and_then(|n| out.get_mut(n)) else {
			continue;
		};
		if let Some(v) = quoted(line, "File") {
			entry.file = v;
		}
		if let Some(v) = quoted(line, "Url") {
			entry.url = v;
		}
		if let Some(v) = quoted(line, "Sha256") {
			entry.sha256 = v;
			entry.size_bytes = number(line, "Size");
		}
	}
	out
}

fn line_with<'a>(text: &'a str, needle: &str) -> &'a str {
	text.lines()
		.find(|l| !l.starts_with('#') && l.contains(needle))
		.unwrap()
}

fn after<'a>(line: &'a str, marker: &str) -> &'a str {
	line.split_once(marker).unwrap().1
}

fn wgpu(text: &str) -> Expected {
	let version = after(line_with(text, "pinned="), "pinned=").trim();
	let sha = after(line_with(text, "windows-x86_64-gnu) sha256="), "sha256=")
		.split_whitespace()
		.next()
		.unwrap();
	let template = after(line_with(text, "url="), "url=").trim_matches('"');
	let url = template
		.replace("$version", version)
		.replace("$os-$arch", "windows-x86_64-gnu");
	let file = url.rsplit('/').next().unwrap().to_owned();
	Expected {
		file,
		url,
		sha256: sha.to_owned(),
		size_bytes: None,
	}
}

fn sdl2(text: &str) -> Expected {
	let version = after(line_with(text, "pinned="), "pinned=").trim();
	let sha = after(line_with(text, "|| sha256="), "|| sha256=").trim();
	let template = after(line_with(text, "url="), "url=").trim_matches('"');
	let url = template.replace("$version", version);
	let file = url.rsplit('/').next().unwrap().to_owned();
	Expected {
		file,
		url,
		sha256: sha.to_owned(),
		size_bytes: None,
	}
}

fn dxc(text: &str) -> Expected {
	let default = |line: &str, prefix: &str| -> String {
		after(line, prefix)
			.split_once('}')
			.unwrap()
			.0
			.trim()
			.to_owned()
	};
	let version = default(line_with(text, "version="), "version=${1:-");
	let file = default(line_with(text, "file="), "file=${2:-");
	let sha = default(line_with(text, "sha256="), "sha256=${3:-");
	let template = line_with(text, "releases/download")
		.split('"')
		.find(|s| s.starts_with("https://"))
		.unwrap();
	let url = template
		.replace("$version", &version)
		.replace("$file", &file);
	Expected {
		file,
		url,
		sha256: sha,
		size_bytes: None,
	}
}

fn expected_all(
	portable: &str,
	wgpu_text: &str,
	sdl2_text: &str,
	dxc_text: &str,
) -> BTreeMap<String, Expected> {
	let mut all = portable_tools(portable);
	all.insert("wgpu-native".into(), wgpu(wgpu_text));
	all.insert("sdl2".into(), sdl2(sdl2_text));
	all.insert("dxc".into(), dxc(dxc_text));
	all
}

/// Compares every archive of the pin with the scripts; the error names the archive.
fn compare(pin: &EnginePin, all: &BTreeMap<String, Expected>) -> Result<(), String> {
	let archives: &[PinnedArchive] = &pin.toolchain["windows"];
	if archives.len() != all.len() {
		return Err(format!(
			"the pin has {} archives, the scripts name {}",
			archives.len(),
			all.len()
		));
	}
	for a in archives {
		let e = all
			.get(&a.name)
			.ok_or_else(|| format!("{}: not named by any script", a.name))?;
		let url = a.url.as_deref().unwrap_or_default();
		for (what, pinned, script) in [
			("file", a.file.as_str(), e.file.as_str()),
			("url", url, e.url.as_str()),
			("sha256", a.sha256.as_str(), e.sha256.as_str()),
		] {
			if pinned != script {
				return Err(format!(
					"{}: {what} differs (pin {pinned}, script {script})",
					a.name
				));
			}
		}
		if let Some(size) = e.size_bytes
			&& size != a.size_bytes
		{
			return Err(format!("{}: size differs", a.name));
		}
	}
	Ok(())
}

#[test]
fn every_fixture_names_the_pinned_commit() {
	for text in [PORTABLE, WGPU, SDL2, DXC] {
		header_names(text, COMMIT).unwrap();
	}
}

#[test]
fn the_pin_matches_the_script_data_lines() {
	let all = expected_all(PORTABLE, WGPU, SDL2, DXC);
	assert_eq!(all.len(), 9);
	compare(&pin(), &all).unwrap();
}

#[test]
fn one_changed_digit_in_the_pin_fails_and_names_the_archive() {
	let mut changed = pin();
	let list = changed.toolchain.get_mut("windows").unwrap();
	let target = list.iter_mut().find(|a| a.name == "sdl2").unwrap();
	let first = target.sha256.remove(0);
	target
		.sha256
		.insert(0, if first == '0' { '1' } else { '0' });
	let err = compare(&changed, &expected_all(PORTABLE, WGPU, SDL2, DXC)).unwrap_err();
	assert!(err.starts_with("sdl2:"), "{err}");
}

#[test]
fn one_changed_digit_in_a_fixture_fails_and_names_the_archive() {
	let digit = "1bcf74d0";
	let altered = PORTABLE.replacen(digit, "0bcf74d0", 1);
	assert_ne!(altered, PORTABLE);
	let err = compare(&pin(), &expected_all(&altered, WGPU, SDL2, DXC)).unwrap_err();
	assert!(err.starts_with("llvm-mingw:"), "{err}");

	let altered_dxc = DXC.replacen("ad31b1fc", "bd31b1fc", 1);
	let err = compare(&pin(), &expected_all(PORTABLE, WGPU, SDL2, &altered_dxc)).unwrap_err();
	assert!(err.starts_with("dxc:"), "{err}");
}

#[test]
fn a_changed_size_in_the_portable_fixture_fails() {
	let altered = PORTABLE.replacen("Size = 291570", "Size = 291571", 1);
	let err = compare(&pin(), &expected_all(&altered, WGPU, SDL2, DXC)).unwrap_err();
	assert_eq!(err, "ninja: size differs");
}

#[test]
fn a_fixture_for_another_commit_is_refused() {
	let other = PORTABLE.replacen(COMMIT, &"e".repeat(40), 1);
	assert!(header_names(&other, COMMIT).is_err());
}
