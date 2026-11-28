//! Command-line parsing: global flags and the command tree.

use std::fmt;
use std::path::PathBuf;

use reforge_core::GameId;

pub const HELP: &str = "\
reforge - turn a PlayStation 2 disc image you own into a native program

USAGE:
    reforge [GLOBAL FLAGS] <COMMAND>

COMMANDS:
    identify <image>                      Print serial, region, version, boot executable and image hash
    analyze <image|GameId>                Produce analysis.json (level C2 evidence)
    library add|list|show|remove          Manage the library
    engine status|prepare|verify          Show, prepare or re-verify the pinned engine and toolchain
    build <GameId>                        Recompile through the engine
    run <GameId> [--build <BuildId>]      Start the built game
    report <GameId>                       Write the compatibility report
    config get|set|list                   Settings
    doctor                                Environment diagnosis and local diagnostic bundle

GLOBAL FLAGS:
    --json                 Machine-readable output (JSON Lines for events)
    --data-dir <path>      Data directory
    --offline              Never use the network
    --verbose              More output
    --quiet                Less output
    -h, --help             Print this help
    -V, --version          Print the version

EXIT CODES:
    0 success, 1 failure, 2 usage error, 10 invalid image, 11 unsupported image format,
    12 not a PS2 disc, 20 engine not prepared, 21 engine build failed, 22 engine run failed,
    30 I/O error, 40 cancelled, 50 network needed but disabled
";

