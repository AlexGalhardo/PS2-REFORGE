//! Rows, words, search, filters and sort over the 20-entry fixture (EPIC-008 TASK-216, AC-7:
//! FR-LIB-002, FR-LIB-006, FR-COMPAT-010).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design; emptiness checks read best as asserts"
)]

mod common;

use std::fs;
use std::path::Path;

use common::{entry, snapshot};
use reforgeon_app::view::library::{
	Filters, GROUPS, LEVELS, Row, SortKey, apply, chunks, columns_for, counts, level_code,
	level_glyph, level_group, level_name, reported_state_for_level, row_from, state_tone,
};
use reforgeon_core::GameState;
use serde_json::{Value, json};

fn rows() -> Vec<Row> {
	let regions = ["NTSC-U", "PAL", "NTSC-J", "NTSC-K"];
	let states = [
		"imported",
		"built",
		"build-failed",
		"playable",
		"experimental",
		"unsupported",
		"analysis-pending",
	];
	let words = ["Alpha", "Bravo", "Cedar", "Delta"];
	(0..20u8)
		.map(|i| {
			let serial = format!("SLUS-{:05}", 100 + u32::from(i));
			let title = (i % 5 != 4).then(|| format!("Sample Game {}", words[usize::from(i % 4)]));
			let mut e = entry(
				&serial,
				title.as_deref(),
				states[usize::from(i) % states.len()],
				i % 10,
			);
			if i % 3 == 0 {
				e.last_played_at = Some(format!("2026-11-{:02}T12:00:00Z", 1 + i));
			}
			row_from(&e, Some(regions[usize::from(i) % 4]), i != 7)
		})
		.collect()
}

fn names(rows: &[Row]) -> Vec<String> {
	rows.iter().map(|r| r.serial.clone()).collect()
}

fn to_json(rows: &[Row]) -> Value {
	Value::Array(
		rows.iter()
			.map(|r| {
				json!({
					"serial": r.serial, "title": r.title, "monogram": r.monogram, "region": r.region,
					"state": r.state, "tone": r.state_tone, "level": r.level,
					"image_ok": r.image_ok, "last_played": r.last_played,
				})
			})
			.collect(),
	)
}

fn query(q: &str) -> Filters {
	Filters {
		query: q.into(),
		..Filters::default()
	}
}

#[test]
fn every_state_renders_its_shared_word() {
	for state in GameState::ALL {
		let e = entry("SLUS-00001", Some("T"), state.as_str(), 1);
		assert_eq!(row_from(&e, None, true).state, state.to_string());
		assert!(state_tone(*state) <= 4);
	}
	assert_eq!(GameState::ALL.len(), 11);
}

#[test]
fn every_level_renders_its_name_glyph_and_code() {
	let design =
		fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/tokens/colors.slint"))
			.expect("generated colours");
	for (n, (name, glyph)) in LEVELS.iter().enumerate() {
		let n = u8::try_from(n).expect("level");
		assert_eq!(level_name(n), *name);
		assert_eq!(level_glyph(n), *glyph);
		assert_eq!(level_code(n), format!("C{n}"));
		// The words of the Rust table are the words of the generated Slint table.
		assert!(design.contains(&format!("@tr(\"{name}\")")), "{name}");
		assert!(design.contains(&format!("\"{glyph}\"")), "{glyph}");
	}
}

#[test]
fn levels_map_to_groups_and_to_the_reported_state() {
	let table: Vec<(u8, usize, &str)> = (0..10)
		.map(|n| (n, level_group(n), reported_state_for_level(n)))
		.collect();
	assert_eq!(
		table,
		vec![
			(0, 0, "built or earlier"),
			(1, 1, "built or earlier"),
			(2, 1, "built or earlier"),
			(3, 2, "built or earlier"),
			(4, 3, "experimental"),
			(5, 3, "experimental"),
			(6, 4, "playable"),
			(7, 4, "playable"),
			(8, 5, "playable"),
			(9, 5, "playable"),
		]
	);
	assert_eq!(GROUPS.len(), 6);
}

