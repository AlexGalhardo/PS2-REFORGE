//! The rights notice, the catalogue and the acknowledgement (EPIC-020 D-12, D-14).
//!
//! The notice must be acknowledged, per game and per notice version, before the first
//! import. The text is the project's own; the wording and the pt-BR text await the owner's
//! review (Q-5).

use std::collections::BTreeMap;

use reforgeon_core::{DataDirLayout, GameId, write_atomic};
use serde::Deserialize;

use crate::error::{GhCode, GhError};
use crate::ext_data::{ExtLock, ensure_ext_dir, ext_dir, read_regular};

/// Version of the notice text; raising it asks every user again.
pub const NOTICE_VERSION: u32 = 1;

/// Key of the rights notice in the catalogue.
pub const NOTICE_KEY: &str = "gh3.notice.rights";

/// Every catalogue key the code uses.
pub const USED_KEYS: &[&str] = &[
	"gh3.name",
	"gh3.notice.title",
	NOTICE_KEY,
	"gh3.notice.accept_hint",
];

const EN: &str = include_str!("../i18n/en.toml");
const PT_BR: &str = include_str!("../i18n/pt-BR.toml");

/// Version of the catalogue file format.
const CATALOGUE_SCHEMA: i64 = 1;
/// Version of `config.toml`.
const CONFIG_SCHEMA: u32 = 1;
const CONFIG_FILE: &str = "config.toml";
const MAX_CONFIG_BYTES: u64 = 64 * 1024;

/// The source text of a catalogue, by language tag (`en` or `pt-BR`).
///
/// # Errors
/// `RF-GH-007` for another language.
pub fn catalogue_source(lang: &str) -> Result<&'static str, GhError> {
	match lang {
		"en" => Ok(EN),
		"pt-BR" => Ok(PT_BR),
		_ => Err(GhError::new(
			GhCode::InvalidValue,
			"language must be en or pt-BR",
		)),
	}
}

/// Parses a catalogue: `schema_version = 1` and string values only.
///
/// # Errors
/// `RF-GH-007` when the text is not a catalogue.
pub fn parse_catalogue(text: &str) -> Result<BTreeMap<String, String>, GhError> {
	let bad = || GhError::new(GhCode::InvalidValue, "the catalogue is malformed");
	let table: toml::Table = text.parse().map_err(|_| bad())?;
	let mut out = BTreeMap::new();
	if table
		.get("schema_version")
		.and_then(toml::Value::as_integer)
		!= Some(CATALOGUE_SCHEMA)
	{
		return Err(bad());
	}
	for (key, value) in table {
		if key == "schema_version" {
			continue;
		}
		match value {
			toml::Value::String(s) => {
				out.insert(key, s);
			}
			_ => return Err(bad()),
		}
	}
	Ok(out)
}

/// The keys of `keys` that `catalogue` does not define.
///
/// # Errors
/// `RF-GH-007` when the text is not a catalogue.
pub fn missing_keys(catalogue: &str, keys: &[&str]) -> Result<Vec<String>, GhError> {
	let parsed = parse_catalogue(catalogue)?;
	Ok(keys
		.iter()
		.filter(|k| !parsed.contains_key(**k))
		.map(|k| (*k).to_owned())
		.collect())
}

/// One catalogue text.
///
/// # Errors
/// `RF-GH-007` for an unknown language or a key the catalogue lacks.
pub fn catalogue_text(lang: &str, key: &str) -> Result<String, GhError> {
	parse_catalogue(catalogue_source(lang)?)?
		.remove(key)
		.ok_or_else(|| GhError::new(GhCode::InvalidValue, "the catalogue lacks a key"))
}

/// The rights notice in `lang`.
///
/// # Errors
/// `RF-GH-007` for an unknown language.
pub fn notice_text(lang: &str) -> Result<String, GhError> {
	catalogue_text(lang, NOTICE_KEY)
}

#[derive(Deserialize)]
struct ConfigFile {
	schema_version: u32,
	notice: Option<NoticeSection>,
}

#[derive(Deserialize)]
struct NoticeSection {
	accepted_version: Option<u32>,
}

/// The notice version recorded for `game`, if any.
///
/// A missing, unreadable or malformed file means "never accepted"; a file written by a newer
/// schema is an error, so that a rewrite never drops what it does not understand.
///
/// # Errors
/// `RF-GH-007` for a newer schema or a stored file that is not a regular file.
pub fn accepted_version(layout: &DataDirLayout, game: &GameId) -> Result<Option<u32>, GhError> {
	let path = ext_dir(layout, game)?.join(CONFIG_FILE);
	let Some(bytes) = read_regular(&path, MAX_CONFIG_BYTES)? else {
		return Ok(None);
	};
	let Ok(text) = std::str::from_utf8(&bytes) else {
		return Ok(None);
	};
	let Ok(config) = toml::from_str::<ConfigFile>(text) else {
		return Ok(None);
	};
	if config.schema_version > CONFIG_SCHEMA {
		return Err(GhError::new(
			GhCode::InvalidValue,
			"the stored config is from a newer version",
		));
	}
	Ok(config.notice.and_then(|n| n.accepted_version))
}

/// True when the current notice version is acknowledged for `game`.
///
/// # Errors
/// As [`accepted_version`].
pub fn is_accepted(layout: &DataDirLayout, game: &GameId) -> Result<bool, GhError> {
	Ok(accepted_version(layout, game)?.is_some_and(|v| v >= NOTICE_VERSION))
}

/// Ok only when the notice is acknowledged.
///
/// # Errors
/// `RF-GH-005` when it is not; storage errors as [`accepted_version`].
pub fn require_accepted(layout: &DataDirLayout, game: &GameId) -> Result<(), GhError> {
	if is_accepted(layout, game)? {
		Ok(())
	} else {
		Err(GhError::new(
			GhCode::NoticeNotAccepted,
			"accept the notice before the first import",
		))
	}
}

/// Records that the current notice was acknowledged for `game`.
///
/// # Errors
/// `RF-GH-001` for an unsupported game; `RF-GH-007` when the data directory cannot be written or holds a newer config.
pub fn accept(layout: &DataDirLayout, game: &GameId) -> Result<(), GhError> {
	if !crate::gate::SUPPORTED_GAMES.contains(&game.as_str()) {
		return Err(GhError::new(
			GhCode::UnsupportedGame,
			"game is not supported by this extension",
		));
	}
	let dir = ensure_ext_dir(layout, game)?;
	let _lock = ExtLock::acquire(&dir)?;
	// Refuses a newer schema before anything is overwritten.
	accepted_version(layout, game)?;
	let text = format!(
		"schema_version = {CONFIG_SCHEMA}\n\n[notice]\naccepted_version = {NOTICE_VERSION}\n"
	);
	write_atomic(&dir.join(CONFIG_FILE), text.as_bytes())
		.map_err(|_| GhError::new(GhCode::InvalidValue, "cannot write the config"))
}