#[derive(Debug, Default, PartialEq, Eq)]
// Independent on/off switches mirroring the CLI flags; an enum per flag would add nothing.
#[allow(clippy::struct_excessive_bools)]
pub struct GlobalFlags {
	pub json: bool,
	pub data_dir: Option<PathBuf>,
	pub offline: bool,
	pub verbose: bool,
	pub quiet: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Invocation {
	/// Command path, for example `library add`.
	pub command: String,
	pub args: Vec<String>,
	pub build: Option<String>,
	pub flags: GlobalFlags,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
	Version,
	Help,
	Command(Invocation),
}

#[derive(Debug, PartialEq, Eq)]
pub struct UsageError(String);

impl fmt::Display for UsageError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

fn usage<T>(msg: impl Into<String>) -> Result<T, UsageError> {
	Err(UsageError(msg.into()))
}

/// Parses the arguments after the program name.
pub fn parse(argv: &[String]) -> Result<Action, UsageError> {
	let mut flags = GlobalFlags::default();
	let mut build = None;
	let mut positional: Vec<&str> = Vec::new();
	let mut it = argv.iter();
	while let Some(arg) = it.next() {
		match arg.as_str() {
			"-h" | "--help" => return Ok(Action::Help),
			"-V" | "--version" => return Ok(Action::Version),
			"--json" => flags.json = true,
			"--offline" => flags.offline = true,
			"--verbose" => flags.verbose = true,
			"--quiet" => flags.quiet = true,
			"--data-dir" => match it.next() {
				Some(v) => flags.data_dir = Some(PathBuf::from(v)),
				None => return usage("--data-dir requires a value"),
			},
			"--build" => match it.next() {
				Some(v) => build = Some(v.clone()),
				None => return usage("--build requires a value"),
			},
			other if other.starts_with('-') && other.len() > 1 => {
				return usage(format!("unknown flag: {other}"));
			}
			other => positional.push(other),
		}
	}

	let Some((&name, rest)) = positional.split_first() else {
		return usage("no command given");
	};
	if build.is_some() && name != "run" {
		return usage("--build is only valid for 'run'");
	}

	let (path, cmd_args): (String, &[&str]) = match name {
		"identify" | "analyze" | "build" | "run" | "report" | "doctor" => {
			let want = usize::from(name != "doctor");
			check_arity(name, rest, want)?;
			if matches!(name, "build" | "run" | "report") {
				validate_game_id(rest[0])?;
			}
			(name.to_owned(), rest)
		}
		"library" => subcommand(
			name,
			rest,
			&[("add", 1), ("list", 0), ("show", 1), ("remove", 1)],
		)?,
		"engine" => subcommand(name, rest, &[("status", 0), ("prepare", 0), ("verify", 0)])?,
		"config" => subcommand(name, rest, &[("get", 1), ("set", 2), ("list", 0)])?,
		other => return usage(format!("unknown command: {other}")),
	};

	Ok(Action::Command(Invocation {
		command: path,
		args: cmd_args.iter().map(|s| (*s).to_owned()).collect(),
		build,
		flags,
	}))
}

fn check_arity(command: &str, args: &[&str], want: usize) -> Result<(), UsageError> {
	if args.len() == want {
		Ok(())
	} else {
		usage(format!(
			"'{command}' takes {want} argument(s), got {}",
			args.len()
		))
	}
}

fn validate_game_id(raw: &str) -> Result<(), UsageError> {
	raw.parse::<GameId>()
		.map(drop)
		.or_else(|e| usage(format!("{e} (expected a GameId such as SLUS-21672)")))
}

fn subcommand<'a>(
	name: &str,
	rest: &'a [&'a str],
	table: &[(&str, usize)],
) -> Result<(String, &'a [&'a str]), UsageError> {
	let names = table.iter().map(|(n, _)| *n).collect::<Vec<_>>().join("|");
	let Some((&sub, args)) = rest.split_first() else {
		return usage(format!("'{name}' needs a subcommand: {names}"));
	};
	let Some(&(_, want)) = table.iter().find(|(n, _)| *n == sub) else {
		return usage(format!(
			"unknown subcommand '{name} {sub}': expected {names}"
		));
	};
	check_arity(&format!("{name} {sub}"), args, want)?;
	Ok((format!("{name} {sub}"), args))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn p(args: &[&str]) -> Result<Action, UsageError> {
		parse(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
	}

	fn command(args: &[&str]) -> Invocation {
		match p(args).unwrap() {
			Action::Command(i) => i,
			other => panic!("expected command, got {other:?}"),
		}
	}

	#[test]
	fn version_and_help() {
		assert_eq!(p(&["--version"]), Ok(Action::Version));
		assert_eq!(p(&["-V"]), Ok(Action::Version));
		assert_eq!(p(&["--help"]), Ok(Action::Help));
		assert_eq!(p(&["build", "-h"]), Ok(Action::Help));
	}

	#[test]
	fn whole_command_tree_parses() {
		for (args, name) in [
			(&["identify", "disc.iso"][..], "identify"),
			(&["analyze", "SLUS-21672"], "analyze"),
			(&["library", "add", "disc.iso"], "library add"),
			(&["library", "list"], "library list"),
			(&["library", "show", "SLUS-21672"], "library show"),
			(&["library", "remove", "SLUS-21672"], "library remove"),
			(&["engine", "status"], "engine status"),
			(&["engine", "prepare"], "engine prepare"),
			(&["engine", "verify"], "engine verify"),
			(&["build", "SLUS-21672"], "build"),
			(&["run", "SLUS-21672"], "run"),
			(&["report", "SLUS-21672"], "report"),
			(&["config", "get", "run.scale"], "config get"),
			(&["config", "set", "run.scale", "2"], "config set"),
			(&["config", "list"], "config list"),
			(&["doctor"], "doctor"),
		] {
			assert_eq!(command(args).command, name);
		}
	}

	#[test]
	fn global_flags_anywhere() {
		let i = command(&[
			"--json",
			"run",
			"SLUS-21672",
			"--build",
			"bld-1",
			"--offline",
			"--data-dir",
			"d",
		]);
		assert!(i.flags.json && i.flags.offline && !i.flags.quiet);
		assert_eq!(i.flags.data_dir, Some(PathBuf::from("d")));
		assert_eq!(i.build.as_deref(), Some("bld-1"));
	}

	#[test]
	fn usage_errors() {
		for args in [
			&[][..],
			&["frobnicate"],
			&["identify"],
			&["identify", "a", "b"],
			&["build", "not-an-id"],
			&["build", "slus-21672"],
			&["library"],
			&["library", "nope"],
			&["library", "add"],
			&["engine", "status", "extra"],
			&["config", "set", "only-key"],
			&["doctor", "extra"],
			&["--bogus"],
			&["--data-dir"],
			&["build", "SLUS-21672", "--build", "x"],
			&["run", "SLUS-21672", "--build"],
		] {
			assert!(p(args).is_err(), "{args:?}");
		}
	}
}
