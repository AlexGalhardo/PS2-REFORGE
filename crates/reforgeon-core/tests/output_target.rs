//! The output folder rules of EPIC-025 `TASK-472`: the hostile folder matrix of plan section 6.3,
//! the `;` rule of the reviewed outcome 2, naming, and the `OneDrive` notice. Every refusal is
//! checked against a snapshot of the parent taken by the tests' own walk.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use reforgeon_core::output::{
	Reason, WINDOWS_PATH_LIMIT, check_path_length, choose_name, plan_output, resolve_output_folder,
};
use reforgeon_core::{CoreError, GameId, HasErrorCode};

#[path = "support/links.rs"]
#[allow(dead_code, reason = "shared with other test files")]
mod links;
#[path = "support/tree.rs"]
mod tree;

fn no_env(_: &str) -> Option<OsString> {
	None
}

fn id() -> GameId {
	GameId::new("SLUS-00000").expect("a valid serial")
}

fn scratch() -> tempfile::TempDir {
	tempfile::tempdir().expect("temp dir")
}

/// Asserts `RF-OUT-001`, exit 30 and the reason.
fn assert_refused(result: Result<impl std::fmt::Debug, CoreError>, reason: Reason) {
	let err = result.expect_err("the folder must be refused");
	assert_eq!(err.code(), Some("RF-OUT-001"), "{err}");
	assert_eq!(err.exit_code(), 30);
	assert_eq!(err.detail(), Some(reason.as_str()), "{err}");
}

/// Resolves `folder` and requires that `watched` is unchanged afterwards.
fn resolve_leaves_unchanged(folder: &Path, watched: &Path) -> Result<PathBuf, CoreError> {
	let before = tree::snapshot(watched);
	let result = resolve_output_folder(folder, &no_env).map(|f| f.path);
	assert_eq!(tree::snapshot(watched), before, "the parent tree changed");
	result
}

#[test]
fn an_existing_folder_resolves_to_its_plain_absolute_form() {
	let dir = scratch();
	let folder = resolve_leaves_unchanged(dir.path(), dir.path()).expect("resolves");
	assert!(folder.is_absolute());
	assert!(
		!folder.to_string_lossy().starts_with("\\\\?\\"),
		"{folder:?}"
	);
	assert!(folder.is_dir());
}

#[test]
fn a_missing_folder_and_a_file_used_as_a_folder_are_refused() {
	let dir = scratch();
	assert_refused(
		resolve_leaves_unchanged(&dir.path().join("nope"), dir.path()),
		Reason::Missing,
	);
	let file = dir.path().join("a-file");
	fs::write(&file, b"x").expect("write a file");
	assert_refused(
		resolve_leaves_unchanged(&file, dir.path()),
		Reason::NotAFolder,
	);
	assert_refused(
		resolve_leaves_unchanged(&file.join("inside"), dir.path()),
		Reason::Missing,
	);
}

#[test]
fn a_unicode_folder_name_works() {
	let dir = scratch();
	let folder = dir.path().join("caf\u{e9} \u{65e5}\u{672c}");
	fs::create_dir(&folder).expect("create a folder");
	let target = plan_output(&folder, &id(), 0, &no_env).expect("plans");
	assert_eq!(target.name, "SLUS-00000");
	assert!(target.final_dir.ends_with("SLUS-00000"));
	assert!(!target.final_dir.exists(), "planning creates nothing");
}

// The `;` rule (reviewed outcome 2): the Windows loader cannot start the exported runner when
// the full path holds a semicolon. The check is on the path text and runs on every host.

#[test]
fn a_semicolon_in_the_chosen_folder_name_is_refused() {
	let dir = scratch();
	let folder = dir.path().join("a;b");
	fs::create_dir(&folder).expect("create a folder");
	assert_refused(
		resolve_leaves_unchanged(&folder, dir.path()),
		Reason::UnsupportedCharacter,
	);
	let long = dir.path().join("a;b,c=d");
	fs::create_dir(&long).expect("create a folder");
	assert_refused(
		resolve_leaves_unchanged(&long, dir.path()),
		Reason::UnsupportedCharacter,
	);
}

