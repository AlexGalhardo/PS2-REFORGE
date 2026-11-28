//! Play and Stop, and the refusal of a missing or changed image (EPIC-008 TASK-222,
//! FR-RUN-003, FR-RUN-006).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design"
)]

mod common;

use std::fs;
use std::sync::atomic::Ordering;

use common::app::App;
use common::fake_engine::RunScript;
use common::one;
use i_slint_backend_testing::AccessibleRole;

fn built_game() -> (App, std::path::PathBuf) {
	let app = App::new(true, false);
	let image = app.add("SLUS_000.01", "one.iso");
	app.ui().invoke_open_game("SLUS-00001".into());
	app.settle();
	app.ui().invoke_build_game();
	app.wait("the build", |a| {
		a.ui().get_game().state == "built" && a.ui().get_running_jobs() == 0
	});
	(app, image)
}

#[test]
fn play_runs_then_returns_to_the_previous_state_with_the_exit_status() {
	let (app, _) = built_game();
	app.engine.set_run(RunScript::Gate);
	one(&app.window, "Play", AccessibleRole::Button).invoke_accessible_default_action();
	app.engine.wait_in_operation();
	app.wait("the run to start", |a| a.ui().get_running_jobs() == 1);
	assert_eq!(app.ui().get_job().kind, "run");
	assert!(app.ui().get_can_stop());
	assert!(!app.ui().get_can_play(), "busy while it runs");
	assert_eq!(app.engine.runs_started.load(Ordering::SeqCst), 1);

	app.engine.open_gate();
	app.wait("the run to end", |a| a.ui().get_running_jobs() == 0);
	assert_eq!(app.ui().get_job().state, "succeeded");
	assert_eq!(
		app.ui().get_game().state,
		"built",
		"back to the state before the run"
	);
	assert!(!app.ui().get_can_stop());
	assert!(app.ui().get_can_play());
	assert!(
		app.ui().get_notice_title().contains("closed"),
		"the exit result is shown"
	);
	assert!(app.ui().get_notice_message().contains("Exit status 0"));
}

#[test]
fn stop_ends_a_running_game_through_the_core() {
	let (app, _) = built_game();
	app.engine.set_run(RunScript::WaitForCancel);
	app.ui().invoke_play_game();
	app.engine.wait_in_operation();
	app.wait("the run to start", |a| a.ui().get_can_stop());
	one(&app.window, "Stop", AccessibleRole::Button).invoke_accessible_default_action();
	app.wait("the run to end", |a| a.ui().get_running_jobs() == 0);
	assert_eq!(app.ui().get_job().state, "cancelled");
	assert_eq!(app.ui().get_game().state, "built");
	assert!(!app.ui().get_can_stop());
}

#[test]
fn a_game_that_exits_abnormally_shows_its_registered_code() {
	let (app, _) = built_game();
	app.engine.set_run(RunScript::Fail);
	app.ui().invoke_play_game();
	app.wait("the run to fail", |a| a.ui().get_job().state == "failed");
	assert_eq!(app.ui().get_job_error_code(), "RF-ENGINE-006");
	assert!(app.ui().get_detail_error().contains("RF-ENGINE-006"));
	assert_eq!(app.ui().get_game().state, "built");
}

#[test]
fn a_changed_image_starts_no_process_and_shows_its_code() {
	let (app, image) = built_game();
	let before = app.engine.runs_started.load(Ordering::SeqCst);
	let mut bytes = fs::read(&image).expect("bytes");
	let at = bytes.len() / 2;
	bytes[at] ^= 0xff;
	fs::write(&image, bytes).expect("alter the image");
	app.ui().invoke_play_game();
	app.wait("the refusal", |a| a.ui().get_job().state == "failed");
	assert_eq!(app.ui().get_job_error_code(), "RF-LIB-007");
	assert!(app.ui().get_detail_error().contains("RF-LIB-007"));
	assert!(app.ui().get_image_problem().contains("changed"));
	assert_eq!(
		app.engine.runs_started.load(Ordering::SeqCst),
		before,
		"no process started"
	);
	one(&app.window, "Add the image again", AccessibleRole::Button);
}

#[test]
fn a_moved_image_starts_no_process_and_shows_a_registered_code() {
	let (app, image) = built_game();
	let before = app.engine.runs_started.load(Ordering::SeqCst);
	fs::remove_file(&image).expect("move the image away");
	app.ctl.refresh();
	app.settle();
	assert!(!app.ui().get_can_play(), "Play is disabled with a reason");
	assert!(app.ui().get_play_reason().contains("add it again"));
	// Even if the action is invoked, the core refuses.
	app.ui().invoke_play_game();
	app.wait("the refusal", |a| !a.ui().get_detail_error().is_empty());
	assert!(
		app.ui().get_detail_error().starts_with("RF-"),
		"{}",
		app.ui().get_detail_error()
	);
	assert_eq!(app.engine.runs_started.load(Ordering::SeqCst), before);
	one(&app.window, "Add the image again", AccessibleRole::Button);
}
