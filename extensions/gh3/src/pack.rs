//! Pack validator (EPIC-020 D-8, D-9).
//!
//! A pack is a folder the user keeps. It is untrusted. The validator only reads: it never
//! writes, renames or deletes anything in the folder. Order of work:
//!
//! 1. The typed folder goes through the core screening, then must be a plain folder.
//! 2. A bounded walk with `symlink_metadata` lists the entries. Links, junctions, special
//!    files, bad names, name collisions, unknown extensions, too many entries and too deep
//!    folders are refused. Sizes come from the metadata and are summed with checked
//!    arithmetic before any file is opened.
//! 3. Every file is opened and compared with what the listing saw (kind, size, modification
//!    time, and on Unix the device and inode), and must carry the signature of its kind.
//!    Text files are read once, parsed, and kept. Nothing is hashed before every file has
//!    passed.
//! 4. Every file is hashed in small blocks and compared with the listing again. The signature
//!    is checked a second time on the first bytes of the very stream that is hashed. Text
//!    files are hashed from the bytes that were parsed. The pack fingerprint is made from
//!    the sorted names, sizes and hashes.
//!
//! Audio and images are never decoded. No name found inside a file is joined to a path.
//! A rejection carries a fixed reason, never a name or file content.
//!
//! # What this does not cover (open owner decision D-092)
//!
//! The comparisons above detect a file that was replaced or edited between the look and the
//! open when its size, modification time or (on Unix) identity differ. They are not a
//! guarantee against a concurrent writer, and two gaps are open:
//!
//! - **Windows file identity.** The check that the opened handle is the file that was listed
//!   uses size and modification time only. Windows has no identity comparison here: the
//!   volume serial and file index are an unstable std API (`windows_by_handle`).
//! - **Folders swapped for links during the walk.** A folder can be replaced by a link
//!   between its look and its `read_dir`, and a folder above a file can be replaced before
//!   the file is opened. std offers no way to open relative to an already-opened folder
//!   (`Dir`, `dirfd`, is unstable), so nothing here confines the walk.
//!
//! The pack folder belongs to the user who runs the program; an attacker who can rewrite it
//! at that moment already acts as that user. The validator does not claim more than that.

use std::collections::HashSet;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use reforgeon_core::{PathUse, is_reserved_device_name, screen_user_path};
use sha2::{Digest, Sha256};

use crate::chart::{SongChart, StreamRole, match_streams, parse_chart};
use crate::error::{PackRejection, Reason, RejectFile};
use crate::ini::{SongMeta, parse_song_ini};
use crate::limits::{
	CHART_MAX_BYTES, INI_MAX_BYTES, INI_MAX_LINE_BYTES, INI_MAX_LINES, PACK_HASH_BLOCK,
	PACK_MAX_AUDIO_BYTES, PACK_MAX_DEPTH, PACK_MAX_ENTRIES, PACK_MAX_NAME_BYTES,
	PACK_MAX_TOTAL_BYTES,
};
use crate::model::{AudioKind, AudioRef, AudioRole};
use crate::textin::{TextCaps, check_text, split_lines};

/// What a validated pack holds. Holds no file content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackReport {
	/// The folder as the core screening returned it; local data, never put in an event.
	pub folder: PathBuf,
	pub meta: SongMeta,
	/// Relative name (with `/`) of the one chart.
	pub chart_file: String,
	/// The chart format: always `chart` for now.
	pub chart_format: &'static str,
	/// Entries the chart reader read and dropped.
	pub chart_ignored: u32,
	/// Audio files, sorted by name.
	pub audio: Vec<AudioRef>,
	pub image_count: u32,
	pub total_bytes: u64,
	/// Lower-case hexadecimal SHA-256 over the sorted names, sizes and file hashes.
	pub fingerprint: String,
	/// Roles of chart streams that name no audio file of the pack. The names are not kept.
	pub unmatched_streams: Vec<StreamRole>,
	/// Fixed non-fatal remarks.
	pub notes: Vec<&'static str>,
}

