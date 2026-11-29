//! The library screen against the real core (EPIC-008 TASK-218, AC-7, AC-9).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::sync::Arc;
use std::time::Instant;

use common::app::App;
use common::fake_backend::ListOnly;
use common::{entry, find, one, press, press_text};
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::controller::Controller;
use reforgeon_app::ui::{AppWindow, FilterKind, Route};
use reforgeon_core::GameRef;
use slint::platform::Key;
use slint::{ComponentHandle, Model};

fn serials(app: &App) -> Vec<String> {
	app.ui()
		.get_list_rows()
		.iter()
		.map(|r| r.serial.to_string())
		.collect()
}

/// Twenty synthetic games in the real core; three of them are built with the fake engine.
fn twenty() -> App {
	let app = App::new(true, false);
	for i in 0..20u32 {
		app.add(&format!("SLUS_001.{i:02}"), &format!("game{i}.iso"));
	}
	for serial in ["SLUS-00100", "SLUS-00105", "SLUS-00110"] {
		let id = reforgeon_core::GameId::new(serial).expect("id");
		app.backend
			.core()
			.build(&GameRef::Id(id), None)
			.expect("submit")
			.wait()
			.expect("built");
	}
	app.ctl.refresh();
	app.settle();
	app
}

#[test]
fn the_visible_set_follows_search_filters_and_sort() {
	let app = twenty();
	let ui = app.ui();
	assert_eq!(ui.get_total_count(), 20);
	assert_eq!(ui.get_visible_count(), 20);
	let all = serials(&app);
	assert_eq!(all.len(), 20);
	let mut sorted = all.clone();
	sorted.sort();
	assert_eq!(all, sorted, "sorted by name; the title is the serial");

	ui.invoke_query_edited("00107".into());
	assert_eq!(serials(&app), vec!["SLUS-00107"]);
	ui.invoke_query_edited("slus-0011".into());
	assert_eq!(serials(&app).len(), 10);
	ui.invoke_query_edited("".into());

	ui.invoke_filter_picked(FilterKind::State, "built".into());
	assert_eq!(
		serials(&app),
		vec!["SLUS-00100", "SLUS-00105", "SLUS-00110"]
	);
	ui.invoke_filter_picked(FilterKind::State, "built".into());
	assert_eq!(
		ui.get_visible_count(),
		20,
		"picking the filter again clears it"
	);

	ui.invoke_filter_picked(FilterKind::Group, "2".into());
	assert_eq!(ui.get_visible_count(), 3, "C3 builds");
	ui.invoke_clear_filters();
	assert_eq!(ui.get_visible_count(), 20);
	ui.invoke_filter_picked(FilterKind::Region, "NTSC-U".into());
	assert_eq!(ui.get_visible_count(), 20);
	ui.invoke_clear_filters();

	// Sort: the label cycles and the order changes (level, highest first, puts the builds up).
	let before = ui.get_sort_label().to_string();
	ui.invoke_sort_cycled();
	ui.invoke_sort_cycled();
	assert_ne!(before, ui.get_sort_label().to_string());
	assert!(ui.get_sort_label().contains("Level"));
	assert_eq!(
		&serials(&app)[..3],
		&["SLUS-00100", "SLUS-00105", "SLUS-00110"]
	);

	let states: Vec<String> = ui
		.get_state_filters()
		.iter()
		.map(|f| f.key.to_string())
		.collect();
	assert_eq!(states, vec!["imported", "built"]);
	let counts: Vec<String> = ui
		.get_state_filters()
		.iter()
		.map(|f| f.count.to_string())
		.collect();
	assert_eq!(counts, vec!["17", "3"]);
}

#[test]
fn a_filter_with_no_result_says_which_filters_apply_and_can_be_cleared() {
	let app = twenty();
	let ui = app.ui();
	ui.invoke_query_edited("nothing like this".into());
	assert_eq!(ui.get_visible_count(), 0);
	assert_eq!(ui.get_total_count(), 20);
	assert!(ui.get_filters_text().contains("nothing like this"));
	one(&app.window, "Clear filters", AccessibleRole::Button).invoke_accessible_default_action();
	app.settle();
	assert_eq!(ui.get_visible_count(), 20);
}

#[test]
fn an_empty_library_shows_the_first_run_state() {
	let app = App::new(true, false);
	let ui = app.ui();
	assert_eq!(ui.get_total_count(), 0);
	one(&app.window, "Add a disc image", AccessibleRole::Button);
	assert_eq!(
		find(&app.window, "Scan library folders").len(),
		2,
		"toolbar and first run"
	);
	// The disabled controls need a game: nothing to sort.
	assert_eq!(find(&app.window, "Sort: Name").len(), 1);
	one(&app.window, "Add a disc image", AccessibleRole::Button).invoke_accessible_default_action();
	app.settle();
	assert!(ui.get_import_open());
}

