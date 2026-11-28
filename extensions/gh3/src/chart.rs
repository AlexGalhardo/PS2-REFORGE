//! The `.chart` reader (EPIC-020 D-7, D-8; behaviour in `docs/research/gh3-chart-formats.md`).
//!
//! Pure: bytes in, a [`SongChart`] or a [`PackRejection`] out. Names carried by the file are
//! never joined to a path; [`match_streams`] only compares them with names the pack
//! validator already accepted.

use std::collections::{BTreeMap, HashSet};

use crate::error::{PackRejection, Reason, RejectFile};
use crate::limits::{
	CHART_MAX_BYTES, CHART_MAX_HEADER_BYTES, CHART_MAX_LINE_BYTES, CHART_MAX_LINES,
	CHART_MAX_NAME_CHARS, CHART_MAX_NOTES_PER_TRACK, CHART_MAX_RESOLUTION,
	CHART_MAX_SECTION_EVENTS, CHART_MAX_STREAM_BYTES, CHART_MAX_SYNC_EVENTS, CHART_MIN_RESOLUTION,
};
use crate::textin::{TextCaps, check_text, parse_u32_in, split_lines};

const CAPS: TextCaps = TextCaps {
	file: RejectFile::Chart,
	max_bytes: CHART_MAX_BYTES,
	max_lines: CHART_MAX_LINES,
	max_line_bytes: CHART_MAX_LINE_BYTES,
};

/// Note flag set by a forced-note marker at the same tick.
pub const FLAG_FORCED: u8 = 1;
/// Note flag set by a tap marker at the same tick.
pub const FLAG_TAP: u8 = 2;

/// Difficulty of a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Difficulty {
	Easy,
	Medium,
	Hard,
	Expert,
}

/// Part of a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
	Single,
	DoubleGuitar,
	DoubleBass,
	DoubleRhythm,
	Drums,
	Keyboard,
}

/// One note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Note {
	pub tick: u32,
	pub lane: u8,
	pub length: u32,
	pub flags: u8,
}

/// Role of an audio stream named by the song section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StreamRole {
	Song,
	Guitar,
	Rhythm,
	Drums,
	Vocals,
	Crowd,
}

/// A stream name carried by the chart. It is a label, never a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamRef {
	pub role: StreamRole,
	pub name: String,
}

/// A chart in the neutral model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SongChart {
	/// Ticks per beat, 1 to 65,535.
	pub resolution: u32,
	/// `(tick, tempo in thousandths of a beat per minute)`, sorted by tick.
	pub tempo: Vec<(u32, u32)>,
	/// `(tick, numerator, log2 of denominator)`, sorted by tick.
	pub signatures: Vec<(u32, u8, u8)>,
	/// `(tick, name)`, sorted by tick.
	pub sections: Vec<(u32, String)>,
	pub tracks: BTreeMap<(Difficulty, Part), Vec<Note>>,
	pub streams: Vec<StreamRef>,
	/// Entries and keys that were read and dropped; never kept as text.
	pub ignored: u32,
}

fn fail(reason: Reason, line: usize) -> PackRejection {
	PackRejection::at(RejectFile::Chart, reason, line)
}

fn unquote(value: &str) -> &str {
	value
		.strip_prefix('"')
		.and_then(|v| v.strip_suffix('"'))
		.unwrap_or(value)
}

fn parse_header(line: &str) -> Option<&str> {
	let inner = line.strip_prefix('[')?.strip_suffix(']')?;
	(!inner.is_empty()
		&& inner.len() <= CHART_MAX_HEADER_BYTES
		&& inner
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || b == b'_'))
	.then_some(inner)
}

fn track_of(name: &str) -> Option<(Difficulty, Part)> {
	let (difficulty, rest) = [
		("Easy", Difficulty::Easy),
		("Medium", Difficulty::Medium),
		("Hard", Difficulty::Hard),
		("Expert", Difficulty::Expert),
	]
	.into_iter()
	.find_map(|(prefix, d)| name.strip_prefix(prefix).map(|rest| (d, rest)))?;
	let part = match rest {
		"Single" => Part::Single,
		"DoubleGuitar" => Part::DoubleGuitar,
		"DoubleBass" => Part::DoubleBass,
		"DoubleRhythm" => Part::DoubleRhythm,
		"Drums" => Part::Drums,
		"Keyboard" => Part::Keyboard,
		_ => return None,
	};
	Some((difficulty, part))
}

