//! Engine pins: which fork commit and toolchain archives the program trusts.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Deserialize;

use crate::contract::{EngineKind, EngineRef, is_lower_hex};
use crate::error::EngineError;
use crate::hash::sha256_hex;

/// Which engine script consumes a toolchain archive.
///
/// Not part of the canonical toolchain bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveStage {
	/// Used by the engine's portable toolchain script.
	#[default]
	Portable,
	/// Fetched by the engine's setup script (libraries).
	Setup,
}

/// A pinned archive (snapshot or toolchain).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedArchive {
	/// Short name, for events and records.
	pub name: String,
	/// File name inside the download cache; never a path.
	pub file: String,
	/// Where the archive is fetched from; absent for local-only artifacts.
	#[serde(default)]
	pub url: Option<String>,
	/// SHA-256, 64 lowercase hex digits.
	pub sha256: String,
	/// Expected size; required (non-zero) when `url` is set, since it bounds the download.
	#[serde(default)]
	pub size_bytes: u64,
	/// Script group that consumes the archive; `portable` when absent.
	#[serde(default)]
	pub stage: ArchiveStage,
}

/// One engine pin: a fork commit plus its toolchain archives.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnginePin {
	/// Engine kind identifier.
	pub kind: String,
	/// Fork commit, 40 lowercase hex digits.
	pub commit: String,
	/// The fork snapshot archive.
	pub snapshot: PinnedArchive,
	/// Toolchain archives per operating system (`windows`, `linux`, `macos`).
	#[serde(default)]
	pub toolchain: BTreeMap<String, Vec<PinnedArchive>>,
}

fn json_string(s: &str, out: &mut String) {
	out.push('"');
	for c in s.chars() {
		match c {
			'"' => out.push_str("\\\""),
			'\\' => out.push_str("\\\\"),
			c if u32::from(c) < 0x20 => {
				// Writing to a String cannot fail.
				let _ = write!(out, "\\u{:04x}", u32::from(c));
			}
			c => out.push(c),
		}
	}
	out.push('"');
}

fn plain_file_name(s: &str) -> bool {
	!s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':', '\0'])
}

impl PinnedArchive {
	fn validate(&self, what: &str) -> Result<(), EngineError> {
		if !plain_file_name(&self.name) || !plain_file_name(&self.file) {
			return Err(EngineError::UnknownEngine(format!(
				"{what}: archive name or file is not a plain name"
			)));
		}
		if !is_lower_hex(&self.sha256, 64) {
			return Err(EngineError::UnknownEngine(format!(
				"{what}: sha256 of {} must be 64 lowercase hex digits",
				self.name
			)));
		}
		if self.url.is_some() && self.size_bytes == 0 {
			return Err(EngineError::UnknownEngine(format!(
				"{what}: {} has a download location but no size_bytes",
				self.name
			)));
		}
		Ok(())
	}
}

impl EnginePin {
	/// Checks every field; run on every pin before use.
	///
	/// # Errors
	///
	/// Returns [`EngineError::UnknownEngine`] naming the first invalid field.
	pub fn validate(&self) -> Result<(), EngineError> {
		if EngineKind::parse(&self.kind).is_none() {
			return Err(EngineError::UnknownEngine(format!("kind {:?}", self.kind)));
		}
		if !is_lower_hex(&self.commit, 40) {
			return Err(EngineError::UnknownEngine(
				"commit must be 40 lowercase hex digits".into(),
			));
		}
		self.snapshot.validate("snapshot")?;
		for (os, list) in &self.toolchain {
			if os.is_empty()
				|| !os
					.bytes()
					.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
			{
				return Err(EngineError::UnknownEngine(format!("toolchain key {os:?}")));
			}
			for a in list {
				a.validate(&format!("toolchain.{os}"))?;
			}
		}
		Ok(())
	}

	/// The first 12 digits of the commit: the engine directory name and the asset name part.
	#[must_use]
	pub fn short_commit(&self) -> &str {
		self.commit.get(..12).unwrap_or(&self.commit)
	}

