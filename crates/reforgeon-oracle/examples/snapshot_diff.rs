//! Compares two `RFSNAP2` snapshot files of one checkpoint and prints the
//! metadata-only report of the harness (epic 015 `TASK-283`, decision D-11).
//!
//! ```text
//! cargo run -p reforgeon-oracle --example snapshot_diff -- \
//!     <checkpoints.toml> <checkpoint> <reference.snap> <project.snap>
//! ```
//!
//! The ranges of the checkpoint come from the checkpoint file; each snapshot
//! must carry that checkpoint's name (the `RFSNAP2` check) and every range.
//! Developer tooling: it is never shipped.
//!
//! # What it does and does not do
//!
//! - **Offline and read only.** It opens the three files for reading and
//!   nothing else: no network, no PINE client, no file is created, changed or
//!   removed.
//! - **Bounded.** The checkpoint file is read through a 1 MiB cap; the
//!   snapshot reader refuses files above its own cap before reading them; the
//!   diff keeps at most 16 runs and the JSON at most 64.
//! - **Metadata only.** Stdout is one line of JSON from
//!   [`HarnessReport::to_json`]: the checkpoint name, an address, lengths and
//!   counts. No byte value reaches it. Errors are fixed texts on stderr: no
//!   path, no byte value, no part of an input.
//!
//! Exit codes: 0 the snapshots are equal, 1 they differ (the report names the
//! first difference), 2 an error: the arguments, a file, or a checkpoint that
//! the files do not carry. An error is never reported as a difference.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use reforgeon_oracle::checkpoint::MAX_FILE_BYTES;
use reforgeon_oracle::{CheckpointFile, Harness, OracleError, Side, SnapshotFileSource, Stepper};

const USAGE: &str =
	"usage: snapshot_diff <checkpoints.toml> <checkpoint> <reference.snap> <project.snap>";

/// Both sides are files that already exist, so there is nothing to advance.
struct Files;

impl Stepper for Files {
	fn advance_to(&mut self, _checkpoint: &str) -> Result<(), OracleError> {
		Ok(())
	}
}

fn read_checkpoints(path: &Path) -> Result<CheckpointFile, String> {
	let file = std::fs::File::open(path).map_err(|_| "the checkpoint file cannot be opened")?;
	let mut text = String::new();
	file.take(MAX_FILE_BYTES as u64 + 1)
		.read_to_string(&mut text)
		.map_err(|_| "the checkpoint file cannot be read as text")?;
	if text.len() > MAX_FILE_BYTES {
		return Err("the checkpoint file is too large".into());
	}
	CheckpointFile::from_toml(&text).map_err(|e| e.to_string())
}

fn open_side(path: &Path) -> Result<Side<SnapshotFileSource, Files>, String> {
	Ok(Side {
		source: SnapshotFileSource::open(path).map_err(|e| e.to_string())?,
		stepper: Files,
	})
}

/// Compares the two snapshots; returns the exit code and the JSON line.
fn compare(
	checkpoint_file: &Path,
	checkpoint: &str,
	reference: &Path,
	project: &Path,
) -> Result<(u8, String), String> {
	let file = read_checkpoints(checkpoint_file)?;
	let chosen = file
		.checkpoints
		.into_iter()
		.find(|c| c.name == checkpoint)
		.ok_or("the checkpoint is not in the checkpoint file")?;
	let reference = open_side(reference)?;
	let project = open_side(project)?;
	let only = CheckpointFile {
		checkpoints: vec![chosen],
	};
	let report = Harness::new(reference, project, only)
		.run()
		.map_err(|e| e.to_string())?;
	let code = u8::from(report.first_divergence.is_some());
	Ok((code, report.to_json()))
}

/// Runs the program: the arguments without the program name, the two
/// outputs, and the exit code.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
	if args.iter().any(|a| a == "-h" || a == "--help") {
		let _ = writeln!(out, "{USAGE}");
		return 0;
	}
	let [checkpoint_file, checkpoint, reference, project] = args else {
		let _ = writeln!(err, "snapshot_diff: four arguments are needed\n{USAGE}");
		return 2;
	};
	if args.iter().any(|a| a.starts_with('-')) {
		let _ = writeln!(err, "snapshot_diff: unknown option\n{USAGE}");
		return 2;
	}
	match compare(
		&PathBuf::from(checkpoint_file),
		checkpoint,
		&PathBuf::from(reference),
		&PathBuf::from(project),
	) {
		Ok((code, json)) => {
			let _ = writeln!(out, "{json}");
			code
		}
		Err(message) => {
			let _ = writeln!(err, "snapshot_diff: {message}");
			2
		}
	}
}

fn main() -> ExitCode {
	let mut args = Vec::new();
	for arg in std::env::args_os().skip(1) {
		let Ok(text) = arg.into_string() else {
			eprintln!("snapshot_diff: the arguments must be valid text\n{USAGE}");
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
