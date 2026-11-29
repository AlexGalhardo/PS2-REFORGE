//! Supervised child processes: scrubbed environment, no shell, capped output.
//!
//! Every child of the engine adapter starts through [`supervise`]. Platform
//! differences (process groups, tree termination) live in this module only.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::events::LogStream;
use crate::output::{LineAssembler, TRUNCATION_MARKER};
use crate::types::ProcessLimits;

/// Variables a child may see, compared case-insensitively.
///
/// Everything else is removed; [`ProcessSpec::command`] walks this list and nothing else.
/// `SYSTEMROOT`, `WINDIR`, `PATHEXT` and `COMSPEC` are forwarded from the host on Windows
/// only (programs there need them to start); on other platforms they are never set. The user's `PS2_*` and proxy variables are never
/// forwarded; `PS2_JOBS`, `PS2_SCALE`, `PS2_GPU_BACKEND` and `REFORGEON_SETTINGS_SNAPSHOT` are set from
/// typed fields only.
pub const ALLOWED_ENV: [&str; 16] = [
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
	"PS2_GPU_BACKEND",
	"COMSPEC",
	"REFORGEON_SETTINGS_SNAPSHOT",
	"PROCESSOR_ARCHITECTURE",
];

/// The value of `PROCESSOR_ARCHITECTURE` that a child gets, a fixed text and never the host's.
///
/// The build tool (`CMake`) reads `CMAKE_SYSTEM_PROCESSOR` from this variable on Windows, and the pinned engine
/// links `winmm` only when that value matches `x86_64|AMD64` (`CMakeLists.txt` of the engine,
/// lines 671 to 678); without it the runner does not link (BUG-017). Only a Windows x64
/// program sets it. On Windows on Arm the system adds its own value to every child
/// ([`SYSTEM_ENV`]), and elsewhere nothing is set.
const fn fixed_processor_architecture(windows: bool, x64: bool) -> Option<&'static str> {
	if windows && x64 { Some("AMD64") } else { None }
}

/// Variables the operating system adds to every child, even to one started with an empty
/// environment. They are fixed by the system, so they carry nothing from the host
/// environment. A test starts such a child and compares the exact list.
pub const SYSTEM_ENV: &[&str] = if cfg!(all(windows, target_arch = "aarch64")) {
	&["PROCESSOR_ARCHITECTURE"]
} else {
	&[]
};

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
	/// Value of `PS2_GPU_BACKEND`, when a back end is chosen: only `"vulkan"` or `"dx12"`, set from
	/// the typed `Backend` and never from text the user gave. `None` leaves the runner's own choice.
	pub gpu_backend: Option<&'static str>,
	/// Value of `REFORGEON_SETTINGS_SNAPSHOT`, when set: the settings snapshot of a run.
	pub settings_snapshot: Option<PathBuf>,
}

impl ProcessSpec {
	/// Builds the command with a cleared environment plus [`ALLOWED_ENV`] entries.
	///
	/// # Errors
	///
	/// Returns a message when the program is not an absolute path (a relative name would be
	/// searched in the application directory or the working directory) or when a `PATH`
	/// directory cannot be joined.
	pub fn command(&self) -> Result<Command, String> {
		if !self.program.is_absolute() {
			return Err(format!(
				"the program must be given by absolute path: {}",
				self.program
					.file_name()
					.unwrap_or_default()
					.to_string_lossy()
			));
		}
		let mut cmd = Command::new(&self.program);
		cmd.args(&self.args)
			.current_dir(&self.cwd)
			.env_clear()
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped());
		let path = std::env::join_paths(&self.path_dirs)
			.map_err(|e| format!("toolchain directory not usable in PATH: {e}"))?;
		// The environment is cleared above, so exactly the keys set in this loop reach the
		// child, and the loop walks `ALLOWED_ENV` only.
		for key in ALLOWED_ENV {
			match key {
				"PATH" => {
					cmd.env(key, &path);
				}
				"HOME" | "USERPROFILE" | "TEMP" | "TMP" | "TMPDIR" => {
					cmd.env(key, &self.scratch);
				}
				"PS2APP_NO_UPDATE_CHECK" => {
					cmd.env(key, "1");
				}
				"PS2_JOBS" => {
					if let Some(j) = self.jobs {
						cmd.env(key, j.to_string());
					}
				}
				"PS2_SCALE" => {
					if let Some(s) = self.scale {
						cmd.env(key, s.to_string());
					}
				}
				"PS2_GPU_BACKEND" => {
					// The field is public, so the two values the runner accepts are checked here.
					match self.gpu_backend {
						None => {}
						Some(b @ ("dx12" | "vulkan")) => {
							cmd.env(key, b);
						}
						Some(_) => {
							return Err(
								"the graphics back end is not one the runner accepts".to_owned()
							);
						}
					}
				}
				"REFORGEON_SETTINGS_SNAPSHOT" => {
					if let Some(p) = &self.settings_snapshot {
						cmd.env(key, p);
					}
				}
				"PROCESSOR_ARCHITECTURE" => {
					if let Some(v) =
						fixed_processor_architecture(cfg!(windows), cfg!(target_arch = "x86_64"))
					{
						cmd.env(key, v);
					}
				}
				// Windows programs need these to start at all; forwarded from the host.
				"SYSTEMROOT" | "WINDIR" | "PATHEXT" | "COMSPEC" => {
					if cfg!(windows)
						&& let Some(v) = std::env::var_os(key)
					{
						cmd.env(key, v);
					}
				}
				_ => {}
			}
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
	/// The caller set the cancellation flag; the process tree was terminated.
	Cancelled,
	/// The wall-clock budget ran out; the process tree was terminated.
	WallClock(Duration),
	/// The output exceeded the byte budget; the process tree was terminated.
	LogBudget(u64),
}

impl std::fmt::Display for SuperviseError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Spawn(d) => write!(f, "could not start the program: {d}"),
			Self::Io(d) => write!(f, "supervision i/o failure: {d}"),
			Self::Cancelled => f.write_str("cancelled"),
			Self::WallClock(d) => write!(f, "wall-clock budget of {} s exceeded", d.as_secs()),
			Self::LogBudget(n) => write!(f, "output exceeded {n} bytes"),
		}
	}
}