#[test]
fn a_semicolon_in_a_folder_above_the_chosen_one_is_refused() {
	let dir = scratch();
	let inner = dir.path().join("x;y").join("z");
	fs::create_dir_all(&inner).expect("create folders");
	assert_refused(
		resolve_leaves_unchanged(&inner, dir.path()),
		Reason::UnsupportedCharacter,
	);
	assert_refused(
		plan_output(&inner, &id(), 0, &no_env),
		Reason::UnsupportedCharacter,
	);
}

#[test]
fn a_link_to_a_folder_with_a_semicolon_is_refused() {
	let dir = scratch();
	let target = dir.path().join("a;b");
	fs::create_dir(&target).expect("create a folder");
	let link = dir.path().join("plain");
	if !links::link_made_or_skip(links::try_dir_link_quoted(&target, &link)) {
		return;
	}
	assert_refused(
		resolve_leaves_unchanged(&link, dir.path()),
		Reason::UnsupportedCharacter,
	);
}

#[test]
fn a_link_to_a_folder_below_a_semicolon_folder_is_refused() {
	let dir = scratch();
	let target = dir.path().join("x;y").join("z");
	fs::create_dir_all(&target).expect("create folders");
	let link = dir.path().join("plain");
	if !links::link_made_or_skip(links::try_dir_link_quoted(&target, &link)) {
		return;
	}
	assert_refused(
		resolve_leaves_unchanged(&link, dir.path()),
		Reason::UnsupportedCharacter,
	);
}

#[test]
fn a_semicolon_is_the_only_character_refused_among_the_ones_checked() {
	let dir = scratch();
	for name in [
		"a b", "a&b", "a(b)", "a^b", "a%b", "a!b", "a,b", "a=b", "a'b", "a+b", "a[b]",
	] {
		let folder = dir.path().join(name);
		if fs::create_dir(&folder).is_err() {
			continue;
		}
		resolve_output_folder(&folder, &no_env)
			.unwrap_or_else(|e| panic!("{name} must be accepted: {e}"));
	}
}

// Links that do not hide a semicolon.

#[test]
fn a_link_to_a_folder_on_the_same_drive_is_resolved_once() {
	let dir = scratch();
	let target = dir.path().join("real");
	fs::create_dir(&target).expect("create a folder");
	let link = dir.path().join("alias");
	if !links::link_made_or_skip(links::try_dir_link_quoted(&target, &link)) {
		return;
	}
	let folder = resolve_output_folder(&link, &no_env).expect("resolves");
	let real = fs::canonicalize(&target).expect("canonical target");
	assert_eq!(
		folder.path.file_name(),
		real.file_name(),
		"the copy goes to the target"
	);
	let planned = plan_output(&link, &id(), 0, &no_env).expect("plans");
	assert_eq!(planned.final_dir, folder.path.join("SLUS-00000"));
	assert!(
		!target.join("SLUS-00000").exists(),
		"planning creates nothing"
	);
}

// Names.

fn taken(dir: &Path, names: &[&str]) {
	for name in names {
		fs::create_dir(dir.join(name)).expect("create a taken name");
	}
}

#[test]
fn names_are_the_serial_then_numbers_without_regard_to_case() {
	let dir = scratch();
	assert_eq!(choose_name(dir.path(), &id()).expect("name"), "SLUS-00000");
	taken(dir.path(), &["slus-00000"]);
	assert_eq!(
		choose_name(dir.path(), &id()).expect("name"),
		"SLUS-00000 (2)"
	);
	taken(dir.path(), &["SLUS-00000 (2)"]);
	fs::write(dir.path().join("slus-00000 (3)"), b"x").expect("write a file");
	assert_eq!(
		choose_name(dir.path(), &id()).expect("name"),
		"SLUS-00000 (4)"
	);
}

