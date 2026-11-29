//! Reads the ranges of one checkpoint from a running PINE endpoint and writes
//! them as an `RFSNAP2` snapshot file (epic 015 `TASK-282`, decision D-11).
//!
//! ```text
//! cargo run -p reforgeon-oracle --example pine_snapshot -- \
//!     <checkpoints.toml> <checkpoint> <out.snap> \
//!     [--tcp 127.0.0.1:PORT | --socket PATH] [--timeout-ms N]
//! ```
//!
//! The endpoint is the default slot of the reference emulator unless one is
//! given. Developer tooling: it is never shipped, and the emulator is started
//! by its owner on their own machine, never by this program.
//!
//! # What it does and does not do
//!
//! - **Read only.** The only calls it makes to the emulator are
//!   [`PineClient::connect`] and [`PineClient::read_block`], and the client has
//!   no write or state opcode at all. A test lists the calls of this file.
//! - **Loopback only.** `--tcp` takes an IP address and a port and refuses
//!   anything that is not loopback; only `127.0.0.1` is supported, because
//!   that is the one address the client connects to. A name such as
//!   `localhost` is refused: it would have to be resolved first. `--socket`
//!   names a local socket file and is not network.
//! - **Never replaces a file.** The output must not exist. It is checked
//!   before the emulator is contacted and again when the file is created, and
//!   the file is created only after every range was read, so a failed run
//!   leaves nothing behind.
//! - **Bounded.** The checkpoint file is read through a 1 MiB cap, the ranges
//!   follow the caps of [`CheckpointFile`], and every read has the timeout of
//!   `--timeout-ms` (default 5000, 1 to 600000).
//! - **Metadata only.** It prints one line with the checkpoint name and the
//!   counts of ranges and bytes. Errors are fixed texts: no path, no byte
//!   value, no part of an input.
//!
//! Exit codes: 0 done, 1 the run failed, 2 the arguments are wrong.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use reforgeon_oracle::checkpoint::MAX_FILE_BYTES;
use reforgeon_oracle::snapshot::encode_snapshot;
use reforgeon_oracle::{
	CheckpointFile, Endpoint, PineClient, Platform, Timeouts, default_endpoint,
};

const USAGE: &str = "usage: pine_snapshot <checkpoints.toml> <checkpoint> <out.snap> [--tcp 127.0.0.1:PORT | --socket PATH] [--timeout-ms N]";
const DEFAULT_TIMEOUT_MS: u64 = 5_000;
const MAX_TIMEOUT_MS: u64 = 600_000;

/// What the command line asked for.
#[derive(Debug)]
pub struct Options {
	/// The checkpoint file.
	pub checkpoint_file: PathBuf,
	/// The checkpoint to read.
	pub checkpoint: String,
	/// The snapshot file to create.
	pub output: PathBuf,
	/// The endpoint given on the command line; `None` means the default slot.
	pub endpoint: Option<Endpoint>,
	/// Connect, read and write timeout, and the limit of one exchange.
	pub timeout: Duration,
}

/// Reads an `--tcp` value: a loopback IP address and a port.
fn parse_tcp(text: &str) -> Result<Endpoint, String> {
	let addr: SocketAddr = text
		.parse()
		.map_err(|_| "the endpoint is not an address and a port, like 127.0.0.1:28011")?;
	if !addr.ip().is_loopback() {
		return Err("the endpoint is not a loopback address: only this machine is accepted".into());
	}
	if addr.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) {
		return Err("only the loopback address 127.0.0.1 is supported".into());
	}
	Ok(Endpoint::Tcp { port: addr.port() })
}

/// Reads the arguments (without the program name).
///
/// # Errors
///
/// A fixed text that names the rule that was broken.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
	let mut positional: Vec<&String> = Vec::new();
	let mut endpoint: Option<Endpoint> = None;
	let mut timeout_ms: Option<u64> = None;
	let mut rest = args.iter();
	while let Some(arg) = rest.next() {
		match arg.as_str() {
			"--tcp" | "--socket" => {
				let value = rest.next().ok_or("an endpoint flag needs a value")?;
				if endpoint.is_some() {
					return Err("give one endpoint at most".into());
				}
				endpoint = Some(if arg == "--tcp" {
					parse_tcp(value)?
				} else {
					Endpoint::Unix {
						path: PathBuf::from(value),
					}
				});
			}
			"--timeout-ms" => {
				let value = rest.next().ok_or("--timeout-ms needs a value")?;
				if timeout_ms.is_some() {
					return Err("--timeout-ms is given twice".into());
				}
				let ms: u64 = value
					.parse()
					.map_err(|_| "--timeout-ms is not a whole number")?;
				if !(1..=MAX_TIMEOUT_MS).contains(&ms) {
					return Err("--timeout-ms is outside 1 to 600000".into());
				}
				timeout_ms = Some(ms);
			}
			flag if flag.starts_with('-') => return Err("unknown option".into()),
			_ => positional.push(arg),
		}
	}
	let [checkpoint_file, checkpoint, output] = positional.as_slice() else {
		return Err("three arguments are needed: checkpoint file, checkpoint, output".into());
	};
	Ok(Options {
		checkpoint_file: PathBuf::from(checkpoint_file),
		checkpoint: (*checkpoint).clone(),
		output: PathBuf::from(output),
		endpoint,
		timeout: Duration::from_millis(timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS)),
	})
}

