//! Resolution of the data directory, offline mode and log filter from flags and environment.
//!
//! Everything here is a pure function over an injected [`Environment`] and [`Platform`], so tests
//! never touch the real process environment. An empty variable counts as unset.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::path::PathBuf;

use crate::args::GlobalFlags;

/// Operating system family, for platform defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
	Windows,
	Linux,
	MacOs,
}

impl Platform {
	/// The platform this binary was built for. Other targets use the Linux layout.
	#[must_use]
	pub fn current() -> Self {
		if cfg!(windows) {
			Self::Windows
		} else if cfg!(target_os = "macos") {
			Self::MacOs
		} else {
			Self::Linux
		}
	}
}

/// A snapshot of environment variables, with the warnings of deprecated spellings read so far.
#[derive(Debug, Default, Clone)]
pub struct Environment {
	vars: HashMap<String, String>,
	warnings: RefCell<BTreeSet<String>>,
}

impl Environment {
	/// Captures the process environment; variables that are not valid Unicode are skipped.
	#[must_use]
	pub fn from_process() -> Self {
		Self::from_map(
			std::env::vars_os()
				.filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
				.collect(),
		)
	}

	/// Builds an environment from pairs, for tests and embedding.
	#[must_use]
	pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
		Self::from_map(
			pairs
				.into_iter()
				.map(|(k, v)| (k.to_owned(), v.to_owned()))
				.collect(),
		)
	}

	fn from_map(vars: HashMap<String, String>) -> Self {
		Self {
			vars,
			warnings: RefCell::new(BTreeSet::new()),
		}
	}

	/// Value of a system variable such as `HOME`; `None` when unset or empty.
	fn get(&self, key: &str) -> Option<&str> {
		self.vars
			.get(key)
			.map(String::as_str)
			.filter(|v| !v.is_empty())
	}

	/// Value of a project variable (`REFORGEON_X`), falling back to its deprecated spelling.
	/// A fallback records its warning once; see [`Environment::take_warnings`].
	fn get_project(&self, name: &str) -> Option<String> {
		let found = reforgeon_core::env_fallback::lookup(&|key| self.vars.get(key).cloned(), name)?;
		if let Some(warning) = found.warning {
			self.warnings.borrow_mut().insert(warning);
		}
		Some(found.value)
	}

	/// The warnings of the deprecated variables read so far, each once, in a stable order.
	#[must_use]
	pub fn take_warnings(&self) -> Vec<String> {
		std::mem::take(&mut *self.warnings.borrow_mut())
			.into_iter()
			.collect()
	}
}

/// An invalid environment value or an environment that cannot give a default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvError {
	/// Registry code: `RF-CFG-002` for an environment value, `RF-CFG-004` for an empty flag.
	pub code: &'static str,
	pub message: String,
}

impl EnvError {
	fn invalid(message: String) -> Self {
		Self {
			code: "RF-CFG-002",
			message,
		}
	}
}

impl EnvError {
	fn usage(message: String) -> Self {
		Self {
			code: crate::args::UsageError::CODE,
			message,
		}
	}
}

impl fmt::Display for EnvError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.message)
	}
}

/// Log severity, ordered from quietest to most verbose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
	Error,
	Warn,
	Info,
	Debug,
	Trace,
}

impl LogLevel {
	fn parse(raw: &str) -> Option<Self> {
		Some(match raw {
			"error" => Self::Error,
			"warn" => Self::Warn,
			"info" => Self::Info,
			"debug" => Self::Debug,
			"trace" => Self::Trace,
			_ => return None,
		})
	}
}

/// Log verbosity: a default level plus per-target overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogFilter {
	pub default: LogLevel,
	pub targets: Vec<(String, LogLevel)>,
}

impl LogFilter {
	/// Parses a `REFORGEON_LOG` value: a level, or comma-separated `level` and `target=level`
	/// directives. The last bare level wins.
	fn parse(raw: &str) -> Result<Self, EnvError> {
		let bad = |why: &str| EnvError::invalid(format!("REFORGEON_LOG: {why}: '{raw}'"));
		let mut filter = Self {
			default: LogLevel::Info,
			targets: Vec::new(),
		};
		for directive in raw.split(',') {
			match directive.split_once('=') {
				None => {
					filter.default =
						LogLevel::parse(directive).ok_or_else(|| bad("unknown level"))?;
				}
				Some((target, level)) => {
					let valid_target = !target.is_empty()
						&& target
							.chars()
							.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '-'));
					if !valid_target {
						return Err(bad("invalid target"));
					}
					let level = LogLevel::parse(level).ok_or_else(|| bad("unknown level"))?;
					filter.targets.push((target.to_owned(), level));
				}
			}
		}
		Ok(filter)
	}
}