fn stream_role(key: &str) -> Option<StreamRole> {
	const KEYS: [(&str, StreamRole); 6] = [
		("musicstream", StreamRole::Song),
		("guitarstream", StreamRole::Guitar),
		("rhythmstream", StreamRole::Rhythm),
		("drumstream", StreamRole::Drums),
		("vocalstream", StreamRole::Vocals),
		("crowdstream", StreamRole::Crowd),
	];
	KEYS.iter()
		.find(|(name, _)| key.eq_ignore_ascii_case(name))
		.map(|(_, role)| *role)
}

/// What the entries of one section are, decided once from its header.
enum Kind {
	Song,
	Sync,
	Events,
	Track(Difficulty, Part),
	Other,
}

#[derive(Default)]
struct TrackBuilder {
	notes: Vec<Note>,
	markers: Vec<(u32, u8)>,
	raw_entries: usize,
}

struct Reader {
	chart: SongChart,
	resolution: Option<u32>,
	song_keys: HashSet<String>,
	sync_events: usize,
	builders: BTreeMap<(Difficulty, Part), TrackBuilder>,
}

impl Reader {
	fn ignore(&mut self) {
		self.chart.ignored = self.chart.ignored.saturating_add(1);
	}

	fn song_entry(&mut self, key: &str, value: &str, line: usize) -> Result<(), PackRejection> {
		let key = key.to_ascii_lowercase();
		if !self.song_keys.insert(key.clone()) {
			return Err(fail(Reason::DuplicateKey, line));
		}
		let value = unquote(value);
		if key == "resolution" {
			let resolution = parse_u32_in(value, CHART_MIN_RESOLUTION, CHART_MAX_RESOLUTION)
				.map_err(|r| fail(r, line))?;
			self.resolution = Some(resolution);
		} else if let Some(role) = stream_role(&key) {
			check_text(value, CHART_MAX_STREAM_BYTES).map_err(|r| fail(r, line))?;
			if value.len() > CHART_MAX_STREAM_BYTES {
				return Err(fail(Reason::TextTooLong, line));
			}
			if value.is_empty() {
				self.ignore();
			} else {
				self.chart.streams.push(StreamRef {
					role,
					name: value.to_owned(),
				});
			}
		} else {
			self.ignore();
		}
		Ok(())
	}

	fn sync_entry(&mut self, tick: u32, rest: &str, line: usize) -> Result<(), PackRejection> {
		let mut tokens = rest.split_whitespace();
		let kind = tokens.next();
		let args: Vec<&str> = tokens.collect();
		match (kind, args.as_slice()) {
			(Some("TS"), [num] | [num, _]) => {
				let numerator = parse_u32_in(num, 1, 255).map_err(|r| fail(r, line))?;
				let log2 = match args.get(1) {
					Some(d) => parse_u32_in(d, 0, 7).map_err(|r| fail(r, line))?,
					None => 2,
				};
				self.count_sync(line)?;
				// Both are range-checked above, so the conversions cannot fail.
				self.chart.signatures.push((
					tick,
					u8::try_from(numerator).map_err(|_| fail(Reason::NumberOutOfRange, line))?,
					u8::try_from(log2).map_err(|_| fail(Reason::NumberOutOfRange, line))?,
				));
			}
			(Some("B"), [value]) => {
				let micro = parse_u32_in(value, 1, u32::MAX).map_err(|r| fail(r, line))?;
				self.count_sync(line)?;
				self.chart.tempo.push((tick, micro));
			}
			(Some("TS" | "B"), _) => return Err(fail(Reason::BadEntry, line)),
			_ => self.ignore(),
		}
		Ok(())
	}

	fn count_sync(&mut self, line: usize) -> Result<(), PackRejection> {
		self.sync_events += 1;
		if self.sync_events > CHART_MAX_SYNC_EVENTS {
			return Err(fail(Reason::TooManyEvents, line));
		}
		Ok(())
	}

