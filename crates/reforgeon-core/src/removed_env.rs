//! Environment variables of the old name that are no longer read (ADR-0019, EPIC-028).
//!
//! Every variable of the program is `REFORGEON_<NAME>`. Until version 0.7.0 the old spelling
//! `REFORGE_<NAME>` was read when the new one was unset. Since 0.8.0 no old name gives a value.
//! Two of them would change what the program does if they were silently ignored, so a program
//! that finds one of them set stops with `RF-CFG-002` before it chooses, opens, creates, moves or
//! migrates a data directory, and before it can use the network:
//!
//! - `REFORGE_DATA_DIR` named a directory that the program would no longer use: it would start
//!   on the default directory, migrate it, or show an empty library (D-134);
//! - `REFORGE_OFFLINE` kept the network off: ignoring it would turn the network back on without a
//!   warning (D-052).
//!
//! `REFORGE_LOG` and `REFORGE_REDUCED_MOTION` are ignored without a warning: they change how the
//! program looks or talks, not what it does with data or the network.
//!
//! Any non-empty value counts as set, including `0`, `false`, spaces and a value that is not valid
//! Unicode. An empty value counts as not set. The value is never read or shown: the check only
//! asks whether a name is set, through an injected reader, so tests never touch the process
//! environment.

/// The registered code of the error (SDD-000 section 8.1): an environment value that the program
/// cannot use. Its exit code is 2.
pub const CODE: &str = "RF-CFG-002";

/// A variable that is no longer read, and the one that replaces it.
const REMOVED: [(&str, &str); 2] = [
	("REFORGE_DATA_DIR", "REFORGEON_DATA_DIR"),
	("REFORGE_OFFLINE", "REFORGEON_OFFLINE"),
];

/// The removed variables that were found set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovedVariables {
	data_dir: bool,
	offline: bool,
}

impl RemovedVariables {
	/// True when `REFORGE_DATA_DIR` is set.
	#[must_use]
	pub fn data_dir(&self) -> bool {
		self.data_dir
	}

	/// True when `REFORGE_OFFLINE` is set.
	#[must_use]
	pub fn offline(&self) -> bool {
		self.offline
	}

	/// The names that are set, in a fixed order.
	#[must_use]
	pub fn names(&self) -> Vec<&'static str> {
		[(self.data_dir, 0), (self.offline, 1)]
			.into_iter()
			.filter(|(set, _)| *set)
			.map(|(_, i)| REMOVED[i].0)
			.collect()
	}

	/// The message for a person: it names each variable that is set, says that this version does
	/// not read it, names the one that replaces it and asks to remove the old one. It never holds
	/// a value. With both set, there is one sentence for each, so neither is missed.
	#[must_use]
	pub fn message(&self) -> String {
		[(self.data_dir, 0), (self.offline, 1)]
			.into_iter()
			.filter(|(set, _)| *set)
			.map(|(_, i)| {
				let (old, new) = REMOVED[i];
				format!(
					"the environment variable {old} is set, but this version no longer reads it; {new} replaces it. Remove {old} and start again."
				)
			})
			.collect::<Vec<_>>()
			.join(" ")
	}
}

impl std::fmt::Display for RemovedVariables {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(&self.message())
	}
}

impl std::error::Error for RemovedVariables {}

/// Checks the removed variables. `is_set` says whether a name is set to a non-empty value (of
/// any kind).
///
/// # Errors
/// [`RemovedVariables`] when at least one of them is set.
pub fn check(is_set: &dyn Fn(&str) -> bool) -> Result<(), RemovedVariables> {
	let found = RemovedVariables {
		data_dir: is_set(REMOVED[0].0),
		offline: is_set(REMOVED[1].0),
	};
	if found.data_dir || found.offline {
		Err(found)
	} else {
		Ok(())
	}
}

/// Whether the process environment holds `name` with a non-empty value of any kind. A value that
/// is not valid Unicode counts as set, so the check cannot miss it the way `std::env::var` would.
#[must_use]
pub fn is_set_in_process(name: &str) -> bool {
	std::env::var_os(name).is_some_and(|v| !v.is_empty())
}