impl std::error::Error for SuperviseError {}

/// What to do when the output exceeds the log byte budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogOverflow {
	/// Terminate the process tree with [`SuperviseError::LogBudget`].
	Terminate,
	/// Stop writing the log and delivering lines, and let the process run on.
	Truncate,
}

/// Settings of one supervised run.
#[derive(Debug, Clone, Copy)]
pub struct Supervision<'a> {
	/// Wall-clock and log budgets.
	pub limits: ProcessLimits,
	/// Merged output is written here, when set.
	pub log_path: Option<&'a Path>,
	/// Set by the caller to cancel.
	pub cancel: &'a AtomicBool,
	/// Policy when the log budget is exceeded.
	pub overflow: LogOverflow,
	/// Process id record, `{pid, started_unix}`, removed when the child is gone.
	pub pid_record: Option<&'a Path>,
}

/// How a supervised child ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutcome {
	/// Exit code; `None` when killed by a signal.
	pub exit_code: Option<i32>,
	/// Wall time from spawn to exit.
	pub duration: Duration,
}

/// Prefix of an overlay line on standard output (EPIC-021, D-3).
pub const OVERLAY_PREFIX: &str = "@@reforge-overlay";
/// Longest prefixed line that is parsed; a longer one is counted and dropped.
pub const OVERLAY_MAX_LINE_BYTES: usize = 4096;
/// Prefixed lines parsed per second; the rest of that second is counted and dropped.
pub const OVERLAY_MAX_LINES_PER_SECOND: u32 = 1000;
/// Bytes of prefixed lines parsed per run; after that none is parsed for the rest of the run.
pub const OVERLAY_MAX_PARSED_BYTES: u64 = 1_048_576;
/// Rejected prefixed lines written to the run log per run.
pub const OVERLAY_MAX_LOGGED_REJECTIONS: u32 = 20;
/// Longest log line written for a rejected prefixed line, label included.
pub const OVERLAY_LOG_LINE_BYTES: usize = 256;
/// A run of this many hexadecimal characters is replaced in a rejected line that is logged: the
/// per-run token is 32 of them.
const REDACT_HEX_RUN: usize = 32;
const REJECTED_LABEL: &str = "[overlay rejected] ";

/// Receiver of the prefixed lines the tap lets through to be parsed.
pub trait OverlayHook {
	/// Parses and applies one prefixed standard-output line; true when it was accepted. An
	/// accepted line is written nowhere; a rejected one is logged by the tap, redacted.
	fn accept(&mut self, line: &str) -> bool;

	/// Called about every 50 ms while the output is quiet.
	fn idle(&mut self) {}

	/// The per-run secret: every occurrence of it in any output line is replaced by
	/// `<redacted>` before the line reaches the log file or the line callback.
	fn secret(&self) -> Option<&str> {
		None
	}

	/// Called once when the output has ended, with the counters of the run.
	fn finished(&mut self, stats: &TapStats) {
		let _ = stats;
	}
}

/// An [`OverlayHook`] that hands everything to an [`EngineEventSink`]: how the engine and the
/// in-process fakes of the tests reach the core.
pub struct SinkOverlay<'a>(pub &'a dyn crate::events::EngineEventSink);

impl OverlayHook for SinkOverlay<'_> {
	fn accept(&mut self, line: &str) -> bool {
		self.0.overlay_line(line)
	}

	fn idle(&mut self) {
		self.0.overlay_idle();
	}

	fn secret(&self) -> Option<&str> {
		self.0.overlay_secret()
	}

	fn finished(&mut self, stats: &TapStats) {
		self.0.overlay_finished(stats);
	}
}