/// A point of progress inside one validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackStage {
	/// Every check passed; nothing has been hashed yet.
	Validated,
	/// Every file was hashed.
	Read,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
	Ini,
	Chart,
	Audio(AudioKind),
	Image(&'static [&'static [u8]]),
}

const PNG_SIGNATURE: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const JPEG_SIGNATURE: &[u8] = &[0xFF, 0xD8, 0xFF];
const PNG: &[&[u8]] = &[PNG_SIGNATURE];
const JPEG: &[&[u8]] = &[JPEG_SIGNATURE];

/// Bytes read from the start of a binary file to check its signature.
const PROBE_BYTES: usize = 12;

/// `O_NONBLOCK` of the released Unix targets, so that opening a FIFO that was swapped in
/// after the listing returns at once. std has no constant for it.
#[cfg(all(
	target_os = "linux",
	any(target_arch = "x86_64", target_arch = "aarch64")
))]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "macos")]
const O_NONBLOCK: i32 = 0x4;
/// `FILE_FLAG_OPEN_REPARSE_POINT`: a link is opened as itself, never followed.
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

fn reject(reason: Reason) -> PackRejection {
	PackRejection::new(RejectFile::Pack, reason)
}

fn kind_of(name: &str) -> Option<Kind> {
	let (_, ext) = name.rsplit_once('.')?;
	Some(match ext.to_ascii_lowercase().as_str() {
		"ini" => Kind::Ini,
		"chart" => Kind::Chart,
		"ogg" => Kind::Audio(AudioKind::Ogg),
		"opus" => Kind::Audio(AudioKind::Opus),
		"mp3" => Kind::Audio(AudioKind::Mp3),
		"wav" => Kind::Audio(AudioKind::Wav),
		"png" => Kind::Image(PNG),
		"jpg" => Kind::Image(JPEG),
		_ => return None,
	})
}

/// True when `name` is acceptable as one file or folder name of a pack, on every platform:
/// bounded, plain text (the core text rule), none of `: ? * < > | " / \`, no trailing dot or
/// space, and not a reserved device name (the core's single table).
#[must_use]
pub fn is_safe_name(name: &str) -> bool {
	!name.is_empty()
		&& name.len() <= PACK_MAX_NAME_BYTES
		&& check_text(name, PACK_MAX_NAME_BYTES).is_ok()
		&& !name.contains([':', '?', '*', '<', '>', '|', '"', '/', '\\'])
		&& !name.ends_with(['.', ' '])
		&& !is_reserved_device_name(name)
}

/// True when two of `names` are equal after case folding.
#[must_use]
pub fn has_case_collision(names: &[&str]) -> bool {
	let mut seen = HashSet::new();
	names.iter().any(|name| !seen.insert(name.to_lowercase()))
}

/// True for a symbolic link, a junction or any other reparse point.
pub(crate) fn is_link(meta: &Metadata) -> bool {
	#[cfg(windows)]
	let reparse = {
		use std::os::windows::fs::MetadataExt;
		meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
	};
	#[cfg(not(windows))]
	let reparse = false;
	meta.file_type().is_symlink() || reparse
}

/// What the listing saw of one file.
struct Planned {
	rel: String,
	path: PathBuf,
	size: u64,
	modified: Option<SystemTime>,
	#[cfg(unix)]
	id: (u64, u64),
	kind: Kind,
}

#[cfg(unix)]
fn identity(meta: &Metadata) -> (u64, u64) {
	use std::os::unix::fs::MetadataExt;
	(meta.dev(), meta.ino())
}

fn cancelled(cancel: &AtomicBool) -> Result<(), PackRejection> {
	if cancel.load(Ordering::SeqCst) {
		Err(reject(Reason::Cancelled))
	} else {
		Ok(())
	}
}