#[test]
fn a_title_falls_back_to_the_serial_and_is_sanitised() {
	let e = entry("SLUS-00002", None, "imported", 1);
	assert_eq!(row_from(&e, None, true).title, "SLUS-00002");
	let e = entry("SLUS-00002", Some("Bad\u{202E}Name\n"), "imported", 1);
	assert_eq!(row_from(&e, None, true).title, "BadName ");
	let e = entry("SLUS-00002", Some("   "), "imported", 1);
	assert_eq!(row_from(&e, None, true).title, "SLUS-00002");
	assert_eq!(row_from(&e, None, true).region, "unknown");
	assert_eq!(row_from(&e, None, true).last_played, "never");
}

#[test]
fn the_twenty_entry_fixture_passes_every_search_filter_and_sort() {
	let all = rows();
	assert_eq!(all.len(), 20);
	let none = Filters::default();
	assert_eq!(apply(&all, &none, SortKey::Name).len(), 20);

	let mut out = serde_json::Map::new();
	let mut case = |name: &str, f: &Filters, sort: SortKey| {
		out.insert(name.to_owned(), json!(names(&apply(&all, f, sort))));
	};
	case("search_title", &query("bravo"), SortKey::Serial);
	case("search_serial", &query("00105"), SortKey::Serial);
	case("search_none", &query("zzz"), SortKey::Name);
	case(
		"state_built",
		&Filters {
			state: Some("built".into()),
			..Filters::default()
		},
		SortKey::Serial,
	);
	case(
		"group_playable",
		&Filters {
			group: Some(4),
			..Filters::default()
		},
		SortKey::Level,
	);
	case(
		"region_pal",
		&Filters {
			region: Some("PAL".into()),
			..Filters::default()
		},
		SortKey::Serial,
	);
	case(
		"combined",
		&Filters {
			query: "sample".into(),
			state: Some("imported".into()),
			group: Some(1),
			region: None,
		},
		SortKey::Serial,
	);
	for key in SortKey::ALL {
		case(&format!("sort_{key:?}"), &none, key);
	}
	snapshot("library_filters", &Value::Object(out));
	snapshot("library_rows", &to_json(&all));

	let visible = apply(&all, &query("bravo"), SortKey::Serial);
	assert!(!visible.is_empty());
	assert!(
		visible
			.iter()
			.all(|r| r.title.to_lowercase().contains("bravo"))
	);
	let sorted = apply(&all, &none, SortKey::Level);
	assert!(sorted.windows(2).all(|w| w[0].level >= w[1].level));
	assert!(apply(&all, &query("zzz"), SortKey::Name).is_empty());
	let both = Filters {
		query: "x".into(),
		state: Some("built".into()),
		..Filters::default()
	};
	assert_eq!(both.describe(), "search \"x\", state built");
	assert!(Filters::default().is_empty());
}

#[test]
fn counts_cover_every_row() {
	let c = counts(&rows());
	assert_eq!(c.total, 20);
	assert_eq!(c.by_state.values().sum::<usize>(), 20);
	assert_eq!(c.by_group.iter().sum::<usize>(), 20);
	assert_eq!(c.by_region.values().sum::<usize>(), 20);
}

#[test]
fn the_grid_is_cut_into_rows_of_the_column_count() {
	assert_eq!(columns_for(1920.0, 184.0, 16.0), 9);
	assert_eq!(columns_for(1000.0, 184.0, 16.0), 5);
	assert_eq!(columns_for(100.0, 184.0, 16.0), 1);
	assert_eq!(columns_for(1000.0, 0.0, 16.0), 1);
	assert_eq!(chunks(10, 4), vec![0..4, 4..8, 8..10]);
	assert!(chunks(0, 4).is_empty());
	assert_eq!(chunks(3, 0), vec![0..1, 1..2, 2..3]);
}