/// The endpoint to connect to: the one given, else the default slot of the
/// reference emulator on `platform`. A pure function over an injected
/// environment; it connects to nothing.
#[must_use]
pub fn resolve_endpoint(
	options: &Options,
	env: &dyn Fn(&str) -> Option<String>,
	platform: Platform,
) -> Endpoint {
	options
		.endpoint
		.clone()
		.unwrap_or_else(|| default_endpoint(env, platform))
}

const OUTPUT_EXISTS: &str = "the output file already exists";

fn read_checkpoints(options: &Options) -> Result<CheckpointFile, String> {
	let file = std::fs::File::open(&options.checkpoint_file)
		.map_err(|_| "the checkpoint file cannot be opened")?;
	let mut text = String::new();
	file.take(MAX_FILE_BYTES as u64 + 1)
		.read_to_string(&mut text)
		.map_err(|_| "the checkpoint file cannot be read as text")?;
	if text.len() > MAX_FILE_BYTES {
		return Err("the checkpoint file is too large".into());
	}
	CheckpointFile::from_toml(&text).map_err(|e| e.to_string())
}

/// Does the work and returns the line to print.
fn execute(options: &Options) -> Result<String, String> {
	if options.output.symlink_metadata().is_ok() {
		return Err(OUTPUT_EXISTS.into());
	}
	let file = read_checkpoints(options)?;
	let checkpoint = file
		.checkpoints
		.iter()
		.find(|c| c.name == options.checkpoint)
		.ok_or("the checkpoint is not in the checkpoint file")?;
	let endpoint = resolve_endpoint(
		options,
		&|name| std::env::var(name).ok(),
		Platform::current(),
	);
	let timeouts = Timeouts {
		connect: options.timeout,
		read: options.timeout,
		write: options.timeout,
		exchange: options.timeout,
	};
	let mut client = PineClient::connect(&endpoint, &timeouts).map_err(|e| e.to_string())?;
	let mut ranges = Vec::new();
	for range in &checkpoint.ranges {
		let bytes = client
			.read_block(range.address, range.length)
			.map_err(|e| e.to_string())?;
		ranges.push((*range, bytes));
	}
	let encoded = encode_snapshot(&checkpoint.name, &ranges).map_err(|e| e.to_string())?;
	let mut out = OpenOptions::new()
		.write(true)
		.create_new(true)
		.open(&options.output)
		.map_err(|e| {
			if e.kind() == std::io::ErrorKind::AlreadyExists {
				OUTPUT_EXISTS
			} else {
				"the output file cannot be created"
			}
		})?;
	if out.write_all(&encoded).and_then(|()| out.flush()).is_err() {
		drop(out);
		// Best effort: a half-written file must not look like a snapshot.
		let _ = std::fs::remove_file(&options.output);
		return Err("the output file cannot be written".into());
	}
	let bytes: usize = ranges.iter().map(|(_, b)| b.len()).sum();
	Ok(format!(
		"wrote the snapshot of checkpoint {} (ranges {}, bytes {bytes})",
		checkpoint.name,
		ranges.len(),
	))
}

/// Runs the program: the arguments without the program name, the two
/// outputs, and the exit code.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
	if args.iter().any(|a| a == "-h" || a == "--help") {
		let _ = writeln!(out, "{USAGE}");
		return 0;
	}
	let options = match parse_args(args) {
		Ok(options) => options,
		Err(message) => {
			let _ = writeln!(err, "pine_snapshot: {message}\n{USAGE}");
			return 2;
		}
	};
	match execute(&options) {
		Ok(line) => {
			let _ = writeln!(out, "{line}");
			0
		}
		Err(message) => {
			let _ = writeln!(err, "pine_snapshot: {message}");
			1
		}
	}
}

fn main() -> ExitCode {
	let mut args = Vec::new();
	for arg in std::env::args_os().skip(1) {
		let Ok(text) = arg.into_string() else {
			eprintln!("pine_snapshot: the arguments must be valid text\n{USAGE}");
			return ExitCode::from(2);
		};
		args.push(text);
	}
	ExitCode::from(run(
		&args,
		&mut std::io::stdout().lock(),
		&mut std::io::stderr().lock(),
	))
}