fn lookup(path: &Path) -> Result<Metadata, PackRejection> {
	fs::symlink_metadata(path).map_err(|_| reject(Reason::ReadFailed))
}

/// The bounded walk. Returns the files, sorted by relative name.
fn walk(root: &Path, cancel: &AtomicBool) -> Result<Vec<Planned>, PackRejection> {
	let mut files = Vec::new();
	let mut seen = 0usize;
	let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
	while let Some((dir, prefix, depth)) = stack.pop() {
		cancelled(cancel)?;
		let mut entries = Vec::new();
		for item in fs::read_dir(&dir).map_err(|_| reject(Reason::ReadFailed))? {
			let item = item.map_err(|_| reject(Reason::ReadFailed))?;
			seen += 1;
			if seen > PACK_MAX_ENTRIES {
				return Err(reject(Reason::TooManyEntries));
			}
			let name = item
				.file_name()
				.into_string()
				.map_err(|_| reject(Reason::BadName))?;
			entries.push((name, item.path()));
		}
		entries.sort_by(|a, b| a.0.cmp(&b.0));
		let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
		if names.iter().any(|n| !is_safe_name(n)) {
			return Err(reject(Reason::BadName));
		}
		if has_case_collision(&names) {
			return Err(reject(Reason::NameCollision));
		}
		for (name, path) in entries {
			let meta = lookup(&path)?;
			if is_link(&meta) {
				return Err(reject(Reason::Link));
			}
			let rel = if prefix.is_empty() {
				name.clone()
			} else {
				format!("{prefix}/{name}")
			};
			if meta.is_dir() {
				if depth + 1 > PACK_MAX_DEPTH {
					return Err(reject(Reason::TooDeep));
				}
				stack.push((path, rel, depth + 1));
			} else if meta.is_file() {
				let kind = kind_of(&name).ok_or_else(|| reject(Reason::BadExtension))?;
				files.push(Planned {
					rel,
					path,
					size: meta.len(),
					modified: meta.modified().ok(),
					#[cfg(unix)]
					id: identity(&meta),
					kind,
				});
			} else {
				return Err(reject(Reason::SpecialFile));
			}
		}
	}
	files.sort_by(|a, b| a.rel.cmp(&b.rel));
	Ok(files)
}

fn leaf(rel: &str) -> &str {
	rel.rsplit_once('/').map_or(rel, |(_, name)| name)
}

/// The checks that need only the listing: one `song.ini`, one chart, and every size.
fn check_plan(files: &[Planned]) -> Result<(), PackRejection> {
	let inis = files
		.iter()
		.filter(|f| f.kind == Kind::Ini && leaf(&f.rel).eq_ignore_ascii_case("song.ini"))
		.count();
	match inis {
		0 => return Err(reject(Reason::MissingIni)),
		1 => {}
		_ => return Err(reject(Reason::TooManyInis)),
	}
	match files.iter().filter(|f| f.kind == Kind::Chart).count() {
		0 => return Err(reject(Reason::MissingChart)),
		1 => {}
		_ => return Err(reject(Reason::TooManyCharts)),
	}
	let mut total: u64 = 0;
	for file in files {
		match file.kind {
			Kind::Audio(_) if file.size > PACK_MAX_AUDIO_BYTES => {
				return Err(reject(Reason::AudioTooLarge));
			}
			Kind::Ini if file.size > INI_MAX_BYTES as u64 => {
				return Err(PackRejection::new(RejectFile::SongIni, Reason::TooLarge));
			}
			Kind::Chart if file.size > CHART_MAX_BYTES as u64 => {
				return Err(PackRejection::new(RejectFile::Chart, Reason::TooLarge));
			}
			_ => {}
		}
		total = total
			.checked_add(file.size)
			.filter(|t| *t <= PACK_MAX_TOTAL_BYTES)
			.ok_or_else(|| reject(Reason::PackTooLarge))?;
	}
	Ok(())
}

