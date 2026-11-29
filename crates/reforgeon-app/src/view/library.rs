//! Library rows, search, filters and sort (EPIC-008 FR-LIB-002, FR-LIB-006, FR-COMPAT-010).

use std::collections::BTreeMap;

use reforgeon_core::{GameState, LibraryEntry};

use super::text::{MAX_TITLE, monogram, sanitize};

/// Names and glyphs of the ten levels: `docs/design/design-system-b.md`.
pub const LEVELS: [(&str, &str); 10] = [
	("Unknown", "?"),
	("Disc identified", "\u{25c7}"),
	("Executable analysed", "\u{25c7}"),
	("Recompiled", "\u{25c6}"),
	("Boots", "\u{25b2}"),
	("Menus work", "\u{25b2}"),
	("Gameplay started", "\u{25cf}"),
	("Gameplay stable", "\u{25cf}"),
	("Campaign completed", "\u{2605}"),
	("Full compatibility", "\u{2605}"),
];

/// Groups of levels the filter offers (the glyph groups of the design).
pub const GROUPS: [&str; 6] = [
	"Unknown",
	"Identified",
	"Recompiled",
	"Experimental range",
	"Playable range",
	"Complete",
];

#[must_use]
pub fn level_code(level: u8) -> String {
	format!("C{level}")
}

#[must_use]
pub fn level_name(level: u8) -> &'static str {
	LEVELS.get(usize::from(level)).map_or(LEVELS[9].0, |l| l.0)
}

#[must_use]
pub fn level_glyph(level: u8) -> &'static str {
	LEVELS.get(usize::from(level)).map_or(LEVELS[9].1, |l| l.1)
}

/// Index into [`GROUPS`].
#[must_use]
pub fn level_group(level: u8) -> usize {
	match level {
		0 => 0,
		1 | 2 => 1,
		3 => 2,
		4 | 5 => 3,
		6 | 7 => 4,
		_ => 5,
	}
}

/// The state words SDD-000 section 5 gives to a report of this level: C0 to C3 map to `built`
/// or earlier, C4 and C5 to `experimental`, C6 and above to `playable`.
#[must_use]
pub fn reported_state_for_level(level: u8) -> &'static str {
	match level {
		0..=3 => "built or earlier",
		4 | 5 => "experimental",
		_ => "playable",
	}
}

/// 0 neutral, 1 info, 2 success, 3 warning, 4 danger.
#[must_use]
pub fn state_tone(state: GameState) -> i32 {
	match state {
		GameState::Imported => 0,
		GameState::AnalysisPending
		| GameState::Analyzing
		| GameState::Building
		| GameState::Running
		| GameState::Built => 1,
		GameState::Playable => 2,
		GameState::Experimental | GameState::UpdateAvailable => 3,
		GameState::BuildFailed | GameState::Unsupported => 4,
	}
}

/// One game as the screens show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
	pub id: String,
	pub title: String,
	pub serial: String,
	pub monogram: String,
	pub region: String,
	/// The shared state name, verbatim from `GameState::to_string`.
	pub state: String,
	pub state_tone: i32,
	pub level: u8,
	pub image_ok: bool,
	pub last_played: String,
	/// 0 to 1, a stable pick of the neutral cover tint.
	pub tint: f32,
}

/// Builds a row. `region` comes from the identity record; `image_ok` from the file check.
#[must_use]
pub fn row_from(entry: &LibraryEntry, region: Option<&str>, image_ok: bool) -> Row {
	let serial = sanitize(&entry.game_id, MAX_TITLE);
	let title = entry
		.title
		.as_deref()
		.map(|t| sanitize(t, MAX_TITLE))
		.filter(|t| !t.trim().is_empty())
		.unwrap_or_else(|| serial.clone());
	let hash: u32 = entry
		.game_id
		.bytes()
		.fold(7, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
	Row {
		monogram: monogram(&title, &serial),
		id: entry.game_id.clone(),
		title,
		serial,
		region: region.map_or_else(|| "unknown".to_owned(), |r| sanitize(r, 16)),
		state: entry.state.to_string(),
		state_tone: state_tone(entry.state),
		level: entry.compat_level.number(),
		image_ok,
		last_played: entry
			.last_played_at
			.as_deref()
			.map_or_else(|| "never".to_owned(), |t| t.chars().take(10).collect()),
		tint: f32::from(u8::try_from(hash % 100).unwrap_or(0)) / 100.0,
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
	#[default]
	Name,
	Serial,
	Level,
	State,
	LastPlayed,
}

impl SortKey {
	pub const ALL: [Self; 5] = [
		Self::Name,
		Self::Serial,
		Self::Level,
		Self::State,
		Self::LastPlayed,
	];

	#[must_use]
	pub fn label(self) -> &'static str {
		match self {
			Self::Name => "Name",
			Self::Serial => "Serial",
			Self::Level => "Level, highest first",
			Self::State => "State",
			Self::LastPlayed => "Last played",
		}
	}
}

/// What the toolbar and the sidebar ask for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filters {
	pub query: String,
	pub state: Option<String>,
	pub group: Option<usize>,
	pub region: Option<String>,
}