/// Counters of the overlay tap for one run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TapStats {
	/// Standard-output lines that started with the prefix.
	pub prefixed_lines: u64,
	/// Bytes of those lines (a newline counted for each).
	pub prefixed_bytes: u64,
	/// Lines handed to the parser.
	pub parsed_lines: u64,
	/// Bytes of the lines handed to the parser.
	pub parsed_bytes: u64,
	/// Parsed lines the hook accepted.
	pub accepted: u64,
	/// Prefixed lines not accepted, for any reason.
	pub rejected: u64,
	/// Lines over [`OVERLAY_MAX_LINE_BYTES`], not parsed.
	pub oversized: u64,
	/// Lines over the per-second rate, not parsed.
	pub over_rate: u64,
	/// Lines after the byte cap was reached, not parsed.
	pub over_byte_cap: u64,
	/// Rejected lines written to the run log.
	pub logged_rejections: u32,
	/// The byte cap was reached.
	pub byte_cap_hit: bool,
}

/// What the tap did with a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TapOutcome {
	/// Not an overlay line: it follows the normal log and sink path.
	NotOverlay,
	/// An overlay line: it must reach neither the log sink nor the log file, except for the
	/// redacted text in `log`, which is a rejected line within the logging cap.
	Consumed {
		/// The line to write to the run log, already redacted and cut.
		log: Option<String>,
	},
}

/// The stdout-only tap in front of the log budget (EPIC-021, D-16). It keeps counters and
/// nothing else per line, so its memory does not grow with the output.
#[derive(Debug)]
pub struct OverlayTap {
	stats: TapStats,
	window_start: Option<Instant>,
	window_lines: u32,
}

impl Default for OverlayTap {
	fn default() -> Self {
		Self::new()
	}
}

impl OverlayTap {
	/// A tap with zero counters.
	#[must_use]
	pub fn new() -> Self {
		Self {
			stats: TapStats::default(),
			window_start: None,
			window_lines: 0,
		}
	}

	/// The counters so far.
	#[must_use]
	pub fn stats(&self) -> &TapStats {
		&self.stats
	}

	/// Routes one output line at time `now`. Only a standard-output line that starts with
	/// [`OVERLAY_PREFIX`] is an overlay line; the hook sees it when no cap stops it first.
	pub fn route(
		&mut self,
		stream: LogStream,
		line: &str,
		now: Instant,
		hook: &mut dyn OverlayHook,
	) -> TapOutcome {
		if stream != LogStream::Stdout || !line.starts_with(OVERLAY_PREFIX) {
			return TapOutcome::NotOverlay;
		}
		let bytes = u64::try_from(line.len())
			.unwrap_or(u64::MAX)
			.saturating_add(1);
		self.stats.prefixed_lines += 1;
		self.stats.prefixed_bytes = self.stats.prefixed_bytes.saturating_add(bytes);
		if line.len() > OVERLAY_MAX_LINE_BYTES {
			self.stats.oversized += 1;
			return self.rejected(line);
		}
		if self.stats.byte_cap_hit
			|| self.stats.parsed_bytes.saturating_add(bytes) > OVERLAY_MAX_PARSED_BYTES
		{
			self.stats.byte_cap_hit = true;
			self.stats.over_byte_cap += 1;
			return self.rejected(line);
		}
		if self
			.window_start
			.is_none_or(|start| now.saturating_duration_since(start) >= Duration::from_secs(1))
		{
			self.window_start = Some(now);
			self.window_lines = 0;
		}
		if self.window_lines >= OVERLAY_MAX_LINES_PER_SECOND {
			self.stats.over_rate += 1;
			return self.rejected(line);
		}
		self.window_lines += 1;
		self.stats.parsed_lines += 1;
		self.stats.parsed_bytes += bytes;
		if hook.accept(line) {
			self.stats.accepted += 1;
			TapOutcome::Consumed { log: None }
		} else {
			self.rejected(line)
		}
	}

	fn rejected(&mut self, line: &str) -> TapOutcome {
		self.stats.rejected += 1;
		let log = (self.stats.logged_rejections < OVERLAY_MAX_LOGGED_REJECTIONS).then(|| {
			self.stats.logged_rejections += 1;
			redacted_log_line(line)
		});
		TapOutcome::Consumed { log }
	}
}

/// The log text of a rejected line: every run of 32 or more hexadecimal characters replaced
/// first (so that a token cut by the length limit cannot leave a readable part), then the whole
/// line cut to [`OVERLAY_LOG_LINE_BYTES`], label included.
fn redacted_log_line(line: &str) -> String {
	let mut out = String::from(REJECTED_LABEL);
	let mut run = String::new();
	let flush = |run: &mut String, out: &mut String| {
		if run.len() >= REDACT_HEX_RUN {
			out.push_str("<redacted>");
		} else {
			out.push_str(run);
		}
		run.clear();
	};
	for c in line.chars() {
		if c.is_ascii_hexdigit() {
			run.push(c);
		} else {
			flush(&mut run, &mut out);
			out.push(c);
		}
	}
	flush(&mut run, &mut out);
	if out.len() > OVERLAY_LOG_LINE_BYTES {
		let mut end = OVERLAY_LOG_LINE_BYTES;
		while !out.is_char_boundary(end) {
			end -= 1;
		}
		out.truncate(end);
	}
	out
}

/// Shortest start of the secret that is removed from the end of a cut line.
const MIN_CUT_SECRET: usize = 8;

