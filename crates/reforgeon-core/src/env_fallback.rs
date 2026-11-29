//! Environment variables with a deprecated spelling (ADR-0019, EPIC-028).
//!
//! Every variable of the program is `REFORGEON_<NAME>`. Until [`REMOVED_IN`] the old spelling
//! `REFORGE_<NAME>` is still read when the new one is unset, together with a warning that the
//! caller shows once. An empty value counts as unset for both spellings.
//!
//! The lookup is a pure function over an injected reader, so tests never touch the process
//! environment.

/// Prefix of the current variables.
const NEW_PREFIX: &str = "REFORGEON_";
/// Prefix of the deprecated variables.
const OLD_PREFIX: &str = "REFORGE_";

/// The version that stops reading the old spelling. Removal note for ADR-0019: delete this
/// module's fallback branch and the warning in that version.
pub const REMOVED_IN: &str = "0.8.0";

/// A variable that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
	pub value: String,
	/// The sentence to show when the value came from the deprecated spelling.
	pub warning: Option<String>,
}

/// The deprecated spelling of `name`, which must start with `REFORGEON_`.
#[must_use]
pub fn deprecated_name(name: &str) -> Option<String> {
	name.strip_prefix(NEW_PREFIX)
		.filter(|rest| !rest.is_empty())
		.map(|rest| format!("{OLD_PREFIX}{rest}"))
}

/// The warning shown when `old` was used instead of `new`.
#[must_use]
pub fn warning_for(old: &str, new: &str) -> String {
	format!(
		"the environment variable {old} is deprecated; use {new} instead (the old name is removed in version {REMOVED_IN})"
	)
}

/// Reads `name` (`REFORGEON_<NAME>`) through `get`, falling back to the deprecated spelling.
/// The new name wins whenever it is set and not empty.
#[must_use]
pub fn lookup(get: &dyn Fn(&str) -> Option<String>, name: &str) -> Option<Found> {
	let non_empty = |key: &str| get(key).filter(|v| !v.is_empty());
	if let Some(value) = non_empty(name) {
		return Some(Found {
			value,
			warning: None,
		});
	}
	let old = deprecated_name(name)?;
	non_empty(&old).map(|value| Found {
		value,
		warning: Some(warning_for(&old, name)),
	})
}

/// [`lookup`] over the process environment; a value that is not Unicode counts as unset.
#[must_use]
pub fn lookup_process(name: &str) -> Option<Found> {
	lookup(&|key| std::env::var(key).ok(), name)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn reader<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
		move |key| {
			pairs
				.iter()
				.find(|(k, _)| *k == key)
				.map(|(_, v)| (*v).to_owned())
		}
	}

	#[test]
	fn env_fallback_new_name_wins_without_a_warning() {
		let get = reader(&[("REFORGEON_LOG", "debug"), ("REFORGE_LOG", "error")]);
		let found = lookup(&get, "REFORGEON_LOG");
		assert_eq!(
			found,
			Some(Found {
				value: "debug".to_owned(),
				warning: None
			})
		);
	}

	#[test]
	fn env_fallback_old_name_works_and_warns_once() {
		let get = reader(&[("REFORGE_LOG", "error")]);
		let found = lookup(&get, "REFORGEON_LOG").expect("the old name is read");
		assert_eq!(found.value, "error");
		let warning = found.warning.expect("a warning");
		assert!(warning.contains("REFORGE_LOG"), "{warning}");
		assert!(warning.contains("REFORGEON_LOG"), "{warning}");
		assert!(warning.contains(REMOVED_IN), "{warning}");
	}

	#[test]
	fn env_fallback_an_empty_new_name_counts_as_unset() {
		let get = reader(&[("REFORGEON_LOG", ""), ("REFORGE_LOG", "warn")]);
		let found = lookup(&get, "REFORGEON_LOG").expect("falls back");
		assert_eq!(found.value, "warn");
		assert!(found.warning.is_some());
		let get = reader(&[("REFORGEON_LOG", ""), ("REFORGE_LOG", "")]);
		assert_eq!(lookup(&get, "REFORGEON_LOG"), None);
	}

	#[test]
	fn env_fallback_nothing_set_is_none() {
		assert_eq!(lookup(&reader(&[]), "REFORGEON_OFFLINE"), None);
	}

	#[test]
	fn env_fallback_only_project_variables_have_an_old_spelling() {
		assert_eq!(deprecated_name("HOME"), None);
		assert_eq!(deprecated_name("REFORGEON_"), None);
		assert_eq!(
			deprecated_name("REFORGEON_DATA_DIR").as_deref(),
			Some("REFORGE_DATA_DIR")
		);
		assert_eq!(
			lookup(&reader(&[("HOME", "/h")]), "HOME").map(|f| f.value),
			Some("/h".to_owned())
		);
	}
}
