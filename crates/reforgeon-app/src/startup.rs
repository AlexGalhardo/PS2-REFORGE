//! What a person sees when the launcher cannot start (EPIC-040 TASK-842).
//!
//! The release launcher has no terminal, so a failure that only reaches stderr would be silent.
//! [`report`] maps each failure to its exit code, its error code (only where one exists) and a
//! fixed sentence. A sentence never holds the detail of an error or the text of an argument,
//! because both can contain a path. The same text goes to the window, the fallback file and
//! stderr, and an output that cannot be written never stops the others. `main` only calls these
//! functions.

use std::fs::OpenOptions;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use slint::ComponentHandle;

use reforgeon_core::removed_env::{self, RemovedVariables};
use reforgeon_core::{CoreError, HasErrorCode};

use crate::args::UsageError;
use crate::ui::{AppWindow, StartupWindow, Ui};

/// Name of the file written when no window can be created at all, in the temporary directory.
pub const FALLBACK_NAME: &str = "reforgeon-startup-error.txt";

/// An early exit of `main` that a double click, or a shortcut with arguments, can reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
	/// The command line or the environment cannot be used.
	Usage,
	/// The core could not open the data directory; `code` is the registered code of the error.
	Core { code: Option<&'static str> },
	/// A removed environment variable is set (`RF-CFG-002`, ADR-0019). Only which ones are set is
	/// kept: never a value.
	RemovedVariables { data_dir: bool, offline: bool },
	/// The application window could not be created.
	Window,
	/// The window was created and its event loop failed.
	EventLoop,
}

impl Failure {
	/// A usage error. The error's text can hold an argument, so only the kind is kept.
	#[must_use]
	pub fn from_usage(_error: &UsageError) -> Self {
		Self::Usage
	}

	/// A removed variable that is set. Only the names are kept, never the values.
	#[must_use]
	pub fn from_removed(found: &RemovedVariables) -> Self {
		Self::RemovedVariables {
			data_dir: found.data_dir(),
			offline: found.offline(),
		}
	}

	/// A core error. Its detail can hold a path, so only the registered code is kept.
	#[must_use]
	pub fn from_core(error: &CoreError) -> Self {
		Self::Core { code: error.code() }
	}
}

/// Stops the start when a removed variable is set. It asks the injected reader only whether a name
/// is set, so it runs before any folder is chosen, opened, created or migrated.
///
/// # Errors
/// [`Failure::RemovedVariables`] when `REFORGE_DATA_DIR` or `REFORGE_OFFLINE` is set.
pub fn check_removed(is_set: &dyn Fn(&str) -> bool) -> Result<(), Failure> {
	removed_env::check(is_set).map_err(|found| Failure::from_removed(&found))
}

/// What `main` shows and returns for one failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
	/// The process exit code; it does not depend on how the failure is shown.
	pub exit_code: u8,
	pub code: Option<&'static str>,
	pub text: &'static str,
}

impl Report {
	/// The line under the sentence: `Error code: RF-...`, or empty when there is no code.
	#[must_use]
	pub fn code_line(&self) -> String {
		self.code
			.map_or_else(String::new, |c| format!("Error code: {c}"))
	}

	/// The whole text: the window shows it, and the fallback file holds exactly this.
	#[must_use]
	pub fn shown(&self) -> String {
		match self.code {
			Some(_) => format!("{}\n{}\n", self.text, self.code_line()),
			None => format!("{}\n", self.text),
		}
	}
}

/// Maps a failure to its report. Exit codes are those of the launcher before this change.
#[must_use]
pub fn report(failure: &Failure) -> Report {
	match failure {
		Failure::Usage => Report {
			exit_code: 2,
			code: None,
			text: "REFORGEON did not understand how it was started. Start it again from its icon, without a file or options.",
		},
		Failure::Core { code } => Report {
			exit_code: 1,
			code: *code,
			text: core_text(*code),
		},
		Failure::RemovedVariables { data_dir, offline } => Report {
			exit_code: 2,
			code: Some(removed_env::CODE),
			text: match (*data_dir, *offline) {
				(true, true) => {
					"REFORGEON no longer reads the environment variables REFORGE_DATA_DIR and REFORGE_OFFLINE. REFORGEON_DATA_DIR and REFORGEON_OFFLINE replace them. Remove REFORGE_DATA_DIR and REFORGE_OFFLINE from your environment, then start REFORGEON again."
				}
				(true, false) => {
					"REFORGEON no longer reads the environment variable REFORGE_DATA_DIR. REFORGEON_DATA_DIR replaces it. Remove REFORGE_DATA_DIR from your environment, then start REFORGEON again."
				}
				_ => {
					"REFORGEON no longer reads the environment variable REFORGE_OFFLINE. REFORGEON_OFFLINE replaces it. Remove REFORGE_OFFLINE from your environment, then start REFORGEON again."
				}
			},
		},
		Failure::Window => Report {
			exit_code: 1,
			code: None,
			text: "REFORGEON could not open its window. Check that the graphics driver is installed and up to date.",
		},
		Failure::EventLoop => Report {
			exit_code: 1,
			code: None,
			text: "REFORGEON stopped because its window failed. Check that the graphics driver is installed and up to date, then start REFORGEON again.",
		},
	}
}

