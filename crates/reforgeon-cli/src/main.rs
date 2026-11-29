//! `reforgeon` command-line entry point.

use std::io::IsTerminal;
use std::process::ExitCode;

use reforgeon_cli::app::{self, Streams};
use reforgeon_cli::args::{Action, UsageError, parse};
use reforgeon_cli::backend::BackendError;
use reforgeon_cli::core_backend::CoreBackend;
use reforgeon_cli::env::{self, Environment, Platform};
use reforgeon_cli::render::human::{SystemClock, use_color};
use reforgeon_core::data_dir::{self, Location};

fn main() -> ExitCode {
	let raw: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
	// `args()` would panic on a non-Unicode argument; a lossy copy is still enough to see `--json`.
	let converted: Result<Vec<String>, _> = raw
		.iter()
		.map(|a| a.to_str().map(str::to_owned).ok_or(()))
		.collect();
	let argv = converted.clone().unwrap_or_else(|()| {
		raw.iter()
			.map(|a| a.to_string_lossy().into_owned())
			.collect()
	});
	let mut out = std::io::stdout().lock();
	let mut err = std::io::stderr().lock();
	let no_color = std::env::var("NO_COLOR").ok();
	let clock = SystemClock::start();
	let mut streams = Streams {
		out_color: use_color(no_color.as_deref(), out.is_terminal()),
		err_color: use_color(no_color.as_deref(), err.is_terminal()),
		terminal: err.is_terminal(),
		out: &mut out,
		err: &mut err,
		clock: &clock,
	};

	let parsed = if converted.is_ok() {
		parse(&argv)
	} else {
		Err(UsageError::non_unicode_argument())
	};
	let status = match parsed {
		Ok(Action::Version { json }) => app::version(json, &mut streams),
		Ok(Action::Help { json }) => app::help(json, &mut streams),
		Ok(Action::Command(invocation)) => {
			// Resolving and opening here, and only for commands, keeps --help and --version free
			// of any data-directory access.
			let environment = Environment::from_process();
			let resolution = env::resolve(&invocation.flags, &environment, Platform::current());
			// A deprecated variable name was read (ADR-0019); stdout stays machine-readable.
			for warning in environment.take_warnings() {
				let _ = writeln!(streams.err, "reforgeon: warning: {warning}");
			}
			match resolution {
				Ok(mut resolved) => {
					// Only a command gets here, and an explicit directory is never migrated
					// (ADR-0019). Stdout stays machine-readable: the notice goes to stderr.
					let moved = data_dir::migrate(&Location {
						path: resolved.data_dir.clone(),
						explicit: resolved.data_dir_explicit,
						warnings: Vec::new(),
					});
					resolved.data_dir = moved.path;
					// Held until the command ends: no other start renames a directory it keeps using.
					let _in_use = moved.in_use;
					if let Some(notice) = moved.migration.notice() {
						let _ = writeln!(streams.err, "reforgeon: {notice}");
					}
					match open_backend(&invocation.command, resolved) {
						Ok(backend) => app::run(&invocation, &backend, &mut streams),
						Err(e) => app::backend_failure(&e, invocation.flags.json, &mut streams),
					}
				}
				Err(e) => app::env_failure(&e, invocation.flags.json, &mut streams),
			}
		}
		Err(e) => app::usage_failure(&argv, &e, &mut streams),
	};
	ExitCode::from(status.code())
}

/// `doctor` alone may open an unwritable data directory, to report it; every other command
/// needs a writable one.
fn open_backend(command: &str, resolved: env::Resolved) -> Result<CoreBackend, BackendError> {
	if command == "doctor" {
		CoreBackend::open_for_doctor(resolved.data_dir, resolved.offline)
	} else {
		CoreBackend::open(resolved.data_dir, resolved.offline)
	}
}