	/// Canonical bytes of the toolchain tables: object keys sorted, no insignificant whitespace.
	///
	/// Shape: `{"<os>":[{"file":..,"name":..,"sha256":..,"size_bytes":N},..],..}`, with the
	/// archives of each operating system in the order they appear in the pin.
	#[must_use]
	pub fn canonical_toolchain(&self) -> String {
		let mut out = String::from("{");
		for (i, (os, list)) in self.toolchain.iter().enumerate() {
			if i > 0 {
				out.push(',');
			}
			json_string(os, &mut out);
			out.push_str(":[");
			for (j, a) in list.iter().enumerate() {
				if j > 0 {
					out.push(',');
				}
				out.push_str("{\"file\":");
				json_string(&a.file, &mut out);
				out.push_str(",\"name\":");
				json_string(&a.name, &mut out);
				out.push_str(",\"sha256\":");
				json_string(&a.sha256, &mut out);
				// Writing to a String cannot fail.
				let _ = write!(out, ",\"size_bytes\":{}}}", a.size_bytes);
			}
			out.push(']');
		}
		out.push('}');
		out
	}

	/// SHA-256 of [`EnginePin::canonical_toolchain`].
	#[must_use]
	pub fn toolchain_manifest_sha256(&self) -> String {
		sha256_hex(self.canonical_toolchain().as_bytes())
	}

	/// Identity recorded in manifests.
	///
	/// # Errors
	///
	/// Returns [`EngineError::UnknownEngine`] when the pin is invalid.
	pub fn engine_ref(&self) -> Result<EngineRef, EngineError> {
		self.validate()?;
		let kind = EngineKind::parse(&self.kind)
			.ok_or_else(|| EngineError::UnknownEngine(self.kind.clone()))?;
		EngineRef::new(kind, &self.commit, &self.toolchain_manifest_sha256())
	}
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PinDocument {
	schema_version: u32,
	#[serde(default)]
	pins: Vec<EnginePin>,
}

const BUILTIN_PIN: &str = include_str!("builtin_pin.toml");

/// The set of pins the program trusts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PinSet {
	pins: Vec<EnginePin>,
}