/// Everything the dispatcher needs from flags and environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
	pub data_dir: PathBuf,
	/// Only the `--offline` flag; the core reads `REFORGEON_OFFLINE` itself so it can report the
	/// source (`flag` or `env`).
	pub offline: bool,
	pub log: LogFilter,
}

const APP_DIR: &str = "ps2-reforge";

/// Data directory: `--data-dir`, then `REFORGEON_DATA_DIR`, then the platform default.
///
/// # Errors
/// [`EnvError`] when no data directory can be determined.
pub fn data_dir(
	flag: Option<&PathBuf>,
	env: &Environment,
	platform: Platform,
) -> Result<PathBuf, EnvError> {
	if let Some(dir) = flag {
		// An empty path would silently mean the working directory (BUG-008).
		if dir.as_os_str().is_empty() {
			return Err(EnvError::usage(
				"--data-dir requires a non-empty value".to_owned(),
			));
		}
		return Ok(dir.clone());
	}
	if let Some(dir) = env.get_project("REFORGEON_DATA_DIR") {
		return Ok(PathBuf::from(dir));
	}
	let need = |var: &str| {
		env.get(var).map(PathBuf::from).ok_or_else(|| {
			EnvError::invalid(format!(
				"cannot choose a data directory: {var} is not set; pass --data-dir or set REFORGEON_DATA_DIR"
			))
		})
	};
	Ok(match platform {
		Platform::Windows => need("LOCALAPPDATA")?.join(APP_DIR),
		Platform::MacOs => need("HOME")?
			.join("Library")
			.join("Application Support")
			.join(APP_DIR),
		Platform::Linux => match env.get("XDG_DATA_HOME").map(PathBuf::from) {
			// The XDG specification says a relative path is invalid and shall be ignored. The check
			// is textual so that it gives the same answer on every host.
			Some(base) if base.to_string_lossy().starts_with('/') => base.join(APP_DIR),
			_ => need("HOME")?.join(".local").join("share").join(APP_DIR),
		},
	})
}

/// Checks `REFORGEON_OFFLINE` (`1`, `true`, `0`, `false`; empty counts as unset) and returns whether
/// it asks for offline mode. The value is validated even when `--offline` is given (SDD-050
/// D-14), so an invalid one is rejected before the data directory is touched.
///
/// # Errors
/// [`EnvError`] (`RF-CFG-002`) when `REFORGEON_OFFLINE` is not a boolean word.
pub fn offline_from_env(env: &Environment) -> Result<bool, EnvError> {
	match env.get_project("REFORGEON_OFFLINE").as_deref() {
		None | Some("0" | "false") => Ok(false),
		Some("1" | "true") => Ok(true),
		Some(other) => Err(EnvError::invalid(format!(
			"REFORGEON_OFFLINE must be 1, true, 0 or false, got '{other}'"
		))),
	}
}

/// Log filter from `REFORGEON_LOG` (default `info`); `--verbose` raises the default to `debug`.
///
/// # Errors
/// [`EnvError`] (`RF-CFG-002`) when `REFORGEON_LOG` is not a valid filter.
pub fn log_filter(verbose: bool, env: &Environment) -> Result<LogFilter, EnvError> {
	let mut filter = match env.get_project("REFORGEON_LOG") {
		Some(raw) => LogFilter::parse(&raw)?,
		None => LogFilter {
			default: LogLevel::Info,
			targets: Vec::new(),
		},
	};
	if verbose {
		filter.default = filter.default.max(LogLevel::Debug);
	}
	Ok(filter)
}