#[test]
fn the_grid_moves_with_the_arrow_keys_and_opens_the_game() {
	let app = twenty();
	let ui = app.ui();
	let w = app.window.window();
	ui.set_focus_content(ui.get_focus_content() + 1);
	app.settle();
	assert!(ui.get_columns() >= 1);
	let columns = ui.get_columns();
	assert_eq!(ui.get_cursor(), 0);
	press(w, Key::RightArrow);
	assert_eq!(ui.get_cursor(), i32::from(columns > 1));
	press(w, Key::DownArrow);
	let after = ui.get_cursor();
	assert!(after >= 1);
	press(w, Key::End);
	assert_eq!(ui.get_cursor(), 19);
	press(w, Key::Home);
	assert_eq!(ui.get_cursor(), 0);
	press_text(w, "g");
	app.settle();
	assert!(!ui.get_grid_view(), "G switches to the list");
	press(w, Key::DownArrow);
	assert_eq!(ui.get_cursor(), 1, "one row down in the list");
	press(w, Key::Return);
	app.settle();
	assert_eq!(ui.get_route(), Route::Detail);
	assert_eq!(ui.get_game().serial, "SLUS-00101");
}

#[test]
fn a_missing_image_is_marked_in_the_library() {
	let app = App::new(true, false);
	let path = app.add("SLUS_000.01", "gone.iso");
	assert!(app.ui().get_list_rows().row_data(0).expect("row").image_ok);
	std::fs::remove_file(path).expect("remove the image");
	app.ctl.refresh();
	assert!(!app.ui().get_list_rows().row_data(0).expect("row").image_ok);
	// The same image added again from another place is a relocation of the same game.
	app.add("SLUS_000.01", "moved.iso");
	assert_eq!(app.ui().get_total_count(), 1);
	assert!(app.ui().get_list_rows().row_data(0).expect("row").image_ok);
}

fn synthetic(n: u32) -> Vec<reforgeon_core::LibraryEntry> {
	(0..n)
		.map(|i| {
			entry(
				&format!("SLUS-{:05}", 10_000 + i),
				Some(&format!("Sample Game {i}")),
				"imported",
				u8::try_from(i % 10).expect("level"),
			)
		})
		.collect()
}

/// Opens the window on `n` synthetic entries; returns the number of tile elements that exist
/// and the time the first-screen models took.
fn tiles_for(n: u32) -> (usize, std::time::Duration, usize) {
	common::init();
	let window = AppWindow::new().expect("window");
	window
		.window()
		.set_size(slint::PhysicalSize::new(1280, 720));
	let backend = Arc::new(ListOnly::new(synthetic(n)));
	let started = Instant::now();
	let ctl = Controller::new(&window, backend, false);
	let took = started.elapsed();
	window.show().expect("show");
	common::settle();
	common::settle();
	let tiles = find_tiles(&window);
	let columns =
		usize::try_from(window.global::<reforgeon_app::ui::Ui>().get_columns()).expect("columns");
	drop(ctl);
	(tiles, took, columns)
}

fn find_tiles(window: &AppWindow) -> usize {
	i_slint_backend_testing::ElementHandle::query_descendants(
		&i_slint_backend_testing::ElementHandle::find_by_accessible_label(window, "Game library")
			.next()
			.expect("the grid"),
	)
	.match_accessible_role(AccessibleRole::ListItem)
	.find_all()
	.len()
}

#[test]
fn perf_the_grid_instantiates_only_the_visible_tiles() {
	let (at_10, took_10, columns) = tiles_for(10);
	let (at_1000, took_1000, columns_1000) = tiles_for(1000);
	eprintln!(
		"perf: 10 entries -> {at_10} tiles in {took_10:?}; 1000 entries -> {at_1000} tiles in {took_1000:?} ({columns_1000} columns)"
	);
	assert_eq!(at_10, 10, "every entry shows when they all fit");
	assert!(at_1000 > 0);
	// Visible rows plus one buffer row, times the columns.
	let rows_visible = 720usize.div_ceil(316);
	assert!(
		at_1000 <= (rows_visible + 1) * columns_1000.max(columns),
		"{at_1000} tiles exist for 1000 entries"
	);
	assert!(at_1000 <= 2 * at_10.max(columns_1000 * (rows_visible + 1)));
	assert!(at_1000 < 100, "far fewer than the 1000 entries");
}