	fn event_entry(&mut self, tick: u32, rest: &str, line: usize) -> Result<(), PackRejection> {
		let Some(text) = rest
			.strip_prefix('E')
			.filter(|t| t.starts_with(char::is_whitespace))
		else {
			self.ignore();
			return Ok(());
		};
		let Some(name) = unquote(text.trim())
			.strip_prefix("section ")
			.map(str::trim)
			.filter(|n| !n.is_empty())
		else {
			self.ignore();
			return Ok(());
		};
		check_text(name, CHART_MAX_NAME_CHARS).map_err(|r| fail(r, line))?;
		if self.chart.sections.len() >= CHART_MAX_SECTION_EVENTS {
			return Err(fail(Reason::TooManyEvents, line));
		}
		self.chart.sections.push((tick, name.to_owned()));
		Ok(())
	}

	fn track_entry(
		&mut self,
		track: (Difficulty, Part),
		tick: u32,
		rest: &str,
		line: usize,
	) -> Result<(), PackRejection> {
		let mut tokens = rest.split_whitespace();
		if tokens.next() != Some("N") {
			self.ignore();
			return Ok(());
		}
		let args: Vec<&str> = tokens.collect();
		let [lane_text, length_text] = args.as_slice() else {
			return Err(fail(Reason::BadEntry, line));
		};
		let lane_raw = parse_u32_in(lane_text, 0, 7).map_err(|_| fail(Reason::BadLane, line))?;
		let length = parse_u32_in(length_text, 0, u32::MAX).map_err(|r| fail(r, line))?;
		if tick.checked_add(length).is_none() {
			return Err(fail(Reason::TickOverflow, line));
		}
		let lane_id = u8::try_from(lane_raw).map_err(|_| fail(Reason::BadLane, line))?;
		let builder = self.builders.entry(track).or_default();
		builder.raw_entries += 1;
		if builder.raw_entries > CHART_MAX_NOTES_PER_TRACK {
			return Err(fail(Reason::TooManyNotes, line));
		}
		if track.1 == Part::Drums {
			if lane_id <= 5 {
				builder.notes.push(Note {
					tick,
					lane: lane_id,
					length,
					flags: 0,
				});
			} else {
				self.ignore();
			}
			return Ok(());
		}
		match lane_id {
			5 => builder.markers.push((tick, FLAG_FORCED)),
			6 => builder.markers.push((tick, FLAG_TAP)),
			_ => builder.notes.push(Note {
				tick,
				lane: lane_id,
				length,
				flags: 0,
			}),
		}
		Ok(())
	}

	fn finish(mut self) -> Result<SongChart, PackRejection> {
		let resolution = self
			.resolution
			.ok_or_else(|| PackRejection::new(RejectFile::Chart, Reason::MissingResolution))?;
		self.chart.resolution = resolution;
		let mut dropped = 0u32;
		for (key, mut builder) in std::mem::take(&mut self.builders) {
			builder.notes.sort();
			// Markers are merged per tick first, then applied in one walk over the sorted
			// notes: a chart of many notes and many markers on one tick stays linear.
			builder.markers.sort_unstable();
			let mut merged: Vec<(u32, u8, u32)> = Vec::new();
			for (tick, flag) in builder.markers {
				match merged.last_mut() {
					Some((last, flags, count)) if *last == tick => {
						*flags |= flag;
						*count += 1;
					}
					_ => merged.push((tick, flag, 1)),
				}
			}
			let mut first = 0;
			for (tick, flag, count) in merged {
				while first < builder.notes.len() && builder.notes[first].tick < tick {
					first += 1;
				}
				let mut hit = false;
				for note in builder.notes[first..]
					.iter_mut()
					.take_while(|n| n.tick == tick)
				{
					note.flags |= flag;
					hit = true;
				}
				if !hit {
					dropped = dropped.saturating_add(count);
				}
			}
			self.chart.tracks.insert(key, builder.notes);
		}
		self.chart.ignored = self.chart.ignored.saturating_add(dropped);
		self.chart.tempo.sort_by_key(|(tick, _)| *tick);
		self.chart.signatures.sort_by_key(|(tick, _, _)| *tick);
		self.chart.sections.sort_by_key(|(tick, _)| *tick);
		Ok(self.chart)
	}
}

