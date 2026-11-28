//! Supervised child processes: scrubbed environment, no shell, capped output.
//!
//! Every child of the engine adapter starts through [`supervise`]. Platform
//! differences (process groups, tree termination) live in this module only.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::events::LogStream;
use crate::output::LineAssembler;
use crate::types::ProcessLimits;

/// Variables a child may see, compared case-insensitively.
///
/// Everything else is removed. The user's `PS2_*` and proxy variables are never
/// forwarded; `PS2_JOBS` and `PS2_SCALE` are set from typed fields only.
pub const ALLOWED_ENV: [&str; 13] = [
	"PATH",
	"HOME",
	"USERPROFILE",
	"TEMP",
	"TMP",
	"TMPDIR",
	"SYSTEMROOT",
	"WINDIR",
	"PATHEXT",
	"PS2APP_NO_UPDATE_CHECK",
	"PS2_JOBS",
	"PS2_SCALE",
	"COMSPEC",
];

/// How to start one child process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSpec {
	/// Program to execute; never interpreted by a shell.
	pub program: PathBuf,
	/// Arguments, one string each.
	pub args: Vec<OsString>,
	/// Working directory.
	pub cwd: PathBuf,
	/// Directories that form the child's `PATH` (toolchain directories only).
	pub path_dirs: Vec<PathBuf>,
	/// Per-job scratch directory used as `HOME` and temp directory.
	pub scratch: PathBuf,
	/// Value of `PS2_JOBS`, when the user asked for one.
	pub jobs: Option<u32>,
	/// Value of `PS2_SCALE`, when set.
	pub scale: Option<u32>,
}

impl ProcessSpec {
	/// Builds the command with a cleared environment plus [`ALLOWED_ENV`] entries.
	///
	/// # Errors
	///
	/// Returns a message when a `PATH` directory cannot be joined.
	pub fn command(&self) -> Result<Command, String> {
		let mut cmd = Command::new(&self.program);
		cmd.args(&self.args)
			.current_dir(&self.cwd)
			.env_clear()
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped());
		let path = std::env::join_paths(&self.path_dirs)
			.map_err(|e| format!("toolchain directory not usable in PATH: {e}"))?;
		cmd.env("PATH", path);
		for key in ["HOME", "USERPROFILE", "TEMP", "TMP", "TMPDIR"] {
			cmd.env(key, &self.scratch);
		}
		cmd.env("PS2APP_NO_UPDATE_CHECK", "1");
		// The system root is required by Windows programs to start at all.
		for key in ["SystemRoot", "windir", "PATHEXT", "ComSpec"] {
			if let Some(v) = std::env::var_os(key) {
				cmd.env(key, v);
			}
		}
		if let Some(j) = self.jobs {
			cmd.env("PS2_JOBS", j.to_string());
		}
		if let Some(s) = self.scale {
			cmd.env("PS2_SCALE", s.to_string());
		}
		#[cfg(windows)]
		{
			use std::os::windows::process::CommandExt;
			const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
			const CREATE_NO_WINDOW: u32 = 0x0800_0000;
			cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
		}
		#[cfg(unix)]
		{
			use std::os::unix::process::CommandExt;
			cmd.process_group(0);
		}
		Ok(cmd)
	}
}

/// Why supervision ended without an exit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuperviseError {
	/// The program could not be started.
	Spawn(String),
	/// The log or pid record could not be written, or waiting failed.
	Io(String),
}

impl std::fmt::Display for SuperviseError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Spawn(d) => write!(f, "could not start the program: {d}"),
			Self::Io(d) => write!(f, "supervision i/o failure: {d}"),
		}
	}
}

impl std::error::Error for SuperviseError {}

/// Settings of one supervised run.
#[derive(Debug, Clone, Copy)]
pub struct Supervision<'a> {
	/// Wall-clock and log budgets.
	pub limits: ProcessLimits,
	/// Merged output is written here, when set.
	pub log_path: Option<&'a Path>,
	/// Set by the caller to cancel.
	pub cancel: &'a AtomicBool,
	/// Process id record, removed when the child is gone.
	pub pid_record: Option<&'a Path>,
}

/// How a supervised child ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutcome {
	/// Exit code; `None` when killed by a signal.
	pub exit_code: Option<i32>,
	/// Wall time from spawn to exit.
	pub duration: Duration,
	/// True when the log hit its byte budget.
	pub log_truncated: bool,
}

struct LogWriter {
	out: Option<BufWriter<File>>,
	budget: u64,
	written: u64,
	truncated: bool,
}

