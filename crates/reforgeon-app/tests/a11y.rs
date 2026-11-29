//! Cross-screen accessibility and reflow checks (EPIC-008 TASK-225, AC-10).
//!
//! What the testing backend cannot query is not claimed here: the drawn focus ring, real layout
//! pixels, and the operating-system reduced-motion setting. Those are covered by the manual
//! screenshots (TASK-226) and listed in the hand-off.

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::collections::BTreeSet;

use common::app::App;
use common::press;
use i_slint_backend_testing::{AccessibleRole, ElementQuery};
use reforgeon_app::ui::{Focus, Motion, Palette, Route, ThemeMode};
use slint::ComponentHandle;
use slint::platform::Key;

const STOPS: usize = 150;

/// The focus owners visited by pressing Tab until the sequence comes round again.
fn tab_walk(app: &App) -> Vec<String> {
	let focus = app.window.global::<Focus>();
	let mut seen: Vec<String> = Vec::new();
	for _ in 0..STOPS {
		press(app.window.window(), Key::Tab);
		app.settle();
		let now = focus.get_current().to_string();
		if seen.first() == Some(&now) && seen.len() > 1 {
			return seen;
		}
		seen.push(now);
	}
	seen
}

fn labels_of(app: &App, role: AccessibleRole) -> BTreeSet<String> {
	ElementQuery::from_root(&app.window)
		.match_descendants()
		.match_accessible_role(role)
		.find_all()
		.iter()
		.map(|e| e.accessible_label().unwrap_or_default().to_string())
		.collect()
}

fn populated() -> App {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.add("SLUS_000.02", "two.iso");
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	app.ui().invoke_analyze_game();
	app.wait("the analysis", |a| {
		a.ui().get_has_job() && a.ui().get_job().terminal
	});
	app.ui().invoke_navigate(Route::Library);
	app.settle();
	app
}

fn go(app: &App, route: Route) {
	app.ui().invoke_navigate(route);
	if route == Route::Detail {
		app.ui().invoke_open_game("SLUS-00001".into());
	}
	app.settle();
}

#[test]
fn every_screen_has_a_focus_order_without_traps_and_every_stop_is_named() {
	let app = populated();
	let screens: [(&str, Route, &str); 5] = [
		("library", Route::Library, "Game library"),
		("detail", Route::Detail, "Build"),
		("jobs", Route::Jobs, "Jobs of this session"),
		("engine", Route::Engine, "Allow toolchain download"),
		("settings", Route::Settings, "Settings"),
	];
	for (name, route, initial) in screens {
		go(&app, route);
		let focus = app.window.global::<Focus>().get_current().to_string();
		assert_eq!(focus, initial, "{name}: initial focus");
		let walk = tab_walk(&app);
		assert!(walk.len() >= 3, "{name}: {walk:?}");
		assert!(
			walk.iter().all(|l| !l.trim().is_empty()),
			"{name}: an unnamed focus stop in {walk:?}"
		);
		assert!(
			walk.len() < STOPS,
			"{name}: focus never comes round (a trap?) {walk:?}"
		);
		let unique: BTreeSet<_> = walk.iter().collect();
		assert!(unique.len() >= 3, "{name}: {walk:?}");
		for role in [
			AccessibleRole::Button,
			AccessibleRole::Switch,
			AccessibleRole::Tab,
			AccessibleRole::TextInput,
		] {
			let labels = labels_of(&app, role);
			assert!(
				labels.iter().all(|l| !l.trim().is_empty()),
				"{name}: an unlabelled {role:?}"
			);
		}
	}
}