/// Reads a `.chart` file.
///
/// # Errors
/// A [`PackRejection`] naming the file, the first offending line and a fixed reason.
pub fn parse_chart(bytes: &[u8]) -> Result<SongChart, PackRejection> {
	let lines = split_lines(bytes, CAPS)?;
	let mut reader = Reader {
		chart: SongChart::default(),
		resolution: None,
		song_keys: HashSet::new(),
		sync_events: 0,
		builders: BTreeMap::new(),
	};
	let mut seen: HashSet<&str> = HashSet::new();
	let mut at = 0;
	while at < lines.len() {
		let number = at + 1;
		let line = lines[at].trim();
		at += 1;
		if line.is_empty() {
			continue;
		}
		let name = parse_header(line).ok_or_else(|| {
			let reason = if line.starts_with('[') {
				Reason::BadSectionHeader
			} else {
				Reason::TextOutsideSection
			};
			fail(reason, number)
		})?;
		if !seen.insert(name) {
			return Err(fail(Reason::DuplicateSection, number));
		}
		let kind = match name {
			"Song" => Kind::Song,
			"SyncTrack" => Kind::Sync,
			"Events" => Kind::Events,
			other => track_of(other).map_or(Kind::Other, |(d, p)| Kind::Track(d, p)),
		};

		while at < lines.len() && lines[at].trim().is_empty() {
			at += 1;
		}
		if lines.get(at).map(|l| l.trim()) != Some("{") {
			return Err(fail(Reason::MissingBrace, number));
		}
		at += 1;

		let mut closed = false;
		while at < lines.len() {
			let entry_number = at + 1;
			let entry = lines[at].trim();
			at += 1;
			if entry.is_empty() {
				continue;
			}
			if entry == "}" {
				closed = true;
				break;
			}
			if entry.starts_with('[') || entry == "{" {
				return Err(fail(Reason::Unterminated, entry_number));
			}
			let (left, right) = entry
				.split_once('=')
				.ok_or_else(|| fail(Reason::BadEntry, entry_number))?;
			let (left, right) = (left.trim(), right.trim());
			if matches!(kind, Kind::Song) {
				reader.song_entry(left, right, entry_number)?;
				continue;
			}
			let tick =
				parse_u32_in(left, 0, u32::MAX).map_err(|_| fail(Reason::BadTick, entry_number))?;
			match kind {
				Kind::Sync => reader.sync_entry(tick, right, entry_number)?,
				Kind::Events => reader.event_entry(tick, right, entry_number)?,
				Kind::Track(d, p) => reader.track_entry((d, p), tick, right, entry_number)?,
				Kind::Other | Kind::Song => reader.ignore(),
			}
		}
		if !closed {
			return Err(fail(Reason::Unterminated, number));
		}
	}
	reader.finish()
}

/// How the stream names of a chart line up with the entries the validator accepted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StreamMatch {
	/// `(role, index into the accepted entries)`.
	pub matched: Vec<(StreamRole, usize)>,
	/// Roles whose name matched no accepted entry. The names are not kept.
	pub unmatched: Vec<StreamRole>,
}

/// Compares stream names with the accepted entries by exact match. A name is never joined to
/// a path, resolved or opened; a name with a separator, a colon or a dot-dot never matches.
#[must_use]
pub fn match_streams(streams: &[StreamRef], accepted: &[&str]) -> StreamMatch {
	let mut out = StreamMatch::default();
	for stream in streams {
		let looks_like_path = stream.name.contains(['/', '\\', ':']) || stream.name.contains("..");
		let hit = (!looks_like_path)
			.then(|| accepted.iter().position(|entry| *entry == stream.name))
			.flatten();
		match hit {
			Some(index) => out.matched.push((stream.role, index)),
			None => out.unmatched.push(stream.role),
		}
	}
	out
}
