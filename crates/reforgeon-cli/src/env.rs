//! Resolution of the data directory, offline mode and log filter from flags and environment.
//!
//! Everything here is a pure function over an injected [`Environment`] and [`Platform`], so tests
//! never touch the real process environment. An empty variable counts as unset.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

pub use reforgeon_core::data_dir::Platform;
use reforgeon_core::data_dir::{self as core_dir, LocateError, Location};
use reforgeon_core::removed_env::{self, RemovedVariables};

use crate::args::GlobalFlags;

/// A snapshot of environment variables. An empty value counts as not set.
///
/// The removed variables of ADR-0019 are looked at when the snapshot is made, because a value
/// that is not valid Unicode is not in `vars` but still counts as set.
#[derive(Debug, Default, Clone)]
pub struct Environment {
	vars: HashMap<String, String>,
	removed: Option<RemovedVariables>,
}

impl Environment {
	/// Captures the process environment; variables that are not valid Unicode are skipped, except
	/// that a removed variable with such a value is still recorded as set.
	#[must_use]
	pub fn from_process() -> Self {
		let mut env = Self::from_map(
			std::env::vars_os()
				.filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
				.collect(),
		);
		env.removed = removed_env::check_process().err();
		env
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
		let removed =
			removed_env::check(&|name| vars.get(name).is_some_and(|v| !v.is_empty())).err();
		Self { vars, removed }
	}

	/// Value of a project variable (`REFORGEON_X`). An empty value counts as unset. The old
	/// `REFORGE_X` spelling is not read.
	fn get_project(&self, name: &str) -> Option<String> {
		self.vars.get(name).filter(|v| !v.is_empty()).cloned()
	}