/// `line` without the secret, or `None` when it has none. A line cut at the length limit can
/// end in the first part of the secret, which is replaced as well. This stops the secret from
/// being echoed by accident; a process that encodes or splits it on purpose can still print it.
fn without_secret(line: &str, secret: &str) -> Option<String> {
	if secret.is_empty() {
		return None;
	}
	let whole = line
		.contains(secret)
		.then(|| line.replace(secret, "<redacted>"));
	let text = whole.as_deref().unwrap_or(line);
	let cut = text.strip_suffix(TRUNCATION_MARKER).and_then(|body| {
		(MIN_CUT_SECRET..secret.len())
			.rev()
			.filter_map(|n| secret.get(..n))
			.find_map(|part| body.strip_suffix(part))
			.map(|kept| format!("{kept}<redacted>{TRUNCATION_MARKER}"))
	});
	cut.or(whole)
}

struct LogWriter {
	out: Option<BufWriter<File>>,
	budget: u64,
	written: u64,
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
		})
	}

	/// Records a line; returns `Ok(true)` when the budget is exceeded.
	fn line(&mut self, line: &str) -> Result<bool, SuperviseError> {
		let need = u64::try_from(line.len())
			.unwrap_or(u64::MAX)
			.saturating_add(1);
		if self.written.saturating_add(need) > self.budget {
			if let Some(out) = self.out.as_mut() {
				writeln!(out, "[log truncated at {} bytes]", self.budget)
					.map_err(|e| SuperviseError::Io(format!("log write: {e}")))?;
			}
			return Ok(true);
		}
		self.written += need;
		if let Some(out) = self.out.as_mut() {
			writeln!(out, "{line}").map_err(|e| SuperviseError::Io(format!("log write: {e}")))?;
		}
		Ok(false)
	}

	/// Records a line only when it fits in what is left of the budget; unlike [`Self::line`] it
	/// writes no truncation marker and never ends the run. For the tap's rejected-line notes.
	fn line_if_room(&mut self, line: &str) {
		let need = u64::try_from(line.len())
			.unwrap_or(u64::MAX)
			.saturating_add(1);
		if self.written.saturating_add(need) > self.budget {
			return;
		}
		if let Some(out) = self.out.as_mut()
			&& writeln!(out, "{line}").is_ok()
		{
			self.written += need;
		}
	}

	fn finish(&mut self) -> Result<(), SuperviseError> {
		if let Some(out) = self.out.as_mut() {
			out.flush()
				.map_err(|e| SuperviseError::Io(format!("log flush: {e}")))?;
		}
		Ok(())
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

const POLL: Duration = Duration::from_millis(50);
/// Bound of every wait for a child to exit after it was told to stop.
const GRACE: Duration = Duration::from_secs(5);
/// Unix only: time between `SIGTERM` and `SIGKILL` to the process group.
#[cfg(unix)]
const TERM_GRACE: Duration = Duration::from_secs(2);
const PIPE_DRAIN: Duration = Duration::from_secs(2);

/// Runs a termination utility by absolute path and reports why it did not succeed.
fn run_utility(program: &Path, args: &[&str]) -> Result<(), String> {
	let mut cmd = Command::new(program);
	cmd.args(args)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null());
	// The launcher is a graphical program: without this flag `taskkill` would open a terminal.
	#[cfg(windows)]
	{
		use std::os::windows::process::CommandExt;
		const CREATE_NO_WINDOW: u32 = 0x0800_0000;
		cmd.creation_flags(CREATE_NO_WINDOW);
	}
	let status = cmd.status().map_err(|e| {
		format!(
			"{}: {e}",
			program.file_name().unwrap_or_default().to_string_lossy()
		)
	})?;
	if status.success() {
		Ok(())
	} else {
		Err(format!(
			"{} {} exited with {status}",
			program.file_name().unwrap_or_default().to_string_lossy(),
			args.join(" ")
		))
	}
}

fn wait_up_to(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
	let end = Instant::now() + limit;
	loop {
		match child.try_wait() {
			Ok(Some(st)) => return Some(st),
			Ok(None) => {}
			Err(_) => return None,
		}
		if Instant::now() >= end {
			return None;
		}
		thread::sleep(Duration::from_millis(20));
	}
}

/// Why the tree could not be signalled.
#[derive(Debug)]
enum SignalFailure {
	/// The signalling utility could not be located, so nothing was sent to the tree.
	Unavailable(String),
	/// The utility ran and reported a failure (for example because the tree is gone).
	Failed(String),
}

/// Asks the whole tree to stop.
///
/// Windows: `taskkill /T /F` (immediate). The child handle stays open, so the pid cannot
/// be recycled even after the child was reaped.
#[cfg(windows)]
fn signal_tree(child: &Child) -> Result<(), SignalFailure> {
	let root = std::env::var_os("SystemRoot")
		.map(PathBuf::from)
		.filter(|r| r.is_absolute())
		.ok_or_else(|| {
			SignalFailure::Unavailable(
				"SystemRoot is not an absolute path; cannot locate taskkill".to_string(),
			)
		})?;
	let taskkill = root.join("System32").join("taskkill.exe");
	run_utility(&taskkill, &["/PID", &child.id().to_string(), "/T", "/F"])
		.map_err(SignalFailure::Failed)
}

