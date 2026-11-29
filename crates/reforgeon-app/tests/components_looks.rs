//! The two looks of `GameTile`, `ListRow`, `StageList` and `Dialog` (EPIC-030 TASK-603). With no new
//! property each one is what the screens use today; with `v2` set it follows the version 2 design
//! (`docs/design/design-system-b.md`, `launcher-reforgeon.md` section 7.4).

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod common;

use common::{find, init, one, press};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use reforgeon_app::input::action::{Action, Key, KeyStroke};
use reforgeon_app::input::dispatch::{dispatch_action, dispatch_stroke};
use reforgeon_app::ui::{Focus, Gallery, Metrics, Motion, Palette, StageRow, ThemeMode};
use slint::platform::{Key as SlintKey, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, ModelRc, SharedString, VecModel};

const LONG_STATUS: &str = "Gallery long status that cannot fit beside the badge";

fn gallery() -> Gallery {
	init();
	let g = Gallery::new().expect("gallery");
	g.show().expect("show");
	g
}

fn stages() -> ModelRc<StageRow> {
	let row = |number: i32, name: &str, status: &str, tone: i32, duration: &str| StageRow {
		number,
		name: SharedString::from(name),
		status: SharedString::from(status),
		glyph: SharedString::from("*"),
		tone,
		duration: SharedString::from(duration),
	};
	ModelRc::new(VecModel::from(vec![
		row(1, "read", "done", 2, "2 s"),
		row(2, "build", "running", 1, "5 s"),
		row(3, "save", "waiting", 0, ""),
	]))
}

/// The tile (the narrow item) of this name.
fn items_named(g: &Gallery, name: &str) -> ElementHandle {
	let tile_width = g.global::<Metrics>().get_size_tile_width();
	find(g, name)
		.into_iter()
		.find(|e| e.size().width <= tile_width + 0.5)
		.expect("the tile")
}

/// The one of these elements that lies inside `tile`.
fn inside(tile: &ElementHandle, found: Vec<ElementHandle>) -> ElementHandle {
	let (x, y) = (tile.absolute_position().x, tile.absolute_position().y);
	found
		.into_iter()
		.find(|e| {
			let p = e.absolute_position();
			p.x >= x - 0.5
				&& p.x <= x + tile.size().width
				&& p.y >= y - 0.5
				&& p.y <= y + tile.size().height
		})
		.expect("an element inside the tile")
}

fn texts(g: &Gallery, label: &str) -> Vec<ElementHandle> {
	find(g, label)
		.into_iter()
		.filter(|e| e.accessible_role() == Some(AccessibleRole::Text))
		.collect()
}

#[test]
fn components_default_looks_keep_the_level_the_serial_and_the_sizes() {
	let g = gallery();
	let metrics = g.global::<Metrics>();
	let tiles = find(&g, "Sample Game SLUS-00000, Built");
	assert_eq!(tiles.len(), 3, "two tiles and a row, as before");
	for e in &tiles {
		assert!(
			e.accessible_description().is_none_or(|d| d.is_empty()),
			"a default item has no description"
		);
	}
	let tile = &tiles[0];
	assert!((tile.size().width - metrics.get_size_tile_width()).abs() < 0.01);
	assert!((tile.size().height - metrics.get_size_tile_height()).abs() < 0.01);
	let row = tiles
		.iter()
		.find(|e| e.size().width > metrics.get_size_tile_width() + 1.0)
		.expect("the row");
	let want = metrics.get_size_control_height() + metrics.get_space_3();
	assert!((row.size().height - want).abs() < 0.01);
	assert_eq!(
		find(&g, "C3 Recompiled").len(),
		5,
		"the level badges of the gallery, the two tiles and the row: a v2 item adds none"
	);
	assert_eq!(
		find(&g, "Build stages").len(),
		1,
		"one list in the old look"
	);
}

#[test]
fn components_tile_in_the_new_look_is_named_by_console_and_status_with_no_level() {
	let g = gallery();
	let items = find(&g, "Sample Game, PlayStation 2, Ready");
	let tile = items
		.iter()
		.find(|e| e.size().width <= g.global::<Metrics>().get_size_tile_width() + 0.5)
		.expect("the tile");
	assert_eq!(tile.accessible_role(), Some(AccessibleRole::ListItem));
	assert_eq!(
		tile.accessible_description().as_deref(),
		Some("Built"),
		"the description is the canonical state name"
	);
	assert_eq!(tile.accessible_item_selected(), Some(true), "focused");
	let before = g.get_clicks();
	tile.invoke_accessible_default_action();
	assert_eq!(g.get_clicks(), before + 1);
	assert_eq!(
		texts(&g, "PlayStation 2").len(),
		4,
		"the two gallery badges, and a console badge on the tile and on the row"
	);
	assert_eq!(
		texts(&g, "Ready").len(),
		2,
		"a status tag on the tile and on the row"
	);
	assert_eq!(
		find(&g, "C3 Recompiled").len(),
		5,
		"the new look shows no level and no serial"
	);
	assert!(find(&g, "SLUS-00000").is_empty());
}