	/// The error for a removed variable that is set (`RF-CFG-002`), which stops the program.
	fn removed_error(&self) -> Option<EnvError> {
		self.removed.map(|found| EnvError::invalid(found.message()))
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
	/// True for `--data-dir` and `REFORGEON_DATA_DIR`: such a directory is never migrated.
	pub data_dir_explicit: bool,
	/// Only the `--offline` flag; the core reads `REFORGEON_OFFLINE` itself so it can report the
	/// source (`flag` or `env`).
	pub offline: bool,
	pub log: LogFilter,
}

/// Data directory: `--data-dir`, then `REFORGEON_DATA_DIR`, then the platform default. The choice
/// is made by `reforgeon-core`, the same code the launcher uses.
///
/// # Errors
/// [`EnvError`] when no data directory can be determined.
pub fn data_dir(
	flag: Option<&PathBuf>,
	env: &Environment,
	platform: Platform,
) -> Result<PathBuf, EnvError> {
	locate(flag, env, platform).map(|location| location.path)
}

fn locate(
	flag: Option<&PathBuf>,
	env: &Environment,
	platform: Platform,
) -> Result<Location, EnvError> {
	// First of all, before anything is chosen: a removed variable that is set stops the program.
	if let Some(error) = env.removed_error() {
		return Err(error);
	}
	let get = |key: &str| env.vars.get(key).cloned();
	let location =
		core_dir::locate(flag.map(PathBuf::as_path), &get, platform).map_err(|e| match e {
			LocateError::EmptyFlag => EnvError::usage(e.to_string()),
			LocateError::MissingBase(_) => EnvError::invalid(e.to_string()),
		})?;
	Ok(location)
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
	let location = locate(flags.data_dir.as_ref(), env, platform)?;
	Ok(Resolved {
		data_dir: location.path,
		data_dir_explicit: location.explicit,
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
			Ok(PathBuf::from("C:\\Users\\u\\AppData\\Local").join("reforgeon"))
		);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("/home/u").join(".local/share/reforgeon"))
		);
		assert_eq!(
			data_dir(None, &e, Platform::MacOs),
			Ok(PathBuf::from("/home/u").join("Library/Application Support/reforgeon"))
		);
	}

	#[test]
	fn linux_prefers_an_absolute_xdg_data_home() {
		let e = env(&[("XDG_DATA_HOME", "/data"), ("HOME", "/home/u")]);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("/data").join("reforgeon"))
		);
		let e = env(&[("XDG_DATA_HOME", "relative"), ("HOME", "/home/u")]);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("/home/u").join(".local/share/reforgeon"))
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
			Ok(PathBuf::from("/h").join(".local/share/reforgeon"))
		);
	}

	#[test]
	fn removed_names_are_never_read_as_values() {
		let e = env(&[
			("REFORGE_LOG", "warn"),
			("REFORGEON_OFFLINE", "1"),
			("HOME", "/h"),
		]);
		// `REFORGE_LOG` is ignored: the level stays the default.
		assert_eq!(log_filter(false, &e).map(|f| f.default), Ok(LogLevel::Info));
		assert_eq!(offline_from_env(&e), Ok(true));
		let e = env(&[("REFORGE_LOG", "not-a-level"), ("HOME", "/h")]);
		assert!(log_filter(false, &e).is_ok());
	}

	#[test]
	fn a_removed_variable_stops_the_resolution_before_anything_is_chosen() {
		let flags = GlobalFlags {
			data_dir: Some(PathBuf::from("dd")),
			offline: true,
			..GlobalFlags::default()
		};
		let cases: [&[(&str, &str)]; 8] = [
			&[("REFORGE_OFFLINE", "1")],
			&[("REFORGE_OFFLINE", "0")],
			&[("REFORGE_OFFLINE", "false")],
			&[("REFORGE_OFFLINE", " ")],
			&[("REFORGE_DATA_DIR", "somewhere")],
			&[("REFORGE_OFFLINE", "1"), ("REFORGEON_OFFLINE", "1")],
			&[("REFORGE_DATA_DIR", "x"), ("REFORGEON_DATA_DIR", "y")],
			&[("REFORGE_DATA_DIR", "x"), ("REFORGE_OFFLINE", "1")],
		];
		for pairs in cases {
			let mut all = pairs.to_vec();
			all.push(("HOME", "/h"));
			let e = env(&all);
			for with_flags in [&flags, &GlobalFlags::default()] {
				let err = resolve(with_flags, &e, Platform::Linux).unwrap_err();
				assert_eq!(err.code, "RF-CFG-002", "{pairs:?}");
				assert!(err.message.contains("no longer reads"), "{err}");
				assert!(!err.message.contains("somewhere"), "no value: {err}");
			}
			assert!(data_dir(None, &e, Platform::Linux).is_err(), "{pairs:?}");
		}
	}

	#[test]
	fn both_removed_variables_are_named_in_one_error() {
		let e = env(&[
			("REFORGE_DATA_DIR", "x"),
			("REFORGE_OFFLINE", "1"),
			("HOME", "/h"),
		]);
		let err = data_dir(None, &e, Platform::Linux).unwrap_err();
		for name in [
			"REFORGE_DATA_DIR",
			"REFORGE_OFFLINE",
			"REFORGEON_DATA_DIR",
			"REFORGEON_OFFLINE",
		] {
			assert!(err.message.contains(name), "{err}");
		}
	}

	#[test]
	fn an_empty_removed_variable_counts_as_not_set() {
		let e = env(&[
			("REFORGE_OFFLINE", ""),
			("REFORGE_DATA_DIR", ""),
			("HOME", "/h"),
		]);
		assert!(resolve(&GlobalFlags::default(), &e, Platform::Linux).is_ok());
	}

	#[test]
	fn the_new_data_dir_name_is_used_when_no_old_name_is_set() {
		let e = env(&[("REFORGEON_DATA_DIR", "new-dir"), ("HOME", "/h")]);
		assert_eq!(
			data_dir(None, &e, Platform::Linux),
			Ok(PathBuf::from("new-dir"))
		);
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
			Ok(PathBuf::from("/h/.local/share/reforgeon"))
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