#[test]
fn the_layers_keep_focus_inside_and_escape_never_traps() {
	let app = populated();
	let focus = app.window.global::<Focus>();
	let w = app.window.window();

	// Import dialog.
	app.ui().invoke_add_disc();
	app.settle();
	let inside: BTreeSet<&str> = [
		"Path to the disc image",
		"Choose a disc",
		"Check",
		"Add to library",
		"Cancel",
	]
	.into_iter()
	.collect();
	for _ in 0..8 {
		press(w, Key::Tab);
		app.settle();
		let now = focus.get_current().to_string();
		assert!(
			inside.contains(now.as_str()),
			"left the import dialog: {now}"
		);
	}
	press(w, Key::Escape);
	app.settle();
	assert!(!app.ui().get_import_open());

	// Remove dialog.
	go(&app, Route::Detail);
	app.ui().invoke_remove_requested();
	app.settle();
	for _ in 0..6 {
		press(w, Key::Tab);
		app.settle();
		let now = focus.get_current().to_string();
		assert!(
			now == "Remove" || now == "Cancel",
			"left the remove dialog: {now}"
		);
	}
	press(w, Key::Escape);
	app.settle();
	assert!(!app.ui().get_remove_open());
	assert_eq!(app.ui().get_total_count(), 2);

	// Close dialog.
	app.ui().set_close_open(true);
	app.settle();
	for _ in 0..6 {
		press(w, Key::Tab);
		app.settle();
		let now = focus.get_current().to_string();
		assert!(
			now == "Cancel jobs and close" || now == "Stay open",
			"left the close dialog: {now}"
		);
	}
	press(w, Key::Escape);
	app.settle();
	assert!(!app.ui().get_close_open());
	assert!(w.is_visible());
}

#[test]
fn level_and_job_states_are_never_colour_only() {
	let app = populated();
	// A level badge carries its glyph, code and name in its accessible name.
	go(&app, Route::Detail);
	let names: Vec<String> = labels_of(&app, AccessibleRole::Text).into_iter().collect();
	assert!(
		names
			.iter()
			.any(|n| n.starts_with("C2 ") && n.contains("Executable analysed")),
		"{names:?}"
	);
	// The state tag is the shared state word.
	assert!(names.iter().any(|n| n == "Imported"), "{names:?}");
	// A job row names its state in words; its glyph is only an extra cue.
	go(&app, Route::Jobs);
	let rows = labels_of(&app, AccessibleRole::ListItem);
	assert!(
		rows.iter()
			.any(|n| n.contains("analyze SLUS-00001 (succeeded)")),
		"{rows:?}"
	);
	// Game rows and tiles name their state.
	go(&app, Route::Library);
	let rows = labels_of(&app, AccessibleRole::ListItem);
	assert!(rows.iter().any(|n| n.ends_with(", Imported")), "{rows:?}");
}

#[test]
fn reduced_motion_sets_every_duration_to_zero() {
	let calm = App::new(true, true);
	let motion = calm.window.global::<Motion>();
	assert!(motion.get_reduced());
	for d in [
		motion.get_duration_instant(),
		motion.get_duration_fast(),
		motion.get_duration_base(),
		motion.get_duration_slow(),
	] {
		assert_eq!(d, 0);
	}
	assert!((motion.get_focus_scale() - 1.0).abs() < f32::EPSILON);

	let normal = App::new(true, false);
	let motion = normal.window.global::<Motion>();
	assert!(!motion.get_reduced());
	assert_eq!(motion.get_duration_fast(), 100);
	assert_eq!(motion.get_duration_base(), 160);
	assert_eq!(motion.get_duration_slow(), 240);
}

#[test]
fn the_high_contrast_mode_has_a_ring_that_differs_from_its_gap() {
	let app = App::new(true, false);
	let palette = app.window.global::<Palette>();
	palette.set_mode(ThemeMode::HighContrast);
	assert_ne!(palette.get_focus_ring(), palette.get_focus_offset());
	assert_ne!(palette.get_focus_ring(), palette.get_bg_base());
	assert_eq!(palette.get_bg_base(), slint::Color::from_rgb_u8(0, 0, 0));
}

#[test]
fn the_grid_reflows_between_wide_and_narrow_windows() {
	let app = populated();
	let ui = app.ui();
	app.window
		.window()
		.set_size(slint::PhysicalSize::new(1920, 1080));
	app.settle();
	let wide = ui.get_columns();
	app.window
		.window()
		.set_size(slint::PhysicalSize::new(1280, 720));
	app.settle();
	let desktop = ui.get_columns();
	app.window
		.window()
		.set_size(slint::PhysicalSize::new(860, 720));
	app.settle();
	let narrow = ui.get_columns();
	assert!(
		wide >= desktop && desktop > narrow,
		"{wide} {desktop} {narrow}"
	);
	assert!(
		desktop >= 3,
		"at 1280 by 720 the grid has {desktop} columns"
	);
	assert!(narrow >= 1);
}
