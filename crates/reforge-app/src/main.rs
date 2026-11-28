use std::process::ExitCode;

use reforge_app::args;
use reforge_app::ui::AppWindow;
use reforge_core::{Core, CoreOptions, HasErrorCode};
use slint::ComponentHandle;

fn main() -> ExitCode {
	let args = match args::parse(std::env::args().skip(1), |k| std::env::var(k).ok()) {
		Ok(a) => a,
		Err(e) => {
			eprintln!("reforge-app: {e}");
			return ExitCode::from(2);
		}
	};
	let core = match Core::open(CoreOptions {
		data_dir: args.data_dir,
		offline: args.offline,
	}) {
		Ok(core) => core,
		Err(e) => {
			eprintln!("reforge-app: {} {e}", e.code().unwrap_or("RF"));
			return ExitCode::from(1);
		}
	};
	drop(core);
	match AppWindow::new().and_then(|w| w.run()) {
		Ok(()) => ExitCode::SUCCESS,
		Err(e) => {
			eprintln!("reforge-app: {e}");
			ExitCode::from(1)
		}
	}
}