#[test]
fn a_name_taken_by_a_file_a_folder_or_a_link_is_skipped_and_left_unchanged() {
	let dir = scratch();
	fs::write(dir.path().join("SLUS-00000"), b"file").expect("write a file");
	taken(dir.path(), &["SLUS-00000 (2)", "elsewhere"]);
	let link = dir.path().join("SLUS-00000 (3)");
	let linked = links::link_made_or_skip(links::try_dir_link_quoted(
		&dir.path().join("elsewhere"),
		&link,
	));
	let before = tree::snapshot(dir.path());
	let name = choose_name(dir.path(), &id()).expect("name");
	assert_eq!(
		name,
		if linked {
			"SLUS-00000 (4)"
		} else {
			"SLUS-00000 (3)"
		}
	);
	assert_eq!(
		tree::snapshot(dir.path()),
		before,
		"an existing entry changed"
	);
}

#[test]
fn a_dangling_link_still_holds_its_name() {
	let dir = scratch();
	let gone = dir.path().join("gone");
	fs::create_dir(&gone).expect("create a folder");
	let link = dir.path().join("SLUS-00000");
	if !links::link_made_or_skip(links::try_dir_link_quoted(&gone, &link)) {
		return;
	}
	fs::remove_dir(&gone).expect("remove the target");
	assert_eq!(
		choose_name(dir.path(), &id()).expect("name"),
		"SLUS-00000 (2)"
	);
}

#[test]
fn ninety_nine_taken_names_end_in_name_taken() {
	let dir = scratch();
	taken(dir.path(), &["SLUS-00000"]);
	for n in 2..=99 {
		fs::create_dir(dir.path().join(format!("SLUS-00000 ({n})"))).expect("create");
	}
	assert_refused(choose_name(dir.path(), &id()), Reason::NameTaken);
	fs::remove_dir(dir.path().join("SLUS-00000 (99)")).expect("free the last one");
	assert_eq!(
		choose_name(dir.path(), &id()).expect("name"),
		"SLUS-00000 (99)"
	);
	fs::remove_dir(dir.path().join("SLUS-00000 (50)")).expect("free one");
	assert_eq!(
		choose_name(dir.path(), &id()).expect("name"),
		"SLUS-00000 (50)"
	);
}

#[test]
fn a_name_never_holds_a_semicolon() {
	let dir = scratch();
	for n in 1..=3 {
		let name = choose_name(dir.path(), &id()).expect("name");
		assert!(!name.contains(';'), "{name}");
		if n == 1 {
			taken(dir.path(), &[&name]);
		}
	}
}

// The `OneDrive` notice, read through a map instead of the real environment.

type Env = Box<dyn Fn(&str) -> Option<OsString>>;

fn env_of(pairs: &[(&str, &Path)]) -> Env {
	let map: HashMap<String, OsString> = pairs
		.iter()
		.map(|(k, v)| ((*k).to_owned(), v.as_os_str().to_owned()))
		.collect();
	Box::new(move |name| map.get(name).cloned())
}

#[test]
fn a_folder_under_onedrive_exports_and_carries_the_notice() {
	let dir = scratch();
	let sync = dir.path().join("OneDrive");
	let inner = sync.join("Games");
	fs::create_dir_all(&inner).expect("create folders");
	for variable in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
		let env = env_of(&[(variable, sync.as_path())]);
		let target = plan_output(&inner, &id(), 0, &*env).expect("plans");
		assert!(target.synced_online, "{variable}");
		assert_eq!(target.name, "SLUS-00000");
		assert!(
			resolve_output_folder(&sync, &*env)
				.expect("the sync folder itself")
				.synced_online
		);
	}
}