/// Opens a listed file and compares the handle with the listing (see the module notes on what
/// that comparison cannot show). On Windows a link is opened as itself, not followed; on Unix
/// the open follows a link that was swapped in, and the device and inode comparison is what
/// refuses it.
fn open_listed(file: &Planned) -> Result<File, PackRejection> {
	let mut options = OpenOptions::new();
	options.read(true);
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
	}
	#[cfg(all(
		unix,
		any(
			target_os = "macos",
			all(
				target_os = "linux",
				any(target_arch = "x86_64", target_arch = "aarch64")
			)
		)
	))]
	{
		use std::os::unix::fs::OpenOptionsExt;
		options.custom_flags(O_NONBLOCK);
	}
	let handle = options
		.open(&file.path)
		.map_err(|_| reject(Reason::ReadFailed))?;
	still_listed(&handle, file)?;
	Ok(handle)
}

/// Compares an open handle with the listing: not a link, a regular file, the listed size and
/// modification time (a missing time is a change), and on Unix the listed device and inode.
fn still_listed(handle: &File, file: &Planned) -> Result<(), PackRejection> {
	let meta = handle.metadata().map_err(|_| reject(Reason::ReadFailed))?;
	if is_link(&meta) {
		return Err(reject(Reason::Link));
	}
	#[cfg(unix)]
	let same_file = identity(&meta) == file.id;
	#[cfg(not(unix))]
	let same_file = true;
	let same = meta.is_file()
		&& meta.len() == file.size
		&& same_time(file.modified, meta.modified().ok())
		&& same_file;
	if same {
		Ok(())
	} else {
		Err(reject(Reason::Changed))
	}
}

/// Reads exactly `file.size` bytes, no more, failing when the file is longer or shorter.
fn read_exact_size(
	handle: &mut File,
	file: &Planned,
	out: &mut Vec<u8>,
) -> Result<(), PackRejection> {
	let size = usize::try_from(file.size).map_err(|_| reject(Reason::PackTooLarge))?;
	out.clear();
	let mut limited = handle.take(file.size + 1);
	limited
		.read_to_end(out)
		.map_err(|_| reject(Reason::ReadFailed))?;
	if out.len() == size {
		Ok(())
	} else {
		Err(reject(Reason::Changed))
	}
}

/// The first bytes of a stream, collected from the reads that are hashed, however short.
struct Head {
	bytes: [u8; PROBE_BYTES],
	len: usize,
}

impl Head {
	fn new() -> Self {
		Self {
			bytes: [0; PROBE_BYTES],
			len: 0,
		}
	}

	fn push(&mut self, chunk: &[u8]) {
		let room = PROBE_BYTES - self.len;
		let take = room.min(chunk.len());
		self.bytes[self.len..self.len + take].copy_from_slice(&chunk[..take]);
		self.len += take;
	}

	fn bytes(&self) -> &[u8] {
		&self.bytes[..self.len]
	}
}

/// True when the modification time seen now is the one that was listed.
///
/// A time that is missing on either side is a change: two missing times prove nothing.
fn same_time(listed: Option<SystemTime>, now: Option<SystemTime>) -> bool {
	matches!((listed, now), (Some(a), Some(b)) if a == b)
}

fn has_signature(kind: Kind, head: &[u8]) -> bool {
	match kind {
		Kind::Audio(AudioKind::Ogg | AudioKind::Opus) => head.starts_with(b"OggS"),
		Kind::Audio(AudioKind::Mp3) => {
			head.starts_with(b"ID3")
				|| (head.len() >= 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0)
		}
		Kind::Audio(AudioKind::Wav) => {
			head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WAVE"
		}
		Kind::Image(signatures) => signatures.iter().any(|s| head.starts_with(s)),
		Kind::Ini | Kind::Chart => true,
	}
}