impl LogWriter {
	fn open(path: Option<&Path>, budget: u64) -> Result<Self, SuperviseError> {
		let out = match path {
			Some(p) => {
				if let Some(parent) = p.parent() {
					fs::create_dir_all(parent)
						.map_err(|e| SuperviseError::Io(format!("log directory: {e}")))?;
				}
				Some(BufWriter::new(
					File::create(p).map_err(|e| SuperviseError::Io(format!("log file: {e}")))?,
				))
			}
			None => None,
		};
		Ok(Self {
			out,
			budget,
			written: 0,
			truncated: false,
		})
	}

	fn line(&mut self, line: &str) -> Result<(), SuperviseError> {
		let Some(out) = self.out.as_mut() else {
			return Ok(());
		};
		if self.truncated {
			return Ok(());
		}
		let need = u64::try_from(line.len())
			.unwrap_or(u64::MAX)
			.saturating_add(1);
		if self.written.saturating_add(need) > self.budget {
			self.truncated = true;
			writeln!(out, "[log truncated at {} bytes]", self.budget)
				.map_err(|e| SuperviseError::Io(format!("log write: {e}")))?;
			return Ok(());
		}
		self.written += need;
		writeln!(out, "{line}").map_err(|e| SuperviseError::Io(format!("log write: {e}")))
	}

	fn finish(mut self) -> Result<bool, SuperviseError> {
		if let Some(out) = self.out.as_mut() {
			out.flush()
				.map_err(|e| SuperviseError::Io(format!("log flush: {e}")))?;
		}
		Ok(self.truncated)
	}
}

fn spawn_reader<R: Read + Send + 'static>(
	mut pipe: R,
	stream: LogStream,
	tx: mpsc::SyncSender<(LogStream, String)>,
) -> thread::JoinHandle<()> {
	thread::spawn(move || {
		let mut assembler = LineAssembler::new();
		let mut buf = vec![0_u8; 8192];
		let mut lines = Vec::new();
		loop {
			let n = match pipe.read(&mut buf) {
				Ok(0) | Err(_) => break,
				Ok(n) => n,
			};
			if let Some(chunk) = buf.get(..n) {
				assembler.push(chunk, &mut lines);
			}
			for l in lines.drain(..) {
				if tx.send((stream, l)).is_err() {
					return;
				}
			}
		}
		assembler.finish(&mut lines);
		for l in lines {
			if tx.send((stream, l)).is_err() {
				return;
			}
		}
	})
}

/// Runs `spec` to completion, handing each output line to `on_line`.
///
/// `on_spawn` receives the process id right after the start.
///
/// # Errors
///
/// Returns [`SuperviseError`] when the program cannot start or the log cannot be written.
pub fn supervise(
	spec: &ProcessSpec,
	sup: &Supervision<'_>,
	on_spawn: &mut dyn FnMut(u32),
	on_line: &mut dyn FnMut(LogStream, &str),
) -> Result<ProcessOutcome, SuperviseError> {
	fs::create_dir_all(&spec.scratch)
		.map_err(|e| SuperviseError::Io(format!("scratch directory: {e}")))?;
	let mut log = LogWriter::open(sup.log_path, sup.limits.log_bytes)?;
	let mut cmd = spec.command().map_err(SuperviseError::Spawn)?;
	let started = Instant::now();
	let mut child = cmd
		.spawn()
		.map_err(|e| SuperviseError::Spawn(e.to_string()))?;
	on_spawn(child.id());
	let (tx, rx) = mpsc::sync_channel(1024);
	let mut readers = Vec::new();
	if let Some(out) = child.stdout.take() {
		readers.push(spawn_reader(out, LogStream::Stdout, tx.clone()));
	}
	if let Some(err) = child.stderr.take() {
		readers.push(spawn_reader(err, LogStream::Stderr, tx.clone()));
	}
	drop(tx);
	let mut failure = None;
	for (stream, line) in &rx {
		if let Err(e) = log.line(&line) {
			failure = Some(e);
			break;
		}
		on_line(stream, &line);
	}
	drop(rx);
	let status = child
		.wait()
		.map_err(|e| SuperviseError::Io(format!("wait: {e}")))?;
	for r in readers {
		// A reader only ends by returning; a panic would be a bug in this module.
		let _ = r.join();
	}
	if let Some(e) = failure {
		return Err(e);
	}
	let log_truncated = log.finish()?;
	Ok(ProcessOutcome {
		exit_code: status.code(),
		duration: started.elapsed(),
		log_truncated,
	})
}
