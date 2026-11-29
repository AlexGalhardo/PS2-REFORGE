//! The target-writer contract (EPIC-020 D-6).
//!
//! Turning a neutral song into the game's own structures needs a verified, permitted source
//! that does not exist yet (`TASK-428`, blocked). The shipping build therefore has no
//! writer, and [`convert`] answers `RF-GH-006`. A [`NeutralWriter`] exists only under the
//! cargo feature `test-support` to test the contract and the mod path; its output is not a
//! game format.

use std::fs;
use std::path::{Path, PathBuf};

use reforgeon_core::write_atomic;

use crate::chart::SongChart;
use crate::error::{GhCode, GhError};
use crate::ini::SongMeta;
use crate::model::AudioRef;

/// A file a writer produced: a relative path with `/` separators and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutFile {
	pub relative: String,
	pub bytes: u64,
}

/// Where a writer puts its files. Implementations confine every path to their root.
pub trait OutputDir {
	/// Writes `bytes` at `relative`.
	///
	/// # Errors
	/// `RF-GH-007` when the path would leave the directory or is not a plain name, or when
	/// the write fails.
	fn write_file(&mut self, relative: &str, bytes: &[u8]) -> Result<OutFile, GhError>;
}

/// Converts a neutral song into files for a target.
pub trait TargetWriter {
	/// Short name of the target.
	fn name(&self) -> &str;
	/// True only for a writer that produces the game's own format.
	fn is_game_format(&self) -> bool;
	/// Writes the song into `out`.
	///
	/// # Errors
	/// A [`GhError`]; a failure leaves the caller to discard `out`.
	fn write(
		&self,
		song: &SongChart,
		meta: &SongMeta,
		audio: &[AudioRef],
		out: &mut dyn OutputDir,
	) -> Result<Vec<OutFile>, GhError>;
}

/// The writer of this build: none in the shipping build, the neutral test writer with the
/// feature `test-support`.
#[must_use]
pub fn default_writer() -> Option<Box<dyn TargetWriter>> {
	#[cfg(feature = "test-support")]
	{
		Some(Box::new(NeutralWriter))
	}
	#[cfg(not(feature = "test-support"))]
	{
		None
	}
}

/// Converts one song with `writer`.
///
/// # Errors
/// `RF-GH-006` when there is no writer; otherwise the writer's error.
pub fn convert(
	writer: Option<&dyn TargetWriter>,
	song: &SongChart,
	meta: &SongMeta,
	audio: &[AudioRef],
	out: &mut dyn OutputDir,
) -> Result<Vec<OutFile>, GhError> {
	let writer = writer.ok_or_else(|| {
		GhError::new(
			GhCode::NoTargetFormat,
			"this build has no writer for the game's formats",
		)
	})?;
	writer.write(song, meta, audio, out)
}

const MAX_SEGMENT_BYTES: usize = 64;

fn plain_segment(segment: &str) -> bool {
	let first_ok = segment
		.bytes()
		.next()
		.is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
	first_ok
		&& segment.len() <= MAX_SEGMENT_BYTES
		&& !segment.ends_with('.')
		&& !segment.contains("..")
		&& segment.bytes().all(|b| {
			b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
		})
}

/// An output directory on disk. Names come from the writer's own code and are plain
/// lower-case names; nothing taken from a pack is ever a path segment.
///
/// The Windows device-name check of the core's single table is added with the core's public
/// screening entry point (precondition P-1); no local table is written here.
#[derive(Debug)]
pub struct DirOutput {
	root: PathBuf,
}

impl DirOutput {
	/// An output directory rooted at `root`, which must exist.
	#[must_use]
	pub fn new(root: impl Into<PathBuf>) -> Self {
		Self { root: root.into() }
	}

	/// The root directory.
	#[must_use]
	pub fn root(&self) -> &Path {
		&self.root
	}
}

impl OutputDir for DirOutput {
	fn write_file(&mut self, relative: &str, bytes: &[u8]) -> Result<OutFile, GhError> {
		let bad = |why: &str| GhError::new(GhCode::InvalidValue, why.to_owned());
		if relative.is_empty() || relative.len() > 256 {
			return Err(bad("output path is empty or too long"));
		}
		let mut path = self.root.clone();
		for segment in relative.split('/') {
			if !plain_segment(segment) {
				return Err(bad("output path is not a plain relative name"));
			}
			path.push(segment);
		}
		let mut walk = self.root.clone();
		for segment in relative.split('/') {
			walk.push(segment);
			if let Ok(meta) = fs::symlink_metadata(&walk)
				&& meta.file_type().is_symlink()
			{
				return Err(bad("output path crosses a link"));
			}
		}
		if let Some(parent) = path.parent() {
			fs::create_dir_all(parent).map_err(|_| bad("cannot create the output directory"))?;
		}
		write_atomic(&path, bytes).map_err(|_| bad("cannot write the output file"))?;
		Ok(OutFile {
			relative: relative.to_owned(),
			bytes: bytes.len() as u64,
		})
	}
}

/// Name of the one file the neutral writer produces.
#[cfg(feature = "test-support")]
pub const NEUTRAL_FILE: &str = "neutral-test-only.json";

/// Test-only writer: a small JSON summary of the neutral song. It is not a game format.
#[cfg(feature = "test-support")]
#[derive(Debug, Clone, Copy)]
pub struct NeutralWriter;

#[cfg(feature = "test-support")]
impl TargetWriter for NeutralWriter {
	fn name(&self) -> &'static str {
		"neutral-test-only"
	}

	fn is_game_format(&self) -> bool {
		false
	}

	fn write(
		&self,
		song: &SongChart,
		meta: &SongMeta,
		audio: &[AudioRef],
		out: &mut dyn OutputDir,
	) -> Result<Vec<OutFile>, GhError> {
		let notes: usize = song.tracks.values().map(Vec::len).sum();
		let body = serde_json::json!({
			"format": "reforgeon-neutral-test-only",
			"is_game_format": false,
			"note": "This file is not a game format; it exists to test the writer contract.",
			"name": meta.name,
			"resolution": song.resolution,
			"tracks": song.tracks.len(),
			"notes": notes,
			"audio_files": audio.len(),
		});
		let mut text = serde_json::to_string_pretty(&body)
			.map_err(|_| GhError::new(GhCode::InvalidValue, "cannot serialise the summary"))?;
		text.push('\n');
		Ok(vec![out.write_file(NEUTRAL_FILE, text.as_bytes())?])
	}
}