fn hex(bytes: &[u8]) -> String {
	use std::fmt::Write as _;
	let mut out = String::with_capacity(bytes.len() * 2);
	for b in bytes {
		let _ = write!(out, "{b:02x}");
	}
	out
}

fn role_of(rel: &str) -> AudioRole {
	let stem = leaf(rel).rsplit_once('.').map_or(leaf(rel), |(s, _)| s);
	let stem = stem.to_ascii_lowercase();
	match stem.as_str() {
		"song" => AudioRole::Song,
		"guitar" => AudioRole::Guitar,
		"rhythm" => AudioRole::Rhythm,
		"vocals" => AudioRole::Vocals,
		"crowd" => AudioRole::Crowd,
		"preview" => AudioRole::Preview,
		s if s == "drums" || s.starts_with("drums_") => AudioRole::Drums,
		_ => AudioRole::Other,
	}
}

/// Validates the pack in `folder` and reads it into a [`PackReport`].
///
/// Cancellation is checked between folders, files and blocks and ends the call with
/// [`Reason::Cancelled`], which a caller treats as a cancellation, not as a rejected song.
///
/// # Errors
/// A [`PackRejection`] with a fixed reason; it never carries a name or file content.
pub fn validate_pack(folder: &Path, cancel: &AtomicBool) -> Result<PackReport, PackRejection> {
	validate_pack_staged(folder, cancel, &mut |_| {})
}

/// [`validate_pack`] that also reports [`PackStage::Validated`] (every check passed, nothing
/// hashed yet) and [`PackStage::Read`] (everything hashed).
///
/// # Errors
/// As [`validate_pack`].
pub fn validate_pack_staged(
	folder: &Path,
	cancel: &AtomicBool,
	on_stage: &mut dyn FnMut(PackStage),
) -> Result<PackReport, PackRejection> {
	cancelled(cancel)?;
	let screened =
		screen_user_path(folder, PathUse::Read).map_err(|_| reject(Reason::FolderRefused))?;
	// The screening keeps a trailing separator and a trailing `.`; on Unix `link/` would make
	// the look at the folder follow the link. Only the rebuilt path is used from here on.
	let root: PathBuf = screened.components().collect();
	let meta = lookup(&root)?;
	if is_link(&meta) {
		return Err(reject(Reason::Link));
	}
	if !meta.is_dir() {
		return Err(reject(Reason::NotAFolder));
	}
	let files = walk(&root, cancel)?;
	check_plan(&files)?;
	// Every file must pass before anything is hashed.
	let checked = check_files(&files, cancel)?;
	on_stage(PackStage::Validated);
	let hashed = hash_all(&files, checked.texts, cancel)?;
	on_stage(PackStage::Read);

	let accepted: Vec<&str> = hashed.audio.iter().map(|a| a.file_name.as_str()).collect();
	let matched = match_streams(&checked.chart.streams, &accepted);
	let mut notes = Vec::new();
	if !matched.unmatched.is_empty() {
		notes.push("a chart stream names no audio file of the pack");
	}
	if checked.meta.ignored > 0 || checked.chart.ignored > 0 {
		notes.push("some entries were read and dropped");
	}
	Ok(PackReport {
		folder: root,
		chart_ignored: checked.chart.ignored,
		meta: checked.meta,
		chart_file: hashed.chart_file,
		chart_format: "chart",
		audio: hashed.audio,
		image_count: hashed.image_count,
		total_bytes: hashed.total_bytes,
		fingerprint: hashed.fingerprint,
		unmatched_streams: matched.unmatched,
		notes,
	})
}

/// What the checks of every file found.
struct Checked {
	meta: SongMeta,
	chart: SongChart,
	/// The bytes of each text file (kept so that they are hashed without a second read).
	texts: Vec<Option<Vec<u8>>>,
}

