//! The whole flow through the real tree, the real `Core` and the fake engine, headless:
//! import, analyse, build, run, settings (EPIC-008 TASK-226, AC-8).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::fs;

use common::app::{App, iso_bytes};
use common::{find, one};
use i_slint_backend_testing::AccessibleRole;
use reforgeon_app::ui::{ImportPhase, Route};
use slint::Model;

#[test]
fn import_analyse_build_run_and_change_a_setting_without_touching_the_image() {
	let app = App::new(true, false);
	let image = app.dir.path().join("sample game one.iso");
	fs::write(&image, iso_bytes("SLUS_000.01")).expect("image");
	let bytes = fs::read(&image).expect("bytes");
	let modified = fs::metadata(&image)
		.expect("meta")
		.modified()
		.expect("mtime");

	// Import by path.
	one(&app.window, "Add a disc image", AccessibleRole::Button).invoke_accessible_default_action();
	app.settle();
	let path = image.display().to_string();
	app.ui().set_import_path(path.as_str().into());
	app.ui().invoke_import_check(path.as_str().into());
	app.wait("the check", |a| {
		a.ui().get_import_phase() == ImportPhase::Ready
	});
	app.ui().invoke_import_add();
	app.wait("the add", |a| {
		a.ui().get_import_phase() == ImportPhase::Done
	});
	app.ui().invoke_import_cancel();
	app.settle();
	assert_eq!(app.ui().get_total_count(), 1);
	let row = app.ui().get_list_rows().row_data(0).expect("row");
	assert_eq!((row.state.as_str(), row.level), ("imported", 1));

	// Open, analyse.
	app.ui().invoke_open_game(row.id);
	app.settle();
	assert_eq!(app.ui().get_route(), Route::Detail);
	app.ui().invoke_analyze_game();
	app.wait("the analysis", |a| a.ui().get_job().terminal);
	assert_eq!(app.ui().get_job().state, "succeeded");
	assert_eq!(app.ui().get_game().level, 2);

	// Build with live stages, then built.
	app.ui().invoke_build_game();
	app.wait("the build", |a| a.ui().get_game().state == "built");
	app.wait("the job record", |a| a.ui().get_job().terminal);
	assert_eq!(app.ui().get_job().state, "succeeded");
	assert_eq!(app.ui().get_game().level, 3);

	// Run and stop it by letting the fake game exit.
	app.ui().invoke_play_game();
	app.wait("the run", |a| {
		a.ui().get_job().kind == "run" && a.ui().get_job().terminal
	});
	assert_eq!(app.ui().get_job().state, "succeeded");
	assert_eq!(app.ui().get_game().state, "built");
	assert_eq!(app.ui().get_running_jobs(), 0);

	// Settings: change, see the source, reset.
	app.ui().invoke_navigate(Route::Settings);
	app.ui().invoke_setting_text("run.scale".into(), "2".into());
	let scale = app
		.ui()
		.get_settings()
		.iter()
		.find(|r| r.key == "run.scale")
		.expect("run.scale");
	assert_eq!(
		(scale.value.as_str(), scale.source.as_str()),
		("2", "global")
	);
	app.ui().invoke_setting_reset("run.scale".into());

	// The jobs page kept the whole session.
	app.ui().invoke_navigate(Route::Jobs);
	app.settle();
	assert_eq!(
		app.ui().get_jobs().row_count(),
		5,
		"check, add, analyse, build, run"
	);
	assert!(!find(&app.window, "build SLUS-00001 (succeeded)").is_empty());

	// The image was never written.
	assert_eq!(fs::read(&image).expect("bytes"), bytes);
	assert_eq!(
		fs::metadata(&image)
			.expect("meta")
			.modified()
			.expect("mtime"),
		modified
	);
}
