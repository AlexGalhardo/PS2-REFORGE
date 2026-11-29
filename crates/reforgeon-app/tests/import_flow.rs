//! Import by path through the real core (EPIC-008 TASK-219, FR-IMPORT-001 path part).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::fs;

use common::app::{App, iso_bytes};
use common::one;
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::ui::ImportPhase;
use slint::Model;

fn open_dialog(app: &App, path: &str) {
	app.ui().invoke_add_disc();
	app.settle();
	app.ui().set_import_path(path.into());
}

fn check(app: &App, path: &str) {
	app.ui().invoke_import_check(path.into());
	app.wait("the check to end", |a| {
		!matches!(
			a.ui().get_import_phase(),
			ImportPhase::Checking | ImportPhase::Idle
		)
	});
}

fn add(app: &App) {
	app.ui().invoke_import_add();
	app.wait("the add to end", |a| {
		!matches!(a.ui().get_import_phase(), ImportPhase::Adding)
	});
}

#[test]
fn a_synthetic_image_is_checked_added_and_left_untouched() {
	let app = App::new(true, false);
	let image = app.dir.path().join("my game \u{e9}.iso");
	fs::write(&image, iso_bytes("SLUS_000.07")).expect("image");
	let before = (
		fs::read(&image).expect("bytes"),
		fs::metadata(&image)
			.expect("meta")
			.modified()
			.expect("mtime"),
	);

	open_dialog(&app, "");
	let check_button = one(&app.window, "Check", AccessibleRole::Button);
	assert_eq!(
		check_button.accessible_enabled(),
		Some(false),
		"an empty path"
	);
	let add_button = one(&app.window, "Add to library", AccessibleRole::Button);
	assert_eq!(
		add_button.accessible_enabled(),
		Some(false),
		"not checked yet"
	);

	// A pasted path often carries quotes and spaces.
	let pasted = format!("  \"{}\"  ", image.display());
	app.ui().set_import_path(pasted.as_str().into());
	app.settle();
	assert_eq!(check_button.accessible_enabled(), Some(true));
	check(&app, &pasted);
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Ready);
	let facts: Vec<(String, String)> = app
		.ui()
		.get_import_facts()
		.iter()
		.map(|f| (f.label.to_string(), f.value.to_string()))
		.collect();
	assert!(
		facts.contains(&("Serial".into(), "SLUS-00007".into())),
		"{facts:?}"
	);
	assert!(facts.iter().any(|(l, v)| l == "Format" && v == "iso"));
	assert_eq!(add_button.accessible_enabled(), Some(true));
	assert_eq!(app.ui().get_total_count(), 0, "checking adds nothing");

	add(&app);
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Done);
	assert!(app.ui().get_import_message().contains("SLUS-00007"));
	assert_eq!(app.ui().get_total_count(), 1);
	let row = app.ui().get_list_rows().row_data(0).expect("row");
	assert_eq!(row.state, "imported");
	assert_eq!(row.serial, "SLUS-00007");

	app.ui().invoke_import_cancel();
	app.settle();
	assert!(!app.ui().get_import_open());

	let after = (
		fs::read(&image).expect("bytes"),
		fs::metadata(&image)
			.expect("meta")
			.modified()
			.expect("mtime"),
	);
	assert_eq!(
		before, after,
		"the image bytes and modification time are unchanged"
	);
}

#[test]
fn the_same_image_again_is_reported_and_a_moved_one_is_relocated() {
	let app = App::new(true, false);
	let image = app.add("SLUS_000.08", "first.iso");
	open_dialog(&app, &image.display().to_string());
	check(&app, &image.display().to_string());
	add(&app);
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Error);
	assert_eq!(app.ui().get_import_code(), "RF-LIB-002", "already present");
	assert_eq!(app.ui().get_total_count(), 1);

	// The same bytes at another path: the same game, a new image path.
	let moved = app.dir.path().join("moved.iso");
	fs::copy(&image, &moved).expect("copy");
	fs::remove_file(&image).expect("remove the old path");
	app.ui()
		.set_import_path(moved.display().to_string().as_str().into());
	check(&app, &moved.display().to_string());
	add(&app);
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Done);
	assert!(app.ui().get_import_message().contains("path was updated"));
	assert_eq!(app.ui().get_total_count(), 1);
	assert!(app.ui().get_list_rows().row_data(0).expect("row").image_ok);
}

#[test]
fn a_path_changed_after_the_check_is_checked_again_before_it_is_added() {
	let app = App::new(true, false);
	let first = app.image("SLUS_000.11", "first.iso");
	let second = app.image("SLUS_000.12", "second.iso");
	open_dialog(&app, &first.display().to_string());
	check(&app, &first.display().to_string());
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Ready);

	app.ui()
		.set_import_path(second.display().to_string().as_str().into());
	app.settle();
	app.ui().invoke_import_add();
	app.wait("the new check to end", |a| {
		!matches!(
			a.ui().get_import_phase(),
			ImportPhase::Checking | ImportPhase::Idle
		)
	});
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Ready);
	assert_eq!(app.ui().get_total_count(), 0, "nothing was added unchecked");
	let facts: Vec<(String, String)> = app
		.ui()
		.get_import_facts()
		.iter()
		.map(|f| (f.label.to_string(), f.value.to_string()))
		.collect();
	assert!(
		facts.contains(&("Serial".into(), "SLUS-00012".into())),
		"{facts:?}"
	);

	add(&app);
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Done);
	assert_eq!(app.ui().get_total_count(), 1);
	let row = app.ui().get_list_rows().row_data(0).expect("row");
	assert_eq!(row.serial, "SLUS-00012");
}

#[test]
fn a_bad_image_shows_its_registered_code_and_message() {
	let app = App::new(true, false);
	let junk = app.dir.path().join("junk.iso");
	fs::write(&junk, b"this is not a disc image").expect("junk");
	open_dialog(&app, &junk.display().to_string());
	check(&app, &junk.display().to_string());
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Error);
	assert!(app.ui().get_import_code().starts_with("RF-DISC-"));
	assert!(!app.ui().get_import_message().is_empty());
	let add_button = one(&app.window, "Add to library", AccessibleRole::Button);
	assert_eq!(add_button.accessible_enabled(), Some(false));

	let missing = app.dir.path().join("does not exist.iso");
	app.ui()
		.set_import_path(missing.display().to_string().as_str().into());
	check(&app, &missing.display().to_string());
	assert_eq!(app.ui().get_import_phase(), ImportPhase::Error);
	assert!(app.ui().get_import_code().starts_with("RF-"));
	assert_eq!(app.ui().get_total_count(), 0);
}

#[test]
fn closing_the_dialog_returns_the_focus_to_the_add_disc_button() {
	let app = App::new(true, false);
	open_dialog(&app, "");
	app.settle();
	app.ui().invoke_import_cancel();
	app.settle();
	assert!(!app.ui().get_import_open());
	let focus = slint::ComponentHandle::global::<reforgeon_app::ui::Focus>(&app.window);
	assert_eq!(focus.get_current(), "Add disc");
}
