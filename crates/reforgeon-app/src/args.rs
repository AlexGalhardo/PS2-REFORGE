//! Launch options of `reforgeon-app` (SDD-000 section 6): `--data-dir`, `--offline`,
//! `--reduced-motion`, and nothing else.

use std::cell::RefCell;
use std::path::PathBuf;

/// What the command line and the environment say.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Args {
	pub data_dir: PathBuf,
	/// True for `--data-dir` and `REFORGEON_DATA_DIR`: such a directory is never migrated.
	pub data_dir_explicit: bool,
	pub offline: bool,
	pub reduced_motion: bool,
	/// Warnings about deprecated environment variable names that were read; the caller shows them.
	pub warnings: Vec<String>,
}

/// A usage error, printed with the exit code 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

impl std::fmt::Display for UsageError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for UsageError {}

/// True when the only argument is `--version`: the app prints its version and exits without
/// opening the data directory or a window. Release checks (EPIC-017) and the update sanity check
/// (EPIC-023) rely on it. Combined with any other argument it is a usage error in [`parse`].
#[must_use]
pub fn is_version_request(args: &[String]) -> bool {
	matches!(args, [only] if only == "--version")
}

/// The line `--version` prints.
#[must_use]
pub fn version_line() -> String {
	format!("reforgeon-app {}", env!("CARGO_PKG_VERSION"))
}

/// The arguments as text. `std::env::args` would panic on one that is not valid Unicode, before
/// any window exists.
///
/// # Errors
/// [`UsageError`] when one is not valid Unicode.
pub fn to_text<I: IntoIterator<Item = std::ffi::OsString>>(
	raw: I,
) -> Result<Vec<String>, UsageError> {
	raw.into_iter()
		.map(|a| {
			a.into_string()
				.map_err(|_| UsageError("an argument is not valid Unicode".to_owned()))
		})
		.collect()
}