/// Opens every file, checks its signature or parses it. Nothing is hashed.
fn check_files(files: &[Planned], cancel: &AtomicBool) -> Result<Checked, PackRejection> {
	let mut texts: Vec<Option<Vec<u8>>> = Vec::with_capacity(files.len());
	let mut meta_out: Option<SongMeta> = None;
	let mut chart_out: Option<SongChart> = None;
	let mut buffer = Vec::new();
	for file in files {
		cancelled(cancel)?;
		let mut handle = open_listed(file)?;
		if matches!(file.kind, Kind::Ini | Kind::Chart) {
			read_exact_size(&mut handle, file, &mut buffer)?;
			still_listed(&handle, file)?;
			if file.kind == Kind::Chart {
				chart_out = Some(parse_chart(&buffer)?);
			} else if leaf(&file.rel).eq_ignore_ascii_case("song.ini") {
				meta_out = Some(parse_song_ini(&buffer)?);
			} else {
				let caps = TextCaps {
					file: RejectFile::SongIni,
					max_bytes: INI_MAX_BYTES,
					max_lines: INI_MAX_LINES,
					max_line_bytes: INI_MAX_LINE_BYTES,
				};
				split_lines(&buffer, caps)?;
			}
			texts.push(Some(std::mem::take(&mut buffer)));
		} else {
			let mut head = [0u8; PROBE_BYTES];
			let got = read_head(&mut handle, &mut head)?;
			if !has_signature(file.kind, &head[..got]) {
				return Err(reject(Reason::BadSignature));
			}
			texts.push(None);
		}
	}
	match (meta_out, chart_out) {
		(Some(meta), Some(chart)) => Ok(Checked { meta, chart, texts }),
		(None, _) => Err(reject(Reason::MissingIni)),
		(_, None) => Err(reject(Reason::MissingChart)),
	}
}

/// The result of hashing every file.
struct Hashed {
	audio: Vec<AudioRef>,
	image_count: u32,
	total_bytes: u64,
	chart_file: String,
	fingerprint: String,
}

/// Hashes every file and makes the fingerprint from the sorted names, sizes and hashes.
fn hash_all(
	files: &[Planned],
	texts: Vec<Option<Vec<u8>>>,
	cancel: &AtomicBool,
) -> Result<Hashed, PackRejection> {
	let mut out = Hashed {
		audio: Vec::new(),
		image_count: 0,
		total_bytes: 0,
		chart_file: String::new(),
		fingerprint: String::new(),
	};
	let mut fingerprint = Sha256::new();
	for (file, text) in files.iter().zip(texts) {
		cancelled(cancel)?;
		let digest = if let Some(bytes) = text {
			// The file must still be the one that was read.
			open_listed(file)?;
			Sha256::digest(&bytes)
		} else {
			hash_file(file, cancel)?
		};
		let raw = digest.as_slice();
		fingerprint.update(file.rel.as_bytes());
		fingerprint.update([0u8]);
		fingerprint.update(file.size.to_le_bytes());
		fingerprint.update(raw);
		out.total_bytes = out.total_bytes.saturating_add(file.size);
		match file.kind {
			Kind::Audio(kind) => out.audio.push(AudioRef {
				role: role_of(&file.rel),
				file_name: file.rel.clone(),
				size: file.size,
				sha256: hex(raw),
				kind,
			}),
			Kind::Image(_) => out.image_count += 1,
			Kind::Chart => out.chart_file.clone_from(&file.rel),
			Kind::Ini => {}
		}
	}
	out.fingerprint = hex(fingerprint.finalize().as_slice());
	Ok(out)
}

fn read_head(handle: &mut File, head: &mut [u8; PROBE_BYTES]) -> Result<usize, PackRejection> {
	let mut got = 0;
	while got < head.len() {
		match handle.read(&mut head[got..]) {
			Ok(0) => break,
			Ok(n) => got += n,
			Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
			Err(_) => return Err(reject(Reason::ReadFailed)),
		}
	}
	Ok(got)
}