#[test]
fn a_folder_outside_onedrive_or_with_a_similar_name_has_no_notice() {
	let dir = scratch();
	let sync = dir.path().join("OneDrive");
	let other = dir.path().join("OneDrive2");
	fs::create_dir_all(&sync).expect("create");
	fs::create_dir_all(&other).expect("create");
	let env = env_of(&[("OneDrive", sync.as_path())]);
	assert!(
		!resolve_output_folder(&other, &*env)
			.expect("resolves")
			.synced_online
	);
	assert!(
		!resolve_output_folder(&other, &no_env)
			.expect("resolves")
			.synced_online
	);
	let empty = |_: &str| Some(OsString::new());
	assert!(
		!resolve_output_folder(&other, &empty)
			.expect("resolves")
			.synced_online
	);
}

// Forms of the same folder, and lookups that fail.

#[test]
fn the_root_of_a_drive_can_be_chosen() {
	let dir = scratch();
	let root = dir.path().ancestors().last().expect("a root");
	let folder = resolve_output_folder(root, &no_env).expect("a drive root is a local folder");
	assert_eq!(folder.path, root);
}

#[test]
fn a_relative_folder_is_made_absolute_and_an_empty_path_is_refused() {
	let here = std::env::current_dir().expect("current folder");
	let folder = resolve_output_folder(Path::new("."), &no_env).expect("resolves");
	assert!(folder.path.is_absolute());
	assert_eq!(
		fs::canonicalize(&folder.path).expect("folder"),
		fs::canonicalize(here).expect("here")
	);
	assert_refused(
		resolve_output_folder(Path::new(""), &no_env),
		Reason::NotLocal,
	);
}