/// Parses `args` (without the program name). `env` reads one environment variable.
///
/// The data directory follows the command line: `--data-dir`, then `REFORGEON_DATA_DIR`, then
/// the platform default (`LOCALAPPDATA`, `XDG_DATA_HOME` or `HOME`).
///
/// # Errors
/// [`UsageError`] for an unknown option, a missing or empty value, or no data directory.
pub fn parse<I, F>(args: I, env: F) -> Result<Args, UsageError>
where
	I: IntoIterator<Item = String>,
	F: Fn(&str) -> Option<String>,
{
	// An empty variable counts as unset, as in the command line (`reforgeon-cli` env.rs): an empty
	// `REFORGEON_DATA_DIR`, `LOCALAPPDATA` or `HOME` must not put the data directory in the
	// current working directory.
	// The deprecated `REFORGE_` spelling is read when the new one is unset (ADR-0019).
	let raw_env = env;
	let warnings = RefCell::new(Vec::<String>::new());
	let env = |k: &str| -> Option<String> {
		let found = reforgeon_core::env_fallback::lookup(&raw_env, k)?;
		if let Some(warning) = found.warning {
			let mut seen = warnings.borrow_mut();
			if !seen.contains(&warning) {
				seen.push(warning);
			}
		}
		Some(found.value)
	};
	let mut data_dir: Option<PathBuf> = None;
	let mut offline = false;
	let mut reduced = false;
	let mut it = args.into_iter();
	while let Some(arg) = it.next() {
		let (flag, inline) = match arg.split_once('=') {
			Some((f, v)) if f.starts_with("--") => (f.to_owned(), Some(v.to_owned())),
			_ => (arg.clone(), None),
		};
		match flag.as_str() {
			"--data-dir" => {
				let value = inline
					.or_else(|| it.next())
					.filter(|v| !v.is_empty())
					.ok_or_else(|| {
						UsageError("--data-dir requires a non-empty value".to_owned())
					})?;
				data_dir = Some(PathBuf::from(value));
			}
			"--offline" if inline.is_none() => offline = true,
			"--reduced-motion" if inline.is_none() => reduced = true,
			_ => return Err(UsageError(format!("unknown argument: {arg}"))),
		}
	}
	let location = reforgeon_core::data_dir::locate(
		data_dir.as_deref(),
		&raw_env,
		reforgeon_core::data_dir::Platform::current(),
	)
	.map_err(|e| UsageError(e.to_string()))?;
	for warning in &location.warnings {
		let mut seen = warnings.borrow_mut();
		if !seen.contains(warning) {
			seen.push(warning.clone());
		}
	}
	let reduced_motion =
		reduced || env("REFORGEON_REDUCED_MOTION").is_some_and(|v| !v.is_empty() && v != "0");
	// The core reads and checks the value itself; this only records the warning of the old name.
	let _ = env("REFORGEON_OFFLINE");
	Ok(Args {
		data_dir: location.path,
		data_dir_explicit: location.explicit,
		offline,
		reduced_motion,
		warnings: warnings.into_inner(),
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn run(args: &[&str], vars: &[(&str, &str)]) -> Result<Args, UsageError> {
		let vars: Vec<(String, String)> = vars
			.iter()
			.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
			.collect();
		parse(args.iter().map(|s| (*s).to_owned()), |k| {
			vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
		})
	}

	#[test]
	fn env_fallback_the_old_offline_variable_warns_too() {
		let warnings = |vars: &[(&str, &str)]| {
			let mut all = vec![("REFORGEON_DATA_DIR", "d")];
			all.extend_from_slice(vars);
			run(&[], &all).unwrap_or_default().warnings
		};
		let old = warnings(&[("REFORGE_OFFLINE", "1")]);
		assert_eq!(old.len(), 1, "{old:?}");
		assert!(old[0].contains("REFORGEON_OFFLINE"), "{old:?}");
		let both = [("REFORGEON_OFFLINE", "1"), ("REFORGE_OFFLINE", "0")];
		assert_eq!(warnings(&both), Vec::<String>::new());
	}

	#[test]
	fn env_fallback_old_names_are_read_with_one_warning_each() {
		let a = run(
			&[],
			&[("REFORGE_DATA_DIR", "old"), ("REFORGE_REDUCED_MOTION", "1")],
		)
		.unwrap_or_default();
		assert_eq!(a.data_dir, PathBuf::from("old"));
		assert!(a.reduced_motion);
		assert_eq!(a.warnings.len(), 2, "{:?}", a.warnings);
		let b = run(
			&[],
			&[("REFORGEON_DATA_DIR", "new"), ("REFORGE_DATA_DIR", "old")],
		)
		.unwrap_or_default();
		assert_eq!(b.data_dir, PathBuf::from("new"));
		assert_eq!(b.warnings, Vec::<String>::new());
	}

	#[test]
	fn flags_and_environment() {
		let a = run(&["--data-dir", "d", "--offline", "--reduced-motion"], &[]).unwrap_or_default();
		assert_eq!(a.data_dir, PathBuf::from("d"));
		assert!(a.offline && a.reduced_motion);
		let b = run(&["--data-dir=x=y"], &[("REFORGEON_REDUCED_MOTION", "1")]).unwrap_or_default();
		assert_eq!(b.data_dir, PathBuf::from("x=y"));
		assert!(b.reduced_motion && !b.offline);
		let c = run(&["--data-dir=d"], &[("REFORGEON_REDUCED_MOTION", "0")]).unwrap_or_default();
		assert!(!c.reduced_motion);
		let d = run(&[], &[("REFORGEON_DATA_DIR", "e")]).unwrap_or_default();
		assert_eq!(d.data_dir, PathBuf::from("e"));
	}

	#[test]
	fn version_is_a_request_only_on_its_own() {
		let one = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
		assert!(is_version_request(&one(&["--version"])));
		assert!(!is_version_request(&one(&[])));
		assert!(!is_version_request(&one(&["--version", "--offline"])));
		assert!(run(&["--version", "--offline"], &[("REFORGEON_DATA_DIR", "e")]).is_err());
		assert_eq!(
			version_line(),
			format!("reforgeon-app {}", env!("CARGO_PKG_VERSION"))
		);
	}

	#[test]
	fn rejects_everything_else() {
		assert!(run(&["--verbose"], &[("REFORGEON_DATA_DIR", "e")]).is_err());
		assert!(run(&["--data-dir"], &[]).is_err());
		assert!(run(&["--data-dir="], &[]).is_err());
		assert!(run(&["--offline=1", "--data-dir=d"], &[]).is_err());
		assert!(run(&["game.iso"], &[("REFORGEON_DATA_DIR", "e")]).is_err());
	}

	#[test]
	fn an_empty_variable_is_unset_and_never_the_working_directory() {
		let home = if cfg!(windows) {
			"LOCALAPPDATA"
		} else {
			"HOME"
		};
		let a = run(&[], &[("REFORGEON_DATA_DIR", ""), (home, "h")]).unwrap_or_default();
		assert!(a.data_dir.starts_with("h"), "{:?}", a.data_dir);
		assert!(a.data_dir.ends_with("reforgeon"), "{:?}", a.data_dir);
		assert!(run(&[], &[("REFORGEON_DATA_DIR", ""), (home, "")]).is_err());
		let b = run(
			&[],
			&[
				("REFORGEON_DATA_DIR", "e"),
				("REFORGEON_REDUCED_MOTION", ""),
			],
		)
		.unwrap_or_default();
		assert!(!b.reduced_motion);
	}
}