fn core_text(code: Option<&str>) -> &'static str {
	match code {
		Some("RF-LIB-003") => {
			"A file of your library was written by a newer version of REFORGEON, or it is damaged. Update REFORGEON, or restore your data from a copy."
		}
		Some("RF-CFG-003") => {
			"A settings file could not be read. Repair or remove the file, then start REFORGEON again."
		}
		Some("RF-CFG-002") => {
			"A setting or an environment variable has a value that REFORGEON cannot use. Correct it, then start REFORGEON again."
		}
		Some("RF-IO-003") => {
			"There is no free space left for REFORGEON's data. Free some space on the drive, then start REFORGEON again."
		}
		Some(c) if c.starts_with("RF-IO-") => {
			"REFORGEON cannot use its data folder. Check that the drive is connected and that you can write to it, then start REFORGEON again."
		}
		_ => {
			"REFORGEON could not open its data. Start it again. If this repeats, restart the computer."
		}
	}
}

/// One of the core's notices as a sentence: they are lower case clauses, and the migration notice
/// can start with `warning:`, which the notice title already says.
fn sentence(raw: &str) -> String {
	let text = raw.trim();
	let text = text.strip_prefix("warning:").map_or(text, str::trim_start);
	let mut chars = text.chars();
	let mut out: String = chars
		.next()
		.map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect());
	if !out.ends_with(['.', '!', '?']) {
		out.push('.');
	}
	out
}

/// Joins the warnings of the launch and the migration notice into one message of sentences,
/// because the launcher has one notice slot. `None` when there is nothing to say.
#[must_use]
pub fn join_notice(warnings: &[String], migration: Option<&str>) -> Option<String> {
	let parts: Vec<String> = warnings
		.iter()
		.map(String::as_str)
		.chain(migration)
		.filter(|p| !p.trim().is_empty())
		.map(sentence)
		.collect();
	(!parts.is_empty()).then(|| parts.join("\n"))
}

/// Puts a report into a start-up window.
pub fn fill(window: &StartupWindow, report: &Report, theme: &str) {
	window.set_message(report.text.into());
	window.set_code_line(report.code_line().into());
	window.set_theme(theme.into());
}

/// Shows the report in a window and returns when the person closes it.
///
/// # Errors
/// The platform error when the window cannot be created or run.
pub fn show(report: &Report, theme: &str) -> Result<(), slint::PlatformError> {
	let window = StartupWindow::new()?;
	fill(&window, report, theme);
	let weak = window.as_weak();
	window.on_closed(move || {
		if let Some(w) = weak.upgrade() {
			// A window that cannot be hidden is already gone.
			let _ = w.hide();
		}
	});
	window.run()
}

/// Puts the joined warnings of the launch into the one notice slot of the application window.
///
/// The controller may already have put an error there (for example a library that could not be
/// listed); that notice keeps its title and its kind, and the warnings are added under its text.
/// Showing the same text twice changes nothing.
pub fn show_notice(window: &AppWindow, text: &str) {
	let ui = window.global::<Ui>();
	if ui.get_notice_title().is_empty() {
		ui.set_notice_title("Start-up".into());
		ui.set_notice_message(text.into());
		ui.set_notice_danger(false);
		return;
	}
	let current = ui.get_notice_message();
	if !current.contains(text) {
		ui.set_notice_message(format!("{current}\n{text}").into());
	}
}

/// Writes the report to [`FALLBACK_NAME`] in `dir`, replacing an earlier file or link without
/// following it. The file holds the text and nothing else.
///
/// The text goes to a new file with its own name first. A rename then puts it in place: it
/// replaces a link itself, and starts that fail together never see or leave half a report.
///
/// # Errors
/// The I/O error when the file cannot be created or put in place.
pub fn write_fallback(dir: &Path, report: &Report) -> io::Result<PathBuf> {
	static COUNTER: AtomicU32 = AtomicU32::new(0);
	let path = dir.join(FALLBACK_NAME);
	let n = COUNTER.fetch_add(1, Ordering::Relaxed);
	let staged = dir.join(format!("{FALLBACK_NAME}.{}-{n}.tmp", std::process::id()));
	create_fallback(&staged, report)?;
	let result = std::fs::rename(&staged, &path);
	if result.is_err() {
		let _ = std::fs::remove_file(&staged);
	}
	result.map(|()| path)
}

/// The first step of [`write_fallback`]: refuses anything that is at `path`, also a link that
/// leads nowhere, and removes the file again when its text cannot be written.
///
/// # Errors
/// The I/O error when something is at `path` or the file cannot be written.
pub fn create_fallback(path: &Path, report: &Report) -> io::Result<()> {
	let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
	let written = file.write_all(report.shown().as_bytes());
	drop(file);
	if written.is_err() {
		let _ = std::fs::remove_file(path);
	}
	written
}

/// Writes the report to stderr and shows it; if no window can be created, writes it to the
/// temporary directory.
pub fn announce(report: &Report, theme: &str) {
	announce_with(report, &mut io::stderr(), &std::env::temp_dir(), |r| {
		show(r, theme).is_ok()
	});
}

/// [`announce`] with its three outputs chosen by the caller. `show` is true when the person saw
/// the report.
pub fn announce_with(
	report: &Report,
	err: &mut dyn io::Write,
	dir: &Path,
	show: impl FnOnce(&Report) -> bool,
) {
	// A lost line is not an error here: the window and the file are tried anyway.
	say(
		err,
		&format!("reforgeon-app: {}", report.shown().trim_end()),
	);
	if !show(report) && write_fallback(dir, report).is_err() {
		// Not the reason: a system error can hold a path or a name.
		say(
			err,
			"reforgeon-app: the start-up error could not be shown in a window or saved",
		);
	}
}

/// Writes one line and returns whether it was written. Unlike `println!` and `eprintln!`, an
/// output that cannot be written, such as a closed pipe, is not a panic.
pub fn say(out: &mut dyn io::Write, line: &str) -> bool {
	writeln!(out, "{line}").and_then(|()| out.flush()).is_ok()
}