/// Asks the whole tree to stop.
///
/// Unix: `SIGTERM` to the process group, a fixed [`TERM_GRACE`] wait during which the
/// leader is not reaped (an unreaped zombie leader keeps the group id reserved, so the
/// signals cannot reach an unrelated group), then `SIGKILL` to the group. The caller
/// reaps the leader afterwards. `kill` is the system utility at an absolute path because
/// the crate forbids `unsafe`.
#[cfg(unix)]
fn signal_tree(child: &Child) -> Result<(), SignalFailure> {
	let kill = ["/bin/kill", "/usr/bin/kill"]
		.into_iter()
		.map(Path::new)
		.find(|p| p.is_file())
		.ok_or_else(|| {
			SignalFailure::Unavailable("no kill utility at /bin/kill or /usr/bin/kill".to_owned())
		})?;
	let group = format!("-{}", child.id());
	let term = run_utility(kill, &["-s", "TERM", "--", &group]);
	let end = Instant::now() + TERM_GRACE;
	while Instant::now() < end {
		thread::sleep(POLL);
	}
	let hard = run_utility(kill, &["-s", "KILL", "--", &group]);
	match (term, hard) {
		(Ok(()), Ok(())) => Ok(()),
		// macOS refuses to signal a group that holds only zombies, so a refusal is checked
		// against the process list instead of being trusted or ignored.
		_ if process_list().is_some_and(|list| group_has_ended(&list, child.id())) => Ok(()),
		(t, h) => Err(SignalFailure::Failed(
			[t.err(), h.err()]
				.into_iter()
				.flatten()
				.collect::<Vec<_>>()
				.join("; "),
		)),
	}
}

/// Every process as `pid pgid stat` lines, or `None` when it cannot be listed.
#[cfg(unix)]
fn process_list() -> Option<String> {
	let ps = ["/bin/ps", "/usr/bin/ps"]
		.into_iter()
		.map(Path::new)
		.find(|p| p.is_file())?;
	// The environment can change the columns of `ps`, so it is cleared.
	let output = Command::new(ps)
		.args(["-A", "-o", "pid=", "-o", "pgid=", "-o", "stat="])
		.env_clear()
		.stdin(Stdio::null())
		.stderr(Stdio::null())
		.output()
		.ok()?;
	if !output.status.success() {
		return None;
	}
	String::from_utf8(output.stdout).ok()
}

/// True only when `list` shows the unreaped `leader` as a zombie and no live process in
/// its group. Anything missing or unreadable counts as "still running".
#[cfg(any(unix, test))]
fn group_has_ended(list: &str, leader: u32) -> bool {
	let mut leader_ended = false;
	for line in list.lines().filter(|l| !l.trim().is_empty()) {
		let mut fields = line.split_whitespace();
		let (Some(pid), Some(group), Some(stat), None) = (
			fields.next().and_then(|f| f.parse::<u32>().ok()),
			fields.next().and_then(|f| f.parse::<u32>().ok()),
			fields.next(),
			fields.next(),
		) else {
			return false;
		};
		let zombie = stat.starts_with('Z');
		if (pid == leader || group == leader) && !zombie {
			return false;
		}
		leader_ended |= pid == leader;
	}
	leader_ended
}

/// Terminates the child and every process it started, then reaps the leader.
///
/// `leader_reaped` is true when the caller already collected the exit status. On Unix the
/// group is then never signalled (its id may have been recycled); on Windows the pid is
/// still pinned by the child handle, so the tree is signalled regardless. Neither survives
/// a crash of the host itself (roadmap B-6).
///
/// # Errors
///
/// Returns what could not be signalled or reaped; the direct child is killed regardless.
fn terminate_tree(child: &mut Child, leader_reaped: bool) -> Result<(), String> {
	let mut problems = Vec::new();
	if cfg!(windows) || !leader_reaped {
		let signal = signal_tree(child);
		let utility_ran = !matches!(signal, Err(SignalFailure::Unavailable(_)));
		match signal {
			Ok(()) => {}
			Err(SignalFailure::Unavailable(e) | SignalFailure::Failed(e)) => problems.push(e),
		}
		if !problems.is_empty() {
			// The direct child at least: the leader is still unreaped here on Unix.
			let _ = child.kill();
		}
		if wait_up_to(child, GRACE).is_some() {
			// A utility that ran and failed because the tree is already gone is not a
			// problem; one that could not be located never reached the descendants.
			if cfg!(windows) && utility_ran {
				problems.clear();
			}
		} else {
			let _ = child.kill();
			if child.wait().is_err() {
				problems.push("the child could not be reaped".to_owned());
			}
		}
	}
	if problems.is_empty() {
		Ok(())
	} else {
		Err(problems.join("; "))
	}
}

