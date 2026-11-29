use std::process::ExitCode;
use std::sync::Arc;

use reforgeon_app::args;
use reforgeon_app::backend::CoreBackend;
use reforgeon_app::controller::Controller;
use reforgeon_app::ui::AppWindow;
use reforgeon_core::{Core, CoreOptions, HasErrorCode};
use slint::ComponentHandle;

fn main() -> ExitCode {
	let raw: Vec<String> = std::env::args().skip(1).collect();
	if args::is_version_request(&raw) {
		println!("{}", args::version_line());
		return ExitCode::SUCCESS;
	}
	let args = match args::parse(raw, |k| std::env::var(k).ok()) {
		Ok(a) => a,
		Err(e) => {
			eprintln!("reforgeon-app: {e}");
			return ExitCode::from(2);
		}
	};
	for warning in &args.warnings {
		eprintln!("reforgeon-app: warning: {warning}");
	}
	let core = match Core::open(CoreOptions {
		data_dir: args.data_dir.clone(),
		offline: args.offline,
	}) {
		Ok(core) => core,
		Err(e) => {
			eprintln!("reforgeon-app: {} {e}", e.code().unwrap_or("RF"));
			return ExitCode::from(1);
		}
	};
	let window = match AppWindow::new() {
		Ok(w) => w,
		Err(e) => {
			eprintln!("reforgeon-app: {e}");
			return ExitCode::from(1);
		}
	};
	let controller = Controller::new(
		&window,
		Arc::new(CoreBackend::new(core)),
		args.reduced_motion,
	);
	controller.start_timer();
	let result = window.run();
	controller.shutdown();
	match result {
		Ok(()) => ExitCode::SUCCESS,
		Err(e) => {
			eprintln!("reforgeon-app: {e}");
			ExitCode::from(1)
		}
	}
}
