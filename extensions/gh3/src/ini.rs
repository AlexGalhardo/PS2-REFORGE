//! The `song.ini` reader (EPIC-020 D-7, D-8; behaviour in `docs/research/gh3-chart-formats.md`).
//!
//! Pure: bytes in, a [`SongMeta`] or a [`PackRejection`] out. Nothing named in the file is
//! opened or resolved as a path.

use std::collections::HashSet;

use crate::error::{PackRejection, Reason, RejectFile};
use crate::limits::{
	DELAY_MS_MAX, INI_MAX_BYTES, INI_MAX_LINE_BYTES, INI_MAX_LINES, INI_MAX_TEXT_CHARS,
	LENGTH_MS_MAX, MAX_KEY_BYTES,
};
use crate::textin::{TextCaps, check_text, parse_i32_in, parse_u32_in, split_lines};

const CAPS: TextCaps = TextCaps {
	file: RejectFile::SongIni,
	max_bytes: INI_MAX_BYTES,
	max_lines: INI_MAX_LINES,
	max_line_bytes: INI_MAX_LINE_BYTES,
};

/// Song metadata of the neutral model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SongMeta {
	pub name: String,
	pub artist: Option<String>,
	pub album: Option<String>,
	pub genre: Option<String>,
	pub year: Option<String>,
	pub charter: Option<String>,
	/// Song length in milliseconds, 0 to 86,400,000.
	pub length_ms: Option<u32>,
	/// Audio delay in milliseconds, -60,000 to 60,000.
	pub delay_ms: Option<i32>,
	/// Keys that were read and dropped (other sections and unknown keys); never kept as text.
	pub ignored: u32,
}

fn is_name_byte(b: u8, allow_space: bool) -> bool {
	b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') || (allow_space && b == b' ')
}

fn fail(reason: Reason, line: usize) -> PackRejection {
	PackRejection::at(RejectFile::SongIni, reason, line)
}

fn set_text(slot: &mut Option<String>, value: &str, line: usize) -> Result<(), PackRejection> {
	check_text(value, INI_MAX_TEXT_CHARS).map_err(|r| fail(r, line))?;
	*slot = (!value.is_empty()).then(|| value.to_owned());
	Ok(())
}

/// Reads a `song.ini`.
///
/// # Errors
/// A [`PackRejection`] naming the file, the first offending line and a fixed reason.
pub fn parse_song_ini(bytes: &[u8]) -> Result<SongMeta, PackRejection> {
	let lines = split_lines(bytes, CAPS)?;
	let mut meta = SongMeta::default();
	let mut name: Option<String> = None;
	let mut sections: HashSet<String> = HashSet::new();
	let mut keys: HashSet<&'static str> = HashSet::new();
	let mut unknown_keys: HashSet<String> = HashSet::new();
	let mut current: Option<String> = None;

	for (index, raw) in lines.iter().enumerate() {
		let number = index + 1;
		let line = raw.trim();
		if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
			continue;
		}
		if let Some(rest) = line.strip_prefix('[') {
			let inner = rest
				.strip_suffix(']')
				.map(str::trim)
				.filter(|s| !s.is_empty() && s.len() <= MAX_KEY_BYTES)
				.filter(|s| s.bytes().all(|b| is_name_byte(b, true)))
				.ok_or_else(|| fail(Reason::BadSectionHeader, number))?;
			let folded = inner.to_ascii_lowercase();
			if !sections.insert(folded.clone()) {
				return Err(fail(Reason::DuplicateSection, number));
			}
			keys.clear();
			unknown_keys.clear();
			current = Some(folded);
			continue;
		}
		let Some(section) = current.as_deref() else {
			return Err(fail(Reason::KeyOutsideSection, number));
		};
		let (raw_key, raw_value) = line
			.split_once('=')
			.ok_or_else(|| fail(Reason::BadLine, number))?;
		let key = raw_key.trim();
		if key.is_empty()
			|| key.len() > MAX_KEY_BYTES
			|| !key.bytes().all(|b| is_name_byte(b, false))
		{
			return Err(fail(Reason::BadKey, number));
		}
		let key = key.to_ascii_lowercase();
		let value = raw_value.trim();

		let canonical: Option<&'static str> = if section == "song" {
			match key.as_str() {
				"name" => Some("name"),
				"artist" => Some("artist"),
				"album" => Some("album"),
				"genre" => Some("genre"),
				"year" => Some("year"),
				"charter" | "frets" => Some("charter"),
				"song_length" => Some("song_length"),
				"delay" => Some("delay"),
				_ => None,
			}
		} else {
			None
		};
		let Some(canonical) = canonical else {
			if !unknown_keys.insert(key) {
				return Err(fail(Reason::DuplicateKey, number));
			}
			meta.ignored = meta.ignored.saturating_add(1);
			continue;
		};
		if !keys.insert(canonical) {
			return Err(fail(Reason::DuplicateKey, number));
		}
		match canonical {
			"name" => set_text(&mut name, value, number)?,
			"artist" => set_text(&mut meta.artist, value, number)?,
			"album" => set_text(&mut meta.album, value, number)?,
			"genre" => set_text(&mut meta.genre, value, number)?,
			"year" => set_text(&mut meta.year, value, number)?,
			"charter" => set_text(&mut meta.charter, value, number)?,
			"song_length" => {
				meta.length_ms =
					Some(parse_u32_in(value, 0, LENGTH_MS_MAX).map_err(|r| fail(r, number))?);
			}
			_ => {
				meta.delay_ms = Some(
					parse_i32_in(value, -DELAY_MS_MAX, DELAY_MS_MAX)
						.map_err(|r| fail(r, number))?,
				);
			}
		}
	}
	meta.name = name.ok_or_else(|| PackRejection::new(RejectFile::SongIni, Reason::MissingName))?;
	Ok(meta)
}