fn write_pid_record(path: &Path, pid: u32) -> Result<(), SuperviseError> {
	if let Some(parent) = path.parent() {
		fs::create_dir_all(parent)
			.map_err(|e| SuperviseError::Io(format!("pid record directory: {e}")))?;
	}
	let started = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |d| d.as_secs());
	fs::write(
		path,
		format!("{{\"pid\":{pid},\"started_unix\":{started}}}\n"),
	)
	.map_err(|e| SuperviseError::Io(format!("pid record: {e}")))
}

/// Waits up to [`GRACE`] for every reader to finish, discarding what they still deliver.
fn pipes_closed(rx: &LineReceiver) -> bool {
	let end = Instant::now() + GRACE;
	loop {
		if matches!(
			rx.recv_timeout(POLL),
			Err(mpsc::RecvTimeoutError::Disconnected)
		) {
			return true;
		}
		if Instant::now() >= end {
			return false;
		}
	}
}

type LineReceiver = mpsc::Receiver<(LogStream, String)>;

/// Spawns the child, records its pid and starts one reader thread per pipe.
fn start(
	spec: &ProcessSpec,
	sup: &Supervision<'_>,
	on_spawn: &mut dyn FnMut(u32),
) -> Result<(Child, LineReceiver, Vec<thread::JoinHandle<()>>), SuperviseError> {
	let mut cmd = spec.command().map_err(SuperviseError::Spawn)?;
	let mut child = cmd
		.spawn()
		.map_err(|e| SuperviseError::Spawn(e.to_string()))?;
	if let Some(p) = sup.pid_record
		&& let Err(e) = write_pid_record(p, child.id())
	{
		let _ = terminate_tree(&mut child, false);
		return Err(e);
	}
	on_spawn(child.id());
	let (tx, rx) = mpsc::sync_channel(1024);
	let mut readers = Vec::new();
	if let Some(out) = child.stdout.take() {
		readers.push(spawn_reader(out, LogStream::Stdout, tx.clone()));
	}
	if let Some(err) = child.stderr.take() {
		readers.push(spawn_reader(err, LogStream::Stderr, tx));
	}
	Ok((child, rx, readers))
}

/// Runs `spec` to completion, handing each output line to `on_line`.
///
/// `on_spawn` receives the process id right after the start. The cancellation flag is
/// polled every 50 ms; cancellation, the wall-clock budget and the output byte budget
/// terminate the whole process tree before the matching error is returned.
///
/// # Errors
///
/// Returns [`SuperviseError`] when the program cannot start, the log cannot be written,
/// or the run was cancelled or exceeded a limit.
pub fn supervise(
	spec: &ProcessSpec,
	sup: &Supervision<'_>,
	on_spawn: &mut dyn FnMut(u32),
	on_line: &mut dyn FnMut(LogStream, &str),
) -> Result<ProcessOutcome, SuperviseError> {
	supervise_with_overlay(spec, sup, on_spawn, on_line, None)
}

/// Where the lines of one run go: the overlay tap first, then the log budget, the log file and
/// the line callback. [`supervise`] is built on it, and in-process stand-ins of the engine in
/// tests feed it the same way, so the routing they exercise is the real one.
pub struct RunOutput<'a> {
	log: LogWriter,
	suppress: bool,
	overflow: LogOverflow,
	log_bytes: u64,
	tap: OverlayTap,
	hook: Option<&'a mut (dyn OverlayHook + 'a)>,
	on_line: &'a mut (dyn FnMut(LogStream, &str) + 'a),
}

impl<'a> RunOutput<'a> {
	/// Opens the log (when `log_path` is given) and starts a tap with zero counters.
	///
	/// # Errors
	///
	/// Returns [`SuperviseError::Io`] when the log file cannot be created.
	pub fn open(
		log_path: Option<&Path>,
		limits: ProcessLimits,
		overflow: LogOverflow,
		hook: Option<&'a mut (dyn OverlayHook + 'a)>,
		on_line: &'a mut (dyn FnMut(LogStream, &str) + 'a),
	) -> Result<Self, SuperviseError> {
		Ok(Self {
			log: LogWriter::open(log_path, limits.log_bytes)?,
			suppress: false,
			overflow,
			log_bytes: limits.log_bytes,
			tap: OverlayTap::new(),
			hook,
			on_line,
		})
	}

	/// Routes one output line. A standard-output line with the overlay prefix goes to the hook
	/// and to nothing else (a rejected one leaves a redacted note in the log, within its
	/// caps), whatever state the log budget is in. Any other line has the hook's secret
	/// replaced, then follows the log budget: written and handed to `on_line`, or dropped once
	/// the budget is gone.
	///
	/// # Errors
	///
	/// [`SuperviseError::LogBudget`] when the budget is exceeded under
	/// [`LogOverflow::Terminate`], [`SuperviseError::Io`] when the log cannot be written. The
	/// tap itself never fails and never ends a run.
	pub fn line(&mut self, stream: LogStream, line: &str) -> Result<(), SuperviseError> {
		if let Some(hook) = self.hook.as_deref_mut()
			&& let TapOutcome::Consumed { log: note } =
				self.tap.route(stream, line, Instant::now(), hook)
		{
			if let Some(note) = note
				&& !self.suppress
			{
				self.log.line_if_room(&note);
			}
			return Ok(());
		}
		if self.suppress {
			return Ok(());
		}
		// The secret can only be in a line the tap did not take, such as a guest echoing it.
		let cleaned = self
			.hook
			.as_deref()
			.and_then(|h| h.secret())
			.and_then(|secret| without_secret(line, secret));
		let text = cleaned.as_deref().unwrap_or(line);
		match self.log.line(text)? {
			false => (self.on_line)(stream, text),
			true if self.overflow == LogOverflow::Truncate => self.suppress = true,
			true => return Err(SuperviseError::LogBudget(self.log_bytes)),
		}
		Ok(())
	}

	/// Tells the hook that the output is quiet.
	pub fn idle(&mut self) {
		if let Some(hook) = self.hook.as_deref_mut() {
			hook.idle();
		}
	}

	/// The tap's counters so far.
	#[must_use]
	pub fn stats(&self) -> &TapStats {
		self.tap.stats()
	}

	/// Ends the output: the hook sees the final counters once, and the log is flushed.
	///
	/// # Errors
	///
	/// [`SuperviseError::Io`] when the log cannot be flushed.
	pub fn finish(mut self) -> Result<(), SuperviseError> {
		if let Some(hook) = self.hook.as_deref_mut() {
			hook.finished(self.tap.stats());
		}
		self.log.finish()
	}
}