#[test]
fn components_row_in_the_new_look_is_named_by_console_and_status_with_no_level() {
	let g = gallery();
	let metrics = g.global::<Metrics>();
	let items = find(&g, "Sample Game, PlayStation 2, Ready");
	let row = items
		.iter()
		.find(|e| e.size().width > metrics.get_size_tile_width() + 1.0)
		.expect("the row");
	assert_eq!(row.accessible_role(), Some(AccessibleRole::ListItem));
	assert_eq!(row.accessible_description().as_deref(), Some("Built"));
	assert_eq!(row.accessible_item_selected(), Some(false));
	let want = metrics.get_size_control_height() + metrics.get_space_3();
	assert!(
		(row.size().height - want).abs() < 0.01,
		"same height as today"
	);
	let before = g.get_clicks();
	row.invoke_accessible_default_action();
	assert_eq!(g.get_clicks(), before + 1);
}

#[test]
fn components_long_console_and_status_stay_inside_and_the_tag_drops_under_the_badge() {
	let g = gallery();
	let metrics = g.global::<Metrics>();
	let width = metrics.get_size_sidebar_width() + metrics.get_size_tile_width() * 2.0;
	let height = metrics.get_size_tile_height() + metrics.get_size_toolbar_height() * 2.0;
	g.window().set_size(slint::LogicalSize::new(width, height));
	let name = format!("Missing Game, PlayStation Portable, {LONG_STATUS}");
	let items = find(&g, &name);
	let tile = items
		.iter()
		.find(|e| e.size().width <= metrics.get_size_tile_width() + 0.5)
		.expect("the long tile");
	let badge = &inside(tile, texts(&g, "PlayStation Portable"));
	let tag = &texts(&g, LONG_STATUS)[0];
	let right = tile.absolute_position().x + tile.size().width;
	for e in [badge, tag] {
		assert!(e.absolute_position().x >= tile.absolute_position().x);
		assert!(e.absolute_position().x + e.size().width <= right + 0.5);
	}
	assert!(
		tag.absolute_position().y >= badge.absolute_position().y + badge.size().height - 0.5,
		"the tag goes under the badge when they do not fit"
	);
	let short_tile = items_named(&g, "Sample Game, PlayStation 2, Ready");
	let short_badge = &inside(&short_tile, texts(&g, "PlayStation 2"));
	let short_tag = &inside(&short_tile, texts(&g, "Ready"));
	assert!(
		(short_badge.absolute_position().y - short_tag.absolute_position().y).abs() < 0.5,
		"a short pair shares a line"
	);
	for e in items
		.iter()
		.filter(|e| e.size().width > metrics.get_size_tile_width() + 1.0)
	{
		assert!(e.absolute_position().x + e.size().width <= width + 0.5);
	}
}

#[test]
fn components_stage_list_plain_rows_say_step_name_state_and_time() {
	let g = gallery();
	g.set_stages(stages());
	one(&g, "Build steps", AccessibleRole::List);
	for label in [
		"step 1 of 3, read, done, 2 s",
		"step 2 of 3, build, running, 5 s",
		"step 3 of 3, save, waiting, ",
	] {
		let rows = find(&g, label);
		assert_eq!(rows.len(), 1, "{label}");
		assert_eq!(rows[0].accessible_role(), Some(AccessibleRole::ListItem));
	}
	assert_eq!(
		find(&g, "1 read: done").len(),
		1,
		"the old list of the gallery is untouched"
	);
	assert_eq!(find(&g, "Build stages").len(), 1);
}

#[test]
fn components_stage_list_icons_follow_the_tone_in_the_new_look_only() {
	let g = gallery();
	g.set_stages(stages());
	let kinds = |label: &str| -> Vec<String> {
		find(&g, label)[0]
			.query_descendants()
			.match_type_name("Icon")
			.find_all()
			.iter()
			.map(|i| {
				i.accessible_id()
					.map_or_else(String::new, |s| s.to_string())
			})
			.collect()
	};
	assert_eq!(kinds("step 1 of 3, read, done, 2 s"), vec!["check"]);
	assert_eq!(kinds("step 2 of 3, build, running, 5 s"), vec!["running"]);
	assert_eq!(kinds("step 3 of 3, save, waiting, "), vec!["waiting"]);
	assert!(
		kinds("1 read: done").is_empty(),
		"the old list draws no icon"
	);
}