#[test]
fn a_lookup_that_fails_for_another_reason_is_not_reported_as_missing() {
	let dir = scratch();
	let (a, b) = (dir.path().join("a"), dir.path().join("b"));
	fs::create_dir(&b).expect("create");
	if !links::link_made_or_skip(links::try_dir_link_quoted(&b, &a)) {
		return;
	}
	fs::remove_dir(&b).expect("remove");
	if !links::link_made_or_skip(links::try_dir_link_quoted(&a, &b)) {
		return;
	}
	let err = resolve_leaves_unchanged(&a, dir.path()).expect_err("a loop of links");
	assert_eq!(err.code(), Some("RF-IO-001"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_folder_that_must_not_be_looked_at_is_a_permission_error() {
	use std::os::unix::fs::PermissionsExt;
	let dir = scratch();
	let closed = dir.path().join("closed");
	let inner = closed.join("inner");
	fs::create_dir_all(&inner).expect("create");
	let mode = |m| fs::set_permissions(&closed, fs::Permissions::from_mode(m)).expect("chmod");
	mode(0o000);
	// Root ignores the mode: the failure cannot be made then.
	let blocked = fs::symlink_metadata(&inner).is_err();
	let result = resolve_output_folder(&inner, &no_env);
	let listed = choose_name(&closed, &id());
	mode(0o700);
	if blocked {
		assert_eq!(result.expect_err("closed").code(), Some("RF-IO-002"));
		assert_eq!(listed.expect_err("closed").code(), Some("RF-IO-002"));
	}
}

// macOS does not accept such a name.
#[cfg(target_os = "linux")]
#[test]
fn a_folder_and_entries_with_names_that_are_not_unicode_work() {
	use std::os::unix::ffi::OsStrExt;
	let dir = scratch();
	let name = |bytes| std::ffi::OsStr::from_bytes(bytes);
	let folder = dir.path().join(name(b"caf\xe9"));
	fs::create_dir(&folder).expect("create");
	fs::write(folder.join(name(b"SLUS-\xff")), b"x").expect("write");
	let target = plan_output(&folder, &id(), 0, &no_env).expect("plans");
	assert_eq!(target.folder.file_name(), folder.file_name());
	assert_eq!(target.name, "SLUS-00000");
	let refused = dir.path().join(name(b"\xff;"));
	fs::create_dir(&refused).expect("create");
	assert_refused(
		resolve_leaves_unchanged(&refused, dir.path()),
		Reason::UnsupportedCharacter,
	);
}

#[test]
fn a_serial_holds_only_letters_digits_and_a_dash() {
	for bad in [
		"SL/S-00000",
		"SL\\S-00000",
		"....-00000",
		"SLUS;00000",
		"SLUS-0000.",
		"SLUS-0000:",
		"SLUS-0000*",
		"slus-00000",
		"NUL",
		"",
		"SLUS-00000 ",
		"../SLUS-00000",
		"SLUS-00000\0",
	] {
		assert!(GameId::new(bad).is_err(), "{bad:?}");
	}
}

// Messages never repeat a path.

#[test]
fn the_debug_text_of_the_results_holds_no_path() {
	let dir = scratch();
	let secret = dir.path().join("secret-name");
	fs::create_dir(&secret).expect("create a folder");
	let folder = resolve_output_folder(&secret, &no_env).expect("resolves");
	let target = plan_output(&secret, &id(), 0, &no_env).expect("plans");
	let text = format!("{folder:?} {target:?}");
	assert!(!text.contains("secret"), "{text}");
	assert!(text.contains("synced_online"), "{text}");
}

#[test]
fn no_error_text_holds_the_path() {
	let dir = scratch();
	let secret = dir.path().join("secret-name;x");
	fs::create_dir(&secret).expect("create a folder");
	for err in [
		resolve_output_folder(&secret, &no_env).expect_err("refused"),
		resolve_output_folder(&dir.path().join("secret-missing"), &no_env).expect_err("refused"),
	] {
		let text = format!("{err} {:?}", err.detail());
		assert!(!text.contains("secret"), "{text}");
	}
}

// Path length (RF-OUT-002).

#[test]
fn the_path_length_rule_counts_the_final_folder_and_the_longest_relative_path() {
	if !cfg!(windows) {
		assert!(check_path_length(Path::new(&"a".repeat(500)), 500).is_ok());
		return;
	}
	let base = format!("C:\\{}", "a".repeat(WINDOWS_PATH_LIMIT - 3 - 1 - 10));
	let final_dir = Path::new(&base);
	assert_eq!(base.chars().count() + 1 + 10, WINDOWS_PATH_LIMIT);
	assert!(
		check_path_length(final_dir, 10).is_ok(),
		"exactly at the limit"
	);
	let err = check_path_length(final_dir, 11).expect_err("one over");
	assert_eq!(err.code(), Some("RF-OUT-002"));
	assert_eq!(err.exit_code(), 30);
}

// Windows path forms; none of them reaches the file system.

#[cfg(windows)]
mod windows_forms {
	use super::*;

	fn refused_without_touching(raw: &str, reason: Reason) {
		let dir = scratch();
		let before = tree::snapshot(dir.path());
		assert_refused(resolve_output_folder(Path::new(raw), &no_env), reason);
		assert_eq!(tree::snapshot(dir.path()), before, "{raw}");
	}

	#[test]
	fn network_device_nt_and_verbatim_forms_are_not_local() {
		for raw in [
			"\\\\server\\share\\x",
			"\\\\?\\UNC\\server\\share\\x",
			"\\\\.\\C:\\x",
			"\\??\\C:\\x",
			"\\\\?\\C:",
			"\\\\?\\C:\\x",
			"\\\\?\\Volume{00000000-0000-0000-0000-000000000000}\\x",
		] {
			refused_without_touching(raw, Reason::NotLocal);
		}
	}

	#[test]
	fn device_names_streams_and_wildcards_are_refused_before_any_access() {
		for raw in [
			"C:\\x\\NUL",
			"C:\\x\\COM1",
			"C:\\x\\aux",
			"C:\\x:stream",
			"C:\\x\\a*b",
			"C:\\x\\a?b",
		] {
			refused_without_touching(raw, Reason::NotLocal);
		}
	}

	/// The same forms for a real folder, so that the walk sees what a mistake would touch.
	#[test]
	fn bad_forms_of_a_real_folder_are_refused_and_change_nothing_in_it() {
		let dir = scratch();
		fs::write(dir.path().join("x"), b"content").expect("write");
		let real = dir.path().display().to_string();
		let slashes = real.replace('\\', "/");
		for raw in [
			format!("\\\\?\\{real}"),
			format!("\\\\.\\{real}"),
			format!("\\??\\{real}"),
			format!("//?/{slashes}"),
			format!("//./{slashes}"),
			format!("/??/{slashes}"),
			format!("{real}\\NUL"),
			format!("{real}\\nul.txt"),
			format!("{real}\\COM1"),
			format!("{real}\\aux"),
			format!("{real}\\LPT\u{b9}"),
			format!("{real}\\NUL\\inside"),
			format!("{real}\\x:stream"),
			format!("{real}:stream"),
			format!("{real}\\a*b"),
			format!("{real}\\a?b"),
		] {
			assert_refused(
				resolve_leaves_unchanged(Path::new(&raw), dir.path()),
				Reason::NotLocal,
			);
		}
	}

	#[test]
	fn a_name_that_windows_does_not_accept_is_missing() {
		let dir = scratch();
		assert_refused(
			resolve_leaves_unchanged(&dir.path().join("a<b"), dir.path()),
			Reason::Missing,
		);
	}

	#[test]
	fn another_case_and_a_trailing_dot_or_space_give_the_one_real_folder() {
		let dir = scratch();
		let real = dir.path().join("Real Folder");
		fs::create_dir(&real).expect("create");
		let expected = resolve_output_folder(&real, &no_env)
			.expect("resolves")
			.path;
		for name in ["real folder", "REAL FOLDER", "Real Folder.", "Real Folder "] {
			let found = resolve_leaves_unchanged(&dir.path().join(name), dir.path());
			assert_eq!(found.expect(name), expected, "{name:?}");
		}
	}

	#[test]
	fn the_path_length_is_counted_in_the_units_of_windows() {
		// One character, two UTF-16 units.
		let folder = format!("C:\\{}", "\u{1f600}".repeat(119));
		assert!(check_path_length(Path::new(&folder[..]), 0).is_err());
		let folder = format!("C:\\{}", "\u{1f600}".repeat(118));
		assert_eq!(folder.encode_utf16().count() + 1, WINDOWS_PATH_LIMIT);
		assert!(check_path_length(Path::new(&folder[..]), 0).is_ok());
	}

	#[test]
	fn a_verbatim_disk_path_is_refused_even_for_an_existing_folder() {
		let dir = scratch();
		let verbatim = format!("\u{5c}\u{5c}?\u{5c}{}", dir.path().display());
		assert_refused(
			resolve_output_folder(Path::new(&verbatim), &no_env),
			Reason::NotLocal,
		);
		assert!(resolve_output_folder(dir.path(), &no_env).is_ok());
	}

	#[test]
	fn a_folder_that_only_exists_with_a_trailing_dot_is_refused() {
		let dir = scratch();
		let odd = format!("\\\\?\\{}\\dotted.", dir.path().display());
		if fs::create_dir(&odd).is_err() {
			return;
		}
		let result = resolve_output_folder(&PathBuf::from(&odd), &no_env);
		assert!(result.is_err(), "a name Win32 would read differently");
		let _ = fs::remove_dir(&odd);
	}

	#[test]
	fn a_total_path_above_240_characters_is_refused_with_nothing_written() {
		let dir = scratch();
		let mut folder = dir.path().to_path_buf();
		while folder.to_string_lossy().chars().count() < WINDOWS_PATH_LIMIT {
			folder.push("a".repeat(50));
		}
		fs::create_dir_all(&folder).expect("create a deep folder");
		let before = tree::snapshot(dir.path());
		let err = plan_output(&folder, &id(), 0, &no_env).expect_err("too long");
		assert_eq!(err.code(), Some("RF-OUT-002"), "{err}");
		assert_eq!(err.exit_code(), 30);
		assert_eq!(tree::snapshot(dir.path()), before);
	}
}
