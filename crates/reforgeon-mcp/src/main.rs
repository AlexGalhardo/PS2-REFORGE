//! The `reforgeon-mcp` binary. This build takes no option yet (`TASK-359` adds them) and speaks the
//! protocol over standard input and output only.

use std::path::PathBuf;
use std::process::ExitCode;

use reforgeon_mcp::{ServerOptions, serve};

fn main() -> ExitCode {
	if std::env::args_os().len() > 1 {
		eprintln!("reforgeon-mcp: this build takes no option");
		return ExitCode::from(2);
	}
	let options = ServerOptions {
		data_dir: PathBuf::new(),
		offline: true,
		allow_mutating: false,
		allow_destructive: false,
	};
	let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
		.enable_time()
		.build()
	else {
		eprintln!("reforgeon-mcp: the runtime could not start");
		return ExitCode::FAILURE;
	};
	let (input, output) = rmcp::transport::io::stdio();
	match runtime.block_on(serve(options, input, output)) {
		Ok(()) => ExitCode::SUCCESS,
		Err(e) => {
			eprintln!("reforgeon-mcp: {e}");
			ExitCode::FAILURE
		}
	}
}