fn panel_width(g: &Gallery) -> f32 {
	ElementHandle::find_by_element_id(g, "Dialog::panel")
		.next()
		.expect("panel")
		.size()
		.width
}

#[test]
fn components_dialog_panel_is_480_wide_in_the_new_look_and_unchanged_in_the_old() {
	let g = gallery();
	g.set_dialog_v2(true);
	open_dialog(&g);
	assert!((panel_width(&g) - g.global::<Metrics>().get_size_dialog_width()).abs() < 0.01);
	let g = gallery();
	open_dialog(&g);
	assert!((panel_width(&g) - g.global::<Metrics>().get_size_tile_width() * 3.0).abs() < 0.01);
}

fn open_dialog(g: &Gallery) {
	one(g, "Gallery open dialog", AccessibleRole::Button).invoke_accessible_default_action();
	common::settle();
	one(g, "Gallery dialog", AccessibleRole::Groupbox);
}

#[test]
fn components_dialog_with_the_current_scrim_keeps_focus_escape_and_clicks_inside() {
	dialog_swallows_clicks_and_keeps_focus(false);
}

#[test]
fn components_dialog_with_the_new_scrim_keeps_focus_escape_and_clicks_inside() {
	dialog_swallows_clicks_and_keeps_focus(true);
}

fn dialog_swallows_clicks_and_keeps_focus(v2: bool) {
	let g = gallery();
	g.set_dialog_v2(v2);
	open_dialog(&g);
	let focus = g.global::<Focus>();
	assert_eq!(focus.get_current(), "Gallery dialog cancel");
	for _ in 0..6 {
		dispatch_stroke(g.window(), KeyStroke::plain(Key::Tab));
		let now = focus.get_current();
		assert!(
			now == "Gallery dialog confirm" || now == "Gallery dialog cancel",
			"focus left the dialog: {now}"
		);
	}
	// A press on the scrim, over a button below it, reaches nothing and does not close it.
	let under = one(&g, "Gallery primary", AccessibleRole::Button);
	let at = under.absolute_position();
	let pos = LogicalPosition::new(at.x + 2.0, at.y + 2.0);
	let clicks = g.get_clicks();
	g.window()
		.dispatch_event(WindowEvent::PointerMoved { position: pos });
	g.window().dispatch_event(WindowEvent::PointerPressed {
		position: pos,
		button: PointerEventButton::Left,
	});
	g.window().dispatch_event(WindowEvent::PointerReleased {
		position: pos,
		button: PointerEventButton::Left,
	});
	assert_eq!(g.get_clicks(), clicks, "the click did not pass through");
	assert!(g.get_dialog_open(), "the scrim does not close the dialog");
	assert!(dispatch_action(g.window(), Action::Back));
	assert!(!g.get_dialog_open(), "Escape closes it");
	assert_eq!(focus.get_current(), "Gallery open dialog", "focus returns");
}

#[test]
fn components_new_looks_hold_in_every_theme_with_reduced_motion() {
	let g = gallery();
	g.set_stages(stages());
	for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::HighContrast] {
		g.global::<Palette>().set_mode(mode);
		for label in [
			"Sample Game, PlayStation 2, Ready",
			"step 2 of 3, build, running, 5 s",
		] {
			assert!(!find(&g, label).is_empty(), "{label} under {mode:?}");
		}
	}
	g.global::<Motion>().set_reduced(true);
	g.set_dialog_v2(true);
	open_dialog(&g);
	press(g.window(), SlintKey::Escape);
	assert!(!g.get_dialog_open());
}

#[test]
fn components_row_columns_are_176_152_and_96_pixels_so_rows_line_up() {
	// design: console 176 px, status 152 px, last played 96 px (launcher-reforgeon.md 7.4)
	let g = gallery();
	let items = find(&g, "Sample Game, PlayStation 2, Ready");
	let row = items
		.iter()
		.find(|e| e.size().width > g.global::<Metrics>().get_size_tile_width() + 1.0)
		.expect("the row");
	let spacing = g.global::<Metrics>().get_space_4();
	let badge = row
		.query_descendants()
		.match_type_name("ConsoleBadge")
		.find_first()
		.expect("badge");
	let tag = row
		.query_descendants()
		.match_type_name("Tag")
		.find_first()
		.expect("tag");
	let played = row
		.query_descendants()
		.match_type_name("Text")
		.find_all()
		.into_iter()
		.max_by(|a, b| a.absolute_position().x.total_cmp(&b.absolute_position().x))
		.expect("last played");
	let close = |a: f32, b: f32| (a - b).abs() < 0.01;
	assert!(close(
		tag.absolute_position().x - badge.absolute_position().x,
		176.0 + spacing
	));
	assert!(close(
		played.absolute_position().x - tag.absolute_position().x,
		152.0 + spacing
	));
	assert!(close(played.size().width, 96.0));
}