/// Hashes a listed file in small blocks, checking cancellation between blocks and that the
/// file is the one listed before and after.
fn hash_file(
	file: &Planned,
	cancel: &AtomicBool,
) -> Result<sha2::digest::Output<Sha256>, PackRejection> {
	let mut handle = open_listed(file)?;
	let mut hasher = Sha256::new();
	let mut head = Head::new();
	let mut block = vec![0u8; PACK_HASH_BLOCK];
	let mut done: u64 = 0;
	loop {
		cancelled(cancel)?;
		let n = match handle.read(&mut block) {
			Ok(n) => n,
			Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
			Err(_) => return Err(reject(Reason::ReadFailed)),
		};
		if n == 0 {
			break;
		}
		done = done
			.checked_add(n as u64)
			.ok_or_else(|| reject(Reason::Changed))?;
		if done > file.size {
			return Err(reject(Reason::Changed));
		}
		head.push(&block[..n]);
		hasher.update(&block[..n]);
	}
	if done != file.size {
		return Err(reject(Reason::Changed));
	}
	still_listed(&handle, file)?;
	// The signature is judged on the bytes that were hashed, not only on the first look.
	if !has_signature(file.kind, head.bytes()) {
		return Err(reject(Reason::BadSignature));
	}
	Ok(hasher.finalize())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn planned(size: u64, kind: Kind, rel: &str) -> Planned {
		Planned {
			rel: rel.to_owned(),
			path: PathBuf::new(),
			size,
			modified: None,
			#[cfg(unix)]
			id: (0, 0),
			kind,
		}
	}

	#[test]
	fn the_total_may_reach_the_cap_and_not_pass_it() {
		let ogg = Kind::Audio(AudioKind::Ogg);
		let mut files = vec![
			planned(10, Kind::Ini, "song.ini"),
			planned(10, Kind::Chart, "n.chart"),
		];
		for n in 0..4 {
			files.push(planned(PACK_MAX_AUDIO_BYTES, ogg, &format!("{n}.ogg")));
		}
		files[0].size = 0;
		files[1].size = 0;
		assert!(check_plan(&files).is_ok(), "exactly the cap is allowed");
		files[0].size = 1;
		assert_eq!(
			check_plan(&files).expect_err("over").reason,
			Reason::PackTooLarge
		);
	}

	#[test]
	fn the_sum_cannot_wrap() {
		let ogg = Kind::Audio(AudioKind::Ogg);
		let files = vec![
			planned(0, Kind::Ini, "song.ini"),
			planned(0, Kind::Chart, "n.chart"),
			planned(PACK_MAX_AUDIO_BYTES, ogg, "a.ogg"),
			planned(u64::MAX, Kind::Image(PNG), "b.png"),
		];
		assert_eq!(
			check_plan(&files).expect_err("over").reason,
			Reason::PackTooLarge
		);
	}

	#[test]
	fn the_head_is_collected_from_reads_of_any_size() {
		let stream = b"OggS\x00\x02synthetic-bytes";
		for step in [1usize, 2, 3, 5, 11, 12, 64] {
			let mut head = Head::new();
			for chunk in stream.chunks(step) {
				head.push(chunk);
			}
			assert_eq!(head.bytes(), &stream[..PROBE_BYTES], "reads of {step}");
		}
		let mut head = Head::new();
		head.push(b"Ogg");
		assert_eq!(head.bytes(), b"Ogg");
		assert!(!has_signature(Kind::Audio(AudioKind::Ogg), head.bytes()));
	}

	#[test]
	fn a_missing_modification_time_on_either_side_is_a_change() {
		let now = SystemTime::now();
		assert!(!same_time(None, None));
		assert!(!same_time(Some(now), None));
		assert!(!same_time(None, Some(now)));
		assert!(same_time(Some(now), Some(now)));
		assert!(!same_time(
			Some(now),
			Some(now + std::time::Duration::from_secs(1))
		));
	}
}