impl Filters {
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.query.trim().is_empty()
			&& self.state.is_none()
			&& self.group.is_none()
			&& self.region.is_none()
	}

	/// A sentence naming the filters that apply, for the filtered-empty state.
	#[must_use]
	pub fn describe(&self) -> String {
		let mut parts = Vec::new();
		if !self.query.trim().is_empty() {
			parts.push(format!("search \"{}\"", sanitize(self.query.trim(), 40)));
		}
		if let Some(s) = &self.state {
			parts.push(format!("state {s}"));
		}
		if let Some(g) = self.group {
			parts.push(format!(
				"level group {}",
				GROUPS.get(g).copied().unwrap_or("?")
			));
		}
		if let Some(r) = &self.region {
			parts.push(format!("region {r}"));
		}
		parts.join(", ")
	}

	#[must_use]
	pub fn matches(&self, row: &Row) -> bool {
		let q = self.query.trim().to_lowercase();
		(q.is_empty()
			|| row.title.to_lowercase().contains(&q)
			|| row.serial.to_lowercase().contains(&q))
			&& self.state.as_ref().is_none_or(|s| *s == row.state)
			&& self.group.is_none_or(|g| g == level_group(row.level))
			&& self.region.as_ref().is_none_or(|r| *r == row.region)
	}
}

/// The visible rows: filtered, then sorted. Ties keep name then serial order.
#[must_use]
pub fn apply(rows: &[Row], filters: &Filters, sort: SortKey) -> Vec<Row> {
	let mut out: Vec<Row> = rows
		.iter()
		.filter(|r| filters.matches(r))
		.cloned()
		.collect();
	out.sort_by(|a, b| {
		let primary = match sort {
			SortKey::Name => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
			SortKey::Serial => a.serial.cmp(&b.serial),
			SortKey::Level => b.level.cmp(&a.level),
			SortKey::State => a.state.cmp(&b.state),
			SortKey::LastPlayed => b.last_played.cmp(&a.last_played),
		};
		primary
			.then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
			.then_with(|| a.serial.cmp(&b.serial))
	});
	out
}

/// Counts for the sidebar filters, over all rows (not only the visible ones).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Counts {
	pub total: usize,
	pub by_state: BTreeMap<String, usize>,
	pub by_group: [usize; 6],
	pub by_region: BTreeMap<String, usize>,
}

#[must_use]
pub fn counts(rows: &[Row]) -> Counts {
	let mut c = Counts {
		total: rows.len(),
		..Counts::default()
	};
	for r in rows {
		*c.by_state.entry(r.state.clone()).or_default() += 1;
		c.by_group[level_group(r.level)] += 1;
		*c.by_region.entry(r.region.clone()).or_default() += 1;
	}
	c
}

/// Columns of the grid for `width` of space (a ratio of lengths, so the unit does not matter).
#[must_use]
pub fn columns_for(width: f32, tile: f32, gap: f32) -> usize {
	if tile <= 0.0 || width < tile {
		return 1;
	}
	let n = ((width + gap) / (tile + gap)).floor();
	if n.is_finite() && n >= 1.0 {
		// The value is a small positive whole number here.
		#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
		let n = n as usize;
		n
	} else {
		1
	}
}

/// Indexes of `len` items cut into rows of `columns`.
#[must_use]
pub fn chunks(len: usize, columns: usize) -> Vec<std::ops::Range<usize>> {
	let columns = columns.max(1);
	(0..len)
		.step_by(columns)
		.map(|start| start..(start + columns).min(len))
		.collect()
}
