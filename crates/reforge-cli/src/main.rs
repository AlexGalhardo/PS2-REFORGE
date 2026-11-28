//! `reforge` command-line entry point.

// Removed in TASK-076, when the dispatcher uses every module.
#![cfg_attr(
	not(test),
	expect(dead_code, reason = "modules are wired by the dispatcher in TASK-076")
)]

mod args;
mod commands;
mod env;
mod render;

use std::process::ExitCode;

use args::{Action, parse};

const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
	let argv: Vec<String> = std::env::args().skip(1).collect();
	match parse(&argv) {
		Ok(Action::Version { .. }) => {
			println!("reforge {}", env!("CARGO_PKG_VERSION"));
			ExitCode::SUCCESS
		}
		Ok(Action::Help) => {
			print!("{}", commands::render_help());
			ExitCode::SUCCESS
		}
		Ok(Action::Command(invocation)) => {
			eprintln!(
				"RF-CLI-001: command not implemented yet: {}",
				invocation.command
			);
			ExitCode::from(EXIT_FAILURE)
		}
		Err(e) => {
			eprintln!("error: {} [{}]", e.message(), args::UsageError::CODE);
			eprintln!("Try 'reforge --help' for usage.");
			ExitCode::from(EXIT_USAGE)
		}
	}
}