/// Resolves all three settings.
///
/// # Errors
/// [`EnvError`] for the first invalid environment value.
pub fn resolve(
	flags: &GlobalFlags,
	env: &Environment,
	platform: Platform,
) -> Result<Resolved, EnvError> {
	Ok(Resolved {
		data_dir: data_dir(flags.data_dir.as_ref(), env, platform)?,
		offline: {
			offline_from_env(env)?;
			flags.offline
		},
		log: log_filter(flags.verbose, env)?,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn env(pairs: &[(&str, &str)]) -> Environment {
		Environment::from_pairs(pairs.iter().copied())
	}

	#[test]
	fn platform_defaults() {
		let e = env(&[
			("LOCALAPPDATA", "C:\\Users\\u\\AppData\\Local"),
			("HOME", "/home/u"),
		]);
		assert_eq!(
			data_dir(None, &e, Platform::Windows),
			Ok(PathBuf::from("C:\\Users\\u\\AppData\\Local").join("ps2-reforge"))
		);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("/home/u").join(".local/share/ps2-reforge"))
		);
		assert_eq!(
			data_dir(None, &e, Platform::MacOs),
			Ok(PathBuf::from("/home/u").join("Library/Application Support/ps2-reforge"))
		);
	}

	#[test]
	fn linux_prefers_an_absolute_xdg_data_home() {
		let e = env(&[("XDG_DATA_HOME", "/data"), ("HOME", "/home/u")]);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("/data").join("ps2-reforge"))
		);
		let e = env(&[("XDG_DATA_HOME", "relative"), ("HOME", "/home/u")]);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("/home/u").join(".local/share/ps2-reforge"))
		);
	}

	#[test]
	fn data_dir_precedence_is_flag_then_environment_then_default() {
		let e = env(&[("REFORGEON_DATA_DIR", "from-env"), ("HOME", "/h")]);
		let flag = PathBuf::from("from-flag");
		assert_eq!(data_dir(Some(&flag), &e, Platform::Linux), Ok(flag));
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("from-env"))
		);
		let e = env(&[("REFORGEON_DATA_DIR", ""), ("HOME", "/h")]);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("/h").join(".local/share/ps2-reforge"))
		);
	}

	#[test]
	fn env_fallback_old_names_are_read_with_one_warning_each() {
		let e = env(&[
			("REFORGE_DATA_DIR", "old-dir"),
			("REFORGE_LOG", "warn"),
			("REFORGEON_OFFLINE", "1"),
			("HOME", "/h"),
		]);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("old-dir"))
		);
		// Reading a variable twice records its warning once.
		assert_eq!(log_filter(false, &e).map(|f| f.default), Ok(LogLevel::Warn));
		assert_eq!(log_filter(false, &e).map(|f| f.default), Ok(LogLevel::Warn));
		assert_eq!(offline_from_env(&e), Ok(true));
		let warnings = e.take_warnings();
		assert_eq!(warnings.len(), 2, "{warnings:?}");
		assert!(warnings.iter().any(|w| w.contains("REFORGE_DATA_DIR")));
		assert!(warnings.iter().any(|w| w.contains("REFORGE_LOG")));
		assert!(e.take_warnings().is_empty(), "taking clears them");
	}

	#[test]
	fn env_fallback_new_name_wins_and_does_not_warn() {
		let e = env(&[
			("REFORGEON_DATA_DIR", "new-dir"),
			("REFORGE_DATA_DIR", "old-dir"),
			("HOME", "/h"),
		]);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("new-dir"))
		);
		assert_eq!(e.take_warnings(), Vec::<String>::new());
	}

	#[test]
	fn the_flag_needs_no_environment_at_all() {
		let flag = PathBuf::from("d");
		assert_eq!(
			data_dir(Some(&flag), &Environment::default(), Platform::Windows),
			Ok(flag)
		);
	}

	#[test]
	fn missing_base_variable_is_a_configuration_error() {
		for platform in [Platform::Windows, Platform::Linux, Platform::MacOs] {
			let err = data_dir(None, &Environment::default(), platform).unwrap_err();
			assert_eq!(err.code, "RF-CFG-002");
			assert!(err.message.contains("--data-dir"), "{err}");
		}
	}

	#[test]
	fn offline_environment_values() {
		for (value, want) in [("1", true), ("true", true), ("0", false), ("false", false)] {
			let e = env(&[("REFORGEON_OFFLINE", value)]);
			assert_eq!(offline_from_env(&e), Ok(want), "{value}");
		}
		assert_eq!(offline_from_env(&Environment::default()), Ok(false));
		assert_eq!(
			offline_from_env(&env(&[("REFORGEON_OFFLINE", "")])),
			Ok(false)
		);
	}

	#[test]
	fn resolve_passes_only_the_flag_and_still_validates_the_environment() {
		let flags = |offline| GlobalFlags {
			offline,
			..GlobalFlags::default()
		};
		let on = env(&[("REFORGEON_OFFLINE", "1"), ("REFORGEON_DATA_DIR", "d")]);
		assert!(
			!resolve(&flags(false), &on, Platform::Linux)
				.unwrap()
				.offline
		);
		assert!(resolve(&flags(true), &on, Platform::Linux).unwrap().offline);
		let bad = env(&[("REFORGEON_OFFLINE", "maybe"), ("REFORGEON_DATA_DIR", "d")]);
		for f in [false, true] {
			let err = resolve(&flags(f), &bad, Platform::Linux).unwrap_err();
			assert_eq!(err.code, "RF-CFG-002");
		}
	}

	#[test]
	fn offline_rejects_other_values() {
		for value in ["yes", "TRUE", "2", " 1", "on"] {
			let err = offline_from_env(&env(&[("REFORGEON_OFFLINE", value)])).unwrap_err();
			assert_eq!(err.code, "RF-CFG-002", "{value}");
		}
	}

	#[test]
	fn log_default_levels_and_directives() {
		let default = log_filter(false, &Environment::default()).unwrap();
		assert_eq!(default.default, LogLevel::Info);
		assert_eq!(default.targets.len(), 0);
		for (raw, want) in [
			("error", LogLevel::Error),
			("warn", LogLevel::Warn),
			("info", LogLevel::Info),
			("debug", LogLevel::Debug),
			("trace", LogLevel::Trace),
		] {
			let f = log_filter(false, &env(&[("REFORGEON_LOG", raw)])).unwrap();
			assert_eq!(f.default, want);
		}
		let f = log_filter(
			false,
			&env(&[("REFORGEON_LOG", "warn,reforgeon_core::job=trace")]),
		)
		.unwrap();
		assert_eq!(f.default, LogLevel::Warn);
		assert_eq!(
			f.targets,
			[("reforgeon_core::job".to_owned(), LogLevel::Trace)]
		);
	}

	#[test]
	fn log_rejects_invalid_filters() {
		for raw in [
			"loud",
			"info,",
			",info",
			"=debug",
			"core=loud",
			"core=",
			"a b=debug",
			"INFO",
			"info,,debug",
		] {
			let err = log_filter(false, &env(&[("REFORGEON_LOG", raw)])).unwrap_err();
			assert_eq!(err.code, "RF-CFG-002", "{raw}");
		}
	}

	#[test]
	fn verbose_raises_the_default_to_debug_but_never_lowers_it() {
		let f = log_filter(true, &Environment::default()).unwrap();
		assert_eq!(f.default, LogLevel::Debug);
		let f = log_filter(true, &env(&[("REFORGEON_LOG", "error")])).unwrap();
		assert_eq!(f.default, LogLevel::Debug);
		let f = log_filter(true, &env(&[("REFORGEON_LOG", "trace")])).unwrap();
		assert_eq!(f.default, LogLevel::Trace);
		let f = log_filter(true, &env(&[("REFORGEON_LOG", "error,core=warn")])).unwrap();
		assert_eq!(f.targets, [("core".to_owned(), LogLevel::Warn)]);
	}

	#[test]
	fn empty_data_dir_flag_is_a_usage_error_but_empty_variable_falls_back() {
		let empty = PathBuf::new();
		let err = data_dir(Some(&empty), &env(&[("HOME", "/h")]), Platform::Linux).unwrap_err();
		assert_eq!(err.code, "RF-CFG-004");
		assert!(err.message.contains("--data-dir"), "{err}");
		assert_eq!(
			data_dir(
				None,
				&env(&[("REFORGEON_DATA_DIR", ""), ("HOME", "/h")]),
				Platform::Linux
			),
			Ok(PathBuf::from("/h/.local/share/ps2-reforge"))
		);
	}

	#[test]
	fn resolve_combines_the_three_settings() {
		let flags = GlobalFlags {
			offline: true,
			verbose: true,
			data_dir: Some(PathBuf::from("dd")),
			..GlobalFlags::default()
		};
		let r = resolve(&flags, &Environment::default(), Platform::Linux).unwrap();
		assert_eq!(r.data_dir, PathBuf::from("dd"));
		assert!(r.offline);
		assert_eq!(r.log.default, LogLevel::Debug);
	}

	#[test]
	fn process_environment_snapshot_and_platform_do_not_panic() {
		let _ = Environment::from_process();
		let _ = Platform::current();
	}
}
