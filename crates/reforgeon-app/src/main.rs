// A release build on Windows is a graphical program, so a double click opens no terminal. Debug
// builds keep the terminal. `--version` still prints when the output is redirected, and a failure
// at start-up is shown in a window (`startup.rs`), so nothing is silent.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::io;
use std::process::ExitCode;
use std::sync::Arc;

use reforgeon_app::args;
use reforgeon_app::backend::CoreBackend;
use reforgeon_app::controller::Controller;
use reforgeon_app::startup::{self, Failure};
use reforgeon_app::ui::AppWindow;
use reforgeon_core::data_dir::{self, Location};
use reforgeon_core::removed_env;
use reforgeon_core::{Core, CoreOptions};
use slint::ComponentHandle;

/// Shows why the launcher cannot start, and returns the exit code of that failure. The text of
/// the error itself is never printed: it can hold a path or an argument.
fn fail(failure: &Failure) -> ExitCode {
	let report = startup::report(failure);
	startup::announce(&report, "system");
	ExitCode::from(report.exit_code)
}

fn main() -> ExitCode {
	let raw = match args::to_text(std::env::args_os().skip(1)) {
		Ok(raw) => raw,
		Err(e) => return fail(&Failure::from_usage(&e)),
	};
	if args::is_version_request(&raw) {
		return if startup::say(&mut io::stdout(), &args::version_line()) {
			ExitCode::SUCCESS
		} else {
			ExitCode::FAILURE
		};
	}
	// A removed variable that is set stops the start here: before any folder is chosen, opened,
	// created or migrated, and before the network can be used (ADR-0019, D-134, D-052). Only
	// `--version` comes first, because it opens nothing.
	if let Err(failure) = startup::check_removed(&removed_env::is_set_in_process) {
		return fail(&failure);
	}
	let args = match args::parse(raw, |k| std::env::var(k).ok()) {
		Ok(a) => a,
		Err(e) => return fail(&Failure::from_usage(&e)),
	};
	// Only a launch that gets here migrates, and an explicit directory is never migrated (ADR-0019).
	let moved = data_dir::migrate(&Location {
		path: args.data_dir.clone(),
		explicit: args.data_dir_explicit,
	});
	let migration_notice = moved.migration.notice();
	if let Some(notice) = &migration_notice {
		startup::say(&mut io::stderr(), &format!("reforgeon-app: {notice}"));
	}
	// Held until the program ends: no other start renames a directory this one keeps using.
	let _in_use = moved.in_use;
	let core = match Core::open(CoreOptions {
		data_dir: moved.path,
		offline: args.offline,
	}) {
		Ok(core) => core,
		Err(e) => return fail(&Failure::from_core(&e)),
	};
	let Ok(window) = AppWindow::new() else {
		return fail(&Failure::Window);
	};
	let controller = Controller::new(
		&window,
		Arc::new(CoreBackend::new(core)),
		args.reduced_motion,
	);
	// The warnings and the migration notice are not visible without a terminal: one notice.
	if let Some(text) = startup::join_notice(&[], migration_notice.as_deref()) {
		startup::show_notice(&window, &text);
	}
	controller.start_timer();
	let result = window.run();
	controller.shutdown();
	match result {
		Ok(()) => ExitCode::SUCCESS,
		Err(_) => fail(&Failure::EventLoop),
	}
}