impl PinSet {
	/// Pins compiled into the program (`builtin_pin.toml`). No placeholder hash is ever shipped.
	///
	/// The embedded document is parsed and validated on every call; the `builtin_pin` test
	/// proves that it is valid, so a failure here is a build defect and stops loudly.
	///
	/// # Panics
	///
	/// Panics when the embedded document is invalid (never, while the tests pass).
	#[must_use]
	#[expect(
		clippy::expect_used,
		reason = "the embedded document is proven valid by a test"
	)]
	pub fn builtin() -> Self {
		Self::from_toml(BUILTIN_PIN).expect("the embedded pin document is valid")
	}

	/// Parses a pin document: `schema_version = 1` and `[[pins]]` tables.
	///
	/// # Errors
	///
	/// Returns [`EngineError::UnknownEngine`] when the text is malformed or any pin is invalid.
	pub fn from_toml(text: &str) -> Result<Self, EngineError> {
		let doc: PinDocument = toml::from_str(text)
			.map_err(|e| EngineError::UnknownEngine(format!("pin file: {e}")))?;
		if doc.schema_version != 1 {
			return Err(EngineError::UnknownEngine(format!(
				"pin schema_version {}",
				doc.schema_version
			)));
		}
		for p in &doc.pins {
			p.validate()?;
		}
		Ok(Self { pins: doc.pins })
	}

	/// Finds the pin for an engine kind and commit.
	///
	/// The commit must come from here, never from free configuration.
	///
	/// # Errors
	///
	/// Returns [`EngineError::UnknownEngine`] for an unknown kind or a commit without a pin.
	pub fn lookup(&self, kind: &str, commit: &str) -> Result<&EnginePin, EngineError> {
		if EngineKind::parse(kind).is_none() {
			return Err(EngineError::UnknownEngine(format!("kind {kind:?}")));
		}
		self.pins
			.iter()
			.find(|p| p.kind == kind && p.commit == commit)
			.ok_or_else(|| EngineError::UnknownEngine(format!("no pin for commit {commit:?}")))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const COMMIT: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
	const H1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
	const H2: &str = "2222222222222222222222222222222222222222222222222222222222222222";

	fn doc(h2: &str) -> String {
		format!(
			r#"
schema_version = 1

[[pins]]
kind = "native-recomp"
commit = "{COMMIT}"

[pins.snapshot]
name = "fork"
file = "fork.tar"
sha256 = "{H1}"
size_bytes = 10

[[pins.toolchain.windows]]
name = "cmake"
file = "cmake.zip"
sha256 = "{h2}"
size_bytes = 5
"#
		)
	}

	#[test]
	fn toolchain_hash_matches_an_independent_computation() {
		let set = PinSet::from_toml(&doc(H2)).unwrap();
		let pin = set.lookup("native-recomp", COMMIT).unwrap();
		let literal = format!(
			r#"{{"windows":[{{"file":"cmake.zip","name":"cmake","sha256":"{H2}","size_bytes":5}}]}}"#
		);
		assert_eq!(pin.canonical_toolchain(), literal);
		assert_eq!(
			pin.toolchain_manifest_sha256(),
			sha256_hex(literal.as_bytes())
		);
		let r = pin.engine_ref().unwrap();
		assert_eq!(r.commit, COMMIT);
		assert_eq!(r.toolchain_manifest_sha256, sha256_hex(literal.as_bytes()));
	}

	#[test]
	fn changing_an_archive_hash_changes_the_identity() {
		let a = PinSet::from_toml(&doc(H2)).unwrap();
		let b = PinSet::from_toml(&doc(H1)).unwrap();
		let ra = a
			.lookup("native-recomp", COMMIT)
			.unwrap()
			.engine_ref()
			.unwrap();
		let rb = b
			.lookup("native-recomp", COMMIT)
			.unwrap()
			.engine_ref()
			.unwrap();
		assert_ne!(ra.toolchain_manifest_sha256, rb.toolchain_manifest_sha256);
	}

	#[test]
	fn unknown_kind_and_unpinned_commit_are_refused() {
		let set = PinSet::from_toml(&doc(H2)).unwrap();
		let other = "f".repeat(40);
		for (k, c) in [("other", COMMIT), ("native-recomp", other.as_str())] {
			let e = set.lookup(k, c).unwrap_err();
			assert_eq!(e.code(), Some("RF-ENGINE-008"));
		}
		let e = PinSet::builtin()
			.lookup("native-recomp", COMMIT)
			.unwrap_err();
		assert_eq!(e.code(), Some("RF-ENGINE-008"));
	}

	#[test]
	fn invalid_pins_are_rejected() {
		let bad_hash = doc("ZZ");
		let bad_file = doc(H2).replace("cmake.zip", "../cmake.zip");
		let bad_schema = doc(H2).replace("schema_version = 1", "schema_version = 2");
		let unknown_key = doc(H2).replace("size_bytes = 5", "size_bytes = 5\nextra = 1");
		for text in [
			bad_hash,
			bad_file,
			bad_schema,
			unknown_key,
			"not toml [".into(),
		] {
			let e = PinSet::from_toml(&text).unwrap_err();
			assert_eq!(e.code(), Some("RF-ENGINE-008"), "{text}");
		}
	}

	#[test]
	fn a_downloadable_pin_needs_a_size_bound() {
		let with_url = |size: &str| {
			doc(H2).replace(
				"size_bytes = 5",
				&format!(
					"size_bytes = {size}
url = \"https://example.invalid/c.zip\""
				),
			)
		};
		PinSet::from_toml(&with_url("5")).unwrap();
		let e = PinSet::from_toml(&with_url("0")).unwrap_err();
		assert_eq!(e.code(), Some("RF-ENGINE-008"));
		// Local-only artifacts keep an unknown size.
		PinSet::from_toml(&doc(H2).replace("size_bytes = 5", "size_bytes = 0")).unwrap();
	}

	#[test]
	fn builtin_holds_only_the_pinned_fork_commit() {
		assert_ne!(PinSet::builtin(), PinSet::default());
		assert!(PinSet::builtin().lookup("native-recomp", COMMIT).is_err());
		let pinned = "955a125621343c5dfbb08d3e9724fea4d6bfb299";
		assert!(PinSet::builtin().lookup("native-recomp", pinned).is_ok());
	}

	#[test]
	fn json_escaping_is_canonical() {
		let mut s = String::new();
		json_string("a\"b\\c\n", &mut s);
		assert_eq!(s, "\"a\\\"b\\\\c\\u000a\"");
	}
}
