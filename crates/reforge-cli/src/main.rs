//! `reforge` command-line entry point.

// Removed when every module is used by the dispatcher (delivery 1 ends with that state).
#![expect(dead_code, reason = "modules are wired step by step in EPIC-005")]

mod app;
mod args;
mod backend;
mod commands;
mod env;
mod exit;
mod handlers;
mod render;

use std::io::IsTerminal;
use std::process::ExitCode;

use app::Streams;
use args::{Action, parse};
use backend::NotWiredBackend;
use env::{Environment, Platform};
use render::human::{SystemClock, use_color};

fn main() -> ExitCode {
	let argv: Vec<String> = std::env::args().skip(1).collect();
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

	let status = match parse(&argv) {
		Ok(Action::Version { json }) => app::version(json, &mut streams),
		Ok(Action::Help) => app::help(&mut streams),
		Ok(Action::Command(invocation)) => {
			// Resolving here, and only for commands, keeps --help and --version free of any
			// data-directory access.
			match env::resolve(
				&invocation.flags,
				&Environment::from_process(),
				Platform::current(),
			) {
				Ok(_resolved) => app::run(&invocation, &NotWiredBackend, &mut streams),
				Err(e) => app::env_failure(&e, invocation.flags.json, &mut streams),
			}
		}
		Err(e) => app::usage_failure(&argv, &e, &mut streams),
	};
	ExitCode::from(status.code())
}