/// [`supervise`] with the overlay tap in front of the log budget (see [`RunOutput::line`]). The
/// stream is always drained and the run is never ended by the tap. `overlay.finished` runs once
/// when the output has ended.
///
/// # Errors
///
/// As [`supervise`].
pub fn supervise_with_overlay<'a>(
	spec: &ProcessSpec,
	sup: &Supervision<'_>,
	on_spawn: &mut dyn FnMut(u32),
	on_line: &'a mut (dyn FnMut(LogStream, &str) + 'a),
	overlay: Option<&'a mut (dyn OverlayHook + 'a)>,
) -> Result<ProcessOutcome, SuperviseError> {
	fs::create_dir_all(&spec.scratch)
		.map_err(|e| SuperviseError::Io(format!("scratch directory: {e}")))?;
	let output = RunOutput::open(sup.log_path, sup.limits, sup.overflow, overlay, on_line)?;
	supervise_loop(spec, sup, on_spawn, output)
}

fn supervise_loop(
	spec: &ProcessSpec,
	sup: &Supervision<'_>,
	on_spawn: &mut dyn FnMut(u32),
	mut out: RunOutput<'_>,
) -> Result<ProcessOutcome, SuperviseError> {
	let started = Instant::now();
	let (mut child, rx, readers) = start(spec, sup, on_spawn)?;

	// A budget too large to represent means no deadline.
	let deadline = started.checked_add(sup.limits.wall_clock);
	let mut failure: Option<SuperviseError> = None;
	let mut status: Option<ExitStatus> = None;
	let mut exited_at: Option<Instant> = None;
	let mut drained = false;
	loop {
		if sup.cancel.load(Ordering::SeqCst) {
			failure = Some(SuperviseError::Cancelled);
			break;
		}
		if deadline.is_some_and(|d| Instant::now() >= d) {
			failure = Some(SuperviseError::WallClock(sup.limits.wall_clock));
			break;
		}
		if status.is_none() {
			match child.try_wait() {
				Ok(Some(st)) => {
					status = Some(st);
					exited_at = Some(Instant::now());
				}
				Ok(None) => {}
				Err(e) => {
					failure = Some(SuperviseError::Io(format!("wait: {e}")));
					break;
				}
			}
		}
		if status.is_some() && drained {
			break;
		}
		if let Some(t) = exited_at
			&& t.elapsed() > PIPE_DRAIN
		{
			// A surviving descendant keeps the pipes open; stop waiting for them.
			break;
		}
		if drained {
			thread::sleep(Duration::from_millis(20));
			continue;
		}
		match rx.recv_timeout(POLL) {
			Ok((stream, line)) => {
				if let Err(e) = out.line(stream, &line) {
					failure = Some(e);
					break;
				}
			}
			Err(mpsc::RecvTimeoutError::Timeout) => out.idle(),
			Err(mpsc::RecvTimeoutError::Disconnected) => drained = true,
		}
	}
	// The leader exited but a descendant still holds the pipes after the drain window.
	// It cannot be stopped from here: without a job object (needs `unsafe`) Windows
	// cannot reach the orphans of an exited process (`taskkill /T` fails once the leader
	// is gone), and on Unix the group of an already reaped leader is never signalled
	// because its id may have been recycled. The run's own result stands.
	let lingering = failure.is_none() && status.is_some() && !drained;
	if failure.is_some()
		&& let Err(detail) = terminate_tree(&mut child, status.is_some())
	{
		failure =
			failure.map(|f| SuperviseError::Io(format!("{f}; termination incomplete: {detail}")));
	}
	let closed = drained || (!lingering && pipes_closed(&rx));
	drop(rx);
	if closed {
		for r in readers {
			// A reader only ends by returning; a panic would be a bug in this module.
			let _ = r.join();
		}
	}
	// Otherwise a descendant still holds a pipe: the reader threads are detached and end
	// when it lets go, instead of blocking the caller.
	if let Some(p) = sup.pid_record {
		let _ = fs::remove_file(p);
	}
	let flushed = out.finish();
	if let Some(e) = failure {
		return Err(e);
	}
	flushed?;
	Ok(ProcessOutcome {
		exit_code: status.and_then(|st| st.code()),
		duration: started.elapsed(),
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_group_has_ended_only_when_every_member_is_a_zombie() {
		let others = "    1     1 Ss\n  900   900 Z+\n";
		for ended in ["  500   500 Z\n", "  500   500 Z+\n  501   500 Z\n"] {
			assert!(
				group_has_ended(&format!("{others}{ended}"), 500),
				"{ended:?}"
			);
		}
		for running in [
			"",
			"  501   500 Z\n",
			"  500   500 Ss\n",
			"  500   500 Z\n  501   500 S\n",
			"  501   500 R+\n  500   500 Z\n",
			"  500   500 Z\n  501\n",
			"  500   500 Z\n  501   x S\n",
			"  500   500 Z\n  501   700 S extra\n",
		] {
			assert!(
				!group_has_ended(&format!("{others}{running}"), 500),
				"{running:?}"
			);
		}
	}

	#[cfg(unix)]
	#[test]
	fn the_process_list_shows_this_process_as_running() {
		let list = process_list().expect("ps lists the processes");
		let pid = std::process::id().to_string();
		assert!(list.lines().any(|l| {
			let fields: Vec<&str> = l.split_whitespace().collect();
			fields.len() == 3 && fields[0] == pid && !fields[2].starts_with('Z')
		}));
		assert!(!group_has_ended(&list, std::process::id()));
	}

	fn spec() -> ProcessSpec {
		ProcessSpec {
			program: if cfg!(windows) {
				"C:/tools/program.exe".into()
			} else {
				"/tools/program".into()
			},
			args: Vec::new(),
			cwd: ".".into(),
			path_dirs: vec!["tools".into()],
			scratch: "scratch".into(),
			jobs: Some(2),
			scale: Some(3),
			gpu_backend: Some("vulkan"),
			settings_snapshot: Some("snapshot.json".into()),
		}
	}

	#[test]
	fn the_command_environment_is_a_subset_of_the_allow_list() {
		let cmd = spec().command().unwrap();
		let keys: Vec<String> = cmd
			.get_envs()
			.filter(|(_, v)| v.is_some())
			.map(|(k, _)| k.to_string_lossy().to_ascii_uppercase())
			.collect();
		for k in &keys {
			assert!(ALLOWED_ENV.contains(&k.as_str()), "{k} is not allowed");
		}
		for k in [
			"PATH",
			"HOME",
			"TMPDIR",
			"PS2_JOBS",
			"PS2_SCALE",
			"PS2_GPU_BACKEND",
			"REFORGEON_SETTINGS_SNAPSHOT",
			"PS2APP_NO_UPDATE_CHECK",
		] {
			assert!(keys.iter().any(|x| x == k), "{k} missing");
		}
		let host_forwarded = keys.iter().any(|k| k == "SYSTEMROOT");
		assert_eq!(
			host_forwarded,
			cfg!(windows) && std::env::var_os("SYSTEMROOT").is_some()
		);
	}

	#[test]
	fn the_fixed_processor_architecture_is_for_windows_x64_only() {
		assert_eq!(fixed_processor_architecture(true, true), Some("AMD64"));
		assert_eq!(fixed_processor_architecture(true, false), None);
		assert_eq!(fixed_processor_architecture(false, true), None);
		assert_eq!(fixed_processor_architecture(false, false), None);
	}

	#[test]
	fn the_command_sets_the_processor_architecture_only_on_windows_x64() {
		let cmd = spec().command().unwrap();
		let set: Vec<_> = cmd
			.get_envs()
			.filter(|(k, _)| k.eq_ignore_ascii_case("PROCESSOR_ARCHITECTURE"))
			.collect();
		if cfg!(all(windows, target_arch = "x86_64")) {
			assert_eq!(set.len(), 1);
			assert_eq!(set[0].1, Some(std::ffi::OsStr::new("AMD64")));
		} else {
			assert!(set.is_empty(), "{set:?}");
		}
	}

	#[test]
	fn a_relative_program_is_refused() {
		for p in ["program", "./program", "bin/program"] {
			let mut s = spec();
			s.program = p.into();
			let err = s.command().unwrap_err();
			assert!(err.contains("absolute"), "{err}");
		}
	}

	#[test]
	fn unset_options_stay_out_of_the_environment() {
		let mut s = spec();
		s.jobs = None;
		s.scale = None;
		s.gpu_backend = None;
		s.settings_snapshot = None;
		let cmd = s.command().unwrap();
		assert!(cmd.get_envs().all(|(k, _)| k != "PS2_JOBS"
			&& k != "PS2_SCALE"
			&& k != "PS2_GPU_BACKEND"
			&& k != "REFORGEON_SETTINGS_SNAPSHOT"));
	}
}
