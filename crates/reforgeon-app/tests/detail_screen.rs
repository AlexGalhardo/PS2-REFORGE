//! The game detail screen (EPIC-008 TASK-220, FR-LIB-007, FR-COMPAT-010, FR-IMPORT-008).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::fs;
use std::sync::Arc;

use common::app::App;
use common::fake_backend::ListOnly;
use common::{entry, find, one, press};
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::controller::Controller;
use reforgeon_app::ui::{AppWindow, Focus, Route, Ui};
use reforgeon_core::GameRef;
use slint::platform::Key;
use slint::{ComponentHandle, Model};

#[test]
fn one_fixture_per_level_shows_its_badge_and_the_ladder() {
	common::init();
	let names = [
		"Unknown",
		"Disc identified",
		"Executable analysed",
		"Recompiled",
		"Boots",
		"Menus work",
		"Gameplay started",
		"Gameplay stable",
		"Campaign completed",
		"Full compatibility",
	];
	for (level, name) in names.iter().enumerate() {
		let level_u8 = u8::try_from(level).expect("level");
		let window = AppWindow::new().expect("window");
		let state = if level >= 6 {
			"playable"
		} else if level >= 4 {
			"experimental"
		} else {
			"built"
		};
		let backend = Arc::new(ListOnly::new(vec![entry(
			"SLUS-00001",
			Some("Sample Game One"),
			state,
			level_u8,
		)]));
		let _ctl = Controller::new(&window, backend, false);
		window.show().expect("show");
		let ui = window.global::<Ui>();
		ui.invoke_open_game("SLUS-00001".into());
		common::settle();
		assert_eq!(ui.get_route(), Route::Detail);
		let game = ui.get_game();
		assert_eq!(game.level, i32::from(level_u8));
		assert_eq!(game.state, state, "the shared state word");
		assert!(
			!find(&window, &format!("C{level} {name}")).is_empty(),
			"badge C{level} {name}"
		);
		let ladder: Vec<_> = ui.get_ladder().iter().collect();
		assert_eq!(ladder.len(), 9, "C1 to C9");
		assert_eq!(ladder.iter().filter(|s| s.reached).count(), level);
		assert_eq!(
			ladder.iter().filter(|s| s.next).count(),
			usize::from(level < 9)
		);
		for s in ladder.iter().filter(|s| s.reached) {
			assert!(!s.source.is_empty());
		}
		if level < 9 {
			let next = ladder.iter().find(|s| s.next).expect("next step");
			assert_eq!(usize::try_from(next.level).expect("level"), level + 1);
			assert!(!next.requirement.is_empty());
		}
	}
}

#[test]
fn a_built_game_can_play_and_an_imported_one_says_why_not() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.add("SLUS_000.02", "two.iso");
	let id = reforgeon_core::GameId::new("SLUS-00002").expect("id");
	app.backend
		.core()
		.build(&GameRef::Id(id), None)
		.expect("submit")
		.wait()
		.expect("built");
	app.ctl.refresh();

	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	assert!(!app.ui().get_can_play());
	assert!(app.ui().get_play_reason().contains("successful build"));
	assert_eq!(app.ui().get_build_label(), "Build");
	assert!(app.ui().get_can_build());
	assert_eq!(
		one(&app.window, "Play", AccessibleRole::Button).accessible_enabled(),
		Some(false)
	);
	let focus = app.window.global::<Focus>();
	assert_eq!(
		focus.get_current(),
		"Build",
		"initial focus: Build when Play is disabled"
	);

	app.ui().invoke_open_game("SLUS-00002".into());
	app.settle();
	assert!(app.ui().get_can_play());
	assert_eq!(app.ui().get_play_reason(), "");
	assert_eq!(app.ui().get_build_label(), "Build again");
	let facts: Vec<(String, String)> = app
		.ui()
		.get_build_facts()
		.iter()
		.map(|f| (f.label.to_string(), f.value.to_string()))
		.collect();
	assert!(
		facts.contains(&("Outcome".into(), "succeeded".into())),
		"{facts:?}"
	);
	assert!(facts.iter().any(|(l, v)| l == "Stages ok" && v == "6 of 6"));
	assert_eq!(app.ui().get_game().state, "built");
	assert_eq!(app.ui().get_game().level, 3);
	assert_eq!(focus.get_current(), "Play", "initial focus: Play");
}

#[test]
fn the_tabs_switch_and_saves_patches_and_mods_are_empty_for_now() {
	let app = App::new(true, false);
	app.add("SLUS_000.01", "one.iso");
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	for (label, index) in [
		("Builds", 1),
		("Saves", 2),
		("Patches", 3),
		("Mods", 4),
		("Reports", 5),
		("Overview", 0),
	] {
		one(&app.window, label, AccessibleRole::Tab).invoke_accessible_default_action();
		app.settle();
		assert_eq!(app.ui().get_detail_tab(), index, "{label}");
		assert_eq!(
			one(&app.window, label, AccessibleRole::Tab).accessible_item_selected(),
			Some(true)
		);
	}
}

#[test]
fn removing_asks_first_and_leaves_the_image_untouched() {
	let app = App::new(true, false);
	let image = app.add("SLUS_000.01", "one.iso");
	let bytes = fs::read(&image).expect("bytes");
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	let focus = app.window.global::<Focus>();
	let w = app.window.window();

	one(&app.window, "Remove", AccessibleRole::Button).invoke_accessible_default_action();
	app.settle();
	assert!(app.ui().get_remove_open());
	assert_eq!(
		focus.get_current(),
		"Cancel",
		"a destructive action starts on Cancel"
	);
	// Tab stays inside the dialog.
	for _ in 0..3 {
		press(w, Key::Tab);
		let now = focus.get_current().to_string();
		assert!(now == "Cancel" || now == "Remove", "left the dialog: {now}");
	}
	press(w, Key::Escape);
	app.settle();
	assert!(!app.ui().get_remove_open());
	assert_eq!(
		app.ui().get_total_count(),
		1,
		"cancelled: nothing was removed"
	);

	app.ui().invoke_remove_requested();
	app.settle();
	app.ui().invoke_remove_confirmed();
	app.settle();
	assert_eq!(app.ui().get_total_count(), 0);
	assert_eq!(app.ui().get_route(), Route::Library);
	assert_eq!(fs::read(&image).expect("the image is still there"), bytes);
}

#[test]
fn a_missing_image_is_explained_and_can_be_added_again() {
	let app = App::new(true, false);
	let image = app.add("SLUS_000.01", "one.iso");
	fs::remove_file(&image).expect("remove");
	app.ctl.refresh();
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	assert!(app.ui().get_image_problem().contains("cannot be found"));
	assert!(!app.ui().get_can_build());
	assert!(!app.ui().get_can_play());
	assert!(app.ui().get_play_reason().contains("add it again"));
	one(&app.window, "Add the image again", AccessibleRole::Button)
		.invoke_accessible_default_action();
	app.settle();
	assert!(app.ui().get_import_open());
	assert_eq!(
		app.ui().get_import_path().to_string(),
		image.display().to_string()
	);
	assert!(app.ui().get_import_message().contains("SLUS-00001"));
}
