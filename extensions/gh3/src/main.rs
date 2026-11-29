//! Command line of the extension; the work is in [`reforgeon_gh3::cli`].

use std::ffi::OsString;
use std::sync::atomic::AtomicBool;

fn main() {
	let args: Vec<OsString> = std::env::args_os().skip(1).collect();
	// Without a signal handler (std has none that is stable), nothing sets this flag.
	let cancel = AtomicBool::new(false);
	let code = reforgeon_gh3::cli::run(
		&args,
		&|name| std::env::var(name).ok(),
		&mut std::io::stdout().lock(),
		&mut std::io::stderr().lock(),
		&cancel,
	);
	std::process::exit(code);
}
