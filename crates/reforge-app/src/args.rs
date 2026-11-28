//! Launch options of `reforge-app` (SDD-000 section 6): `--data-dir`, `--offline`,
//! `--reduced-motion`, and nothing else.

use std::path::PathBuf;

/// What the command line and the environment say.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Args {
	pub data_dir: PathBuf,
	pub offline: bool,
	pub reduced_motion: bool,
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

/// Parses `args` (without the program name). `env` reads one environment variable.
///
/// The data directory follows the command line: `--data-dir`, then `REFORGE_DATA_DIR`, then
/// the platform default (`LOCALAPPDATA`, `XDG_DATA_HOME` or `HOME`).
///
/// # Errors
/// [`UsageError`] for an unknown option, a missing or empty value, or no data directory.
pub fn parse<I, F>(args: I, env: F) -> Result<Args, UsageError>
where
	I: IntoIterator<Item = String>,
	F: Fn(&str) -> Option<String>,
{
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
	let data_dir = match data_dir {
		Some(dir) => dir,
		None => default_data_dir(&env)?,
	};
	let reduced_motion =
		reduced || env("REFORGE_REDUCED_MOTION").is_some_and(|v| !v.is_empty() && v != "0");
	Ok(Args {
		data_dir,
		offline,
		reduced_motion,
	})
}

fn default_data_dir<F: Fn(&str) -> Option<String>>(env: &F) -> Result<PathBuf, UsageError> {
	const APP_DIR: &str = "ps2-reforge";
	if let Some(dir) = env("REFORGE_DATA_DIR") {
		return Ok(PathBuf::from(dir));
	}
	let need = |var: &str| {
		env(var).map(PathBuf::from).ok_or_else(|| {
			UsageError(format!(
				"cannot choose a data directory: {var} is not set; pass --data-dir or set REFORGE_DATA_DIR"
			))
		})
	};
	if cfg!(windows) {
		Ok(need("LOCALAPPDATA")?.join(APP_DIR))
	} else if cfg!(target_os = "macos") {
		Ok(need("HOME")?
			.join("Library")
			.join("Application Support")
			.join(APP_DIR))
	} else {
		match env("XDG_DATA_HOME") {
			Some(base) if base.starts_with('/') => Ok(PathBuf::from(base).join(APP_DIR)),
			_ => Ok(need("HOME")?.join(".local").join("share").join(APP_DIR)),
		}
	}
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
	fn flags_and_environment() {
		let a = run(&["--data-dir", "d", "--offline", "--reduced-motion"], &[]).unwrap_or_default();
		assert_eq!(a.data_dir, PathBuf::from("d"));
		assert!(a.offline && a.reduced_motion);
		let b = run(&["--data-dir=x=y"], &[("REFORGE_REDUCED_MOTION", "1")]).unwrap_or_default();
		assert_eq!(b.data_dir, PathBuf::from("x=y"));
		assert!(b.reduced_motion && !b.offline);
		let c = run(&["--data-dir=d"], &[("REFORGE_REDUCED_MOTION", "0")]).unwrap_or_default();
		assert!(!c.reduced_motion);
		let d = run(&[], &[("REFORGE_DATA_DIR", "e")]).unwrap_or_default();
		assert_eq!(d.data_dir, PathBuf::from("e"));
	}

	#[test]
	fn rejects_everything_else() {
		assert!(run(&["--verbose"], &[("REFORGE_DATA_DIR", "e")]).is_err());
		assert!(run(&["--data-dir"], &[]).is_err());
		assert!(run(&["--data-dir="], &[]).is_err());
		assert!(run(&["--offline=1", "--data-dir=d"], &[]).is_err());
		assert!(run(&["game.iso"], &[("REFORGE_DATA_DIR", "e")]).is_err());
	}
}