/// [`check`] over the process environment.
///
/// # Errors
/// [`RemovedVariables`] when at least one of them is set.
pub fn check_process() -> Result<(), RemovedVariables> {
	check(&is_set_in_process)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn set<'a>(names: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
		move |key| names.contains(&key)
	}

	#[test]
	fn nothing_set_is_fine_and_the_new_names_are_not_checked() {
		assert_eq!(check(&set(&[])), Ok(()));
		let new = set(&["REFORGEON_DATA_DIR", "REFORGEON_OFFLINE", "REFORGEON_LOG"]);
		assert_eq!(check(&new), Ok(()));
	}

	#[test]
	fn the_log_and_reduced_motion_names_do_not_stop_the_program() {
		let ignored = set(&["REFORGE_LOG", "REFORGE_REDUCED_MOTION"]);
		assert_eq!(check(&ignored), Ok(()));
	}

	#[test]
	fn each_removed_name_stops_the_program_alone() {
		let found = check(&set(&["REFORGE_OFFLINE"])).unwrap_err();
		assert!(found.offline() && !found.data_dir());
		assert_eq!(found.names(), ["REFORGE_OFFLINE"]);
		let found = check(&set(&["REFORGE_DATA_DIR"])).unwrap_err();
		assert!(found.data_dir() && !found.offline());
		assert_eq!(found.names(), ["REFORGE_DATA_DIR"]);
	}

	#[test]
	fn the_new_name_does_not_cancel_the_old_one() {
		let both = set(&["REFORGEON_OFFLINE", "REFORGE_OFFLINE", "REFORGEON_DATA_DIR"]);
		assert_eq!(check(&both).unwrap_err().names(), ["REFORGE_OFFLINE"]);
	}

	#[test]
	fn both_names_set_are_both_named() {
		let found = check(&set(&["REFORGE_OFFLINE", "REFORGE_DATA_DIR"])).unwrap_err();
		assert_eq!(found.names(), ["REFORGE_DATA_DIR", "REFORGE_OFFLINE"]);
		let message = found.message();
		for name in [
			"REFORGE_DATA_DIR",
			"REFORGEON_DATA_DIR",
			"REFORGE_OFFLINE",
			"REFORGEON_OFFLINE",
		] {
			assert!(message.contains(name), "{message}");
		}
	}

	#[test]
	fn the_message_says_what_to_do_and_holds_no_value() {
		let message = check(&set(&["REFORGE_OFFLINE"])).unwrap_err().message();
		assert!(message.contains("REFORGE_OFFLINE is set"), "{message}");
		assert!(message.contains("no longer reads it"), "{message}");
		assert!(
			message.contains("REFORGEON_OFFLINE replaces it"),
			"{message}"
		);
		assert!(message.contains("Remove REFORGE_OFFLINE"), "{message}");
		assert_eq!(CODE, "RF-CFG-002");
	}

	/// The name that the child of the process reader test sets.
	const PROBE: &str = "REFORGEON_REMOVED_ENV_PROBE";

	/// Runs only in the child process of [`the_process_reader_sees_every_kind_of_value`], which has
	/// its own environment: the test process never changes its own.
	#[test]
	fn child_probe() {
		if std::env::var_os("REFORGEON_REMOVED_ENV_ROLE").is_none() {
			return;
		}
		println!(
			"probe-result:{}",
			if is_set_in_process(PROBE) {
				"SET"
			} else {
				"NOT"
			}
		);
	}

	fn probe_with(value: Option<std::ffi::OsString>) -> String {
		let mut command = std::process::Command::new(std::env::current_exe().expect("test exe"));
		command
			.args(["--exact", "removed_env::tests::child_probe", "--nocapture"])
			.env("REFORGEON_REMOVED_ENV_ROLE", "child")
			.env_remove(PROBE);
		if let Some(value) = value {
			command.env(PROBE, value);
		}
		let out = command.output().expect("child");
		let text = String::from_utf8_lossy(&out.stdout).into_owned();
		text.lines()
			.find_map(|l| l.strip_prefix("probe-result:"))
			.unwrap_or_else(|| panic!("no result: {text}"))
			.to_owned()
	}

	fn not_unicode() -> std::ffi::OsString {
		#[cfg(windows)]
		{
			use std::os::windows::ffi::OsStringExt;
			std::ffi::OsString::from_wide(&[0x0031, 0xD800])
		}
		#[cfg(unix)]
		{
			use std::os::unix::ffi::OsStringExt;
			std::ffi::OsString::from_vec(vec![b'1', 0xFF])
		}
	}

	#[test]
	fn the_process_reader_sees_every_kind_of_value() {
		assert_eq!(probe_with(None), "NOT");
		assert_eq!(probe_with(Some("".into())), "NOT", "empty is not set");
		for value in ["1", "0", "false", "true", " ", "x"] {
			assert_eq!(probe_with(Some(value.into())), "SET", "{value:?}");
		}
		assert_eq!(probe_with(Some(not_unicode())), "SET", "not Unicode");
	}
}
