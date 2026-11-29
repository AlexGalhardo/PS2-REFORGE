//! The runtime snapshot of EPIC-021: content, token, permissions, removal, and what stays out of
//! the diagnostic bundle.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod support {
	pub mod key_matrix;
}

use std::collections::HashSet;
use std::fs;

use reforgeon_core::runtime_settings::{OverlayToken, SNAPSHOT_FILE, snapshot_path};
use reforgeon_core::{Core, CoreOptions};
use serde_json::Value;
use support::key_matrix::rig;

const FIXED: &str = "00112233445566778899aabbccddeeff";

fn fixed() -> OverlayToken {
	OverlayToken::from_hex(FIXED).expect("a valid token")
}

#[test]
fn runtime_snapshot_golden_content() {
	let rig = rig();
	let s = rig.core.settings();
	s.set("video.fps_limit", "60", None).expect("global");
	s.set("audio.volume", "35", Some(&rig.game)).expect("game");
	s.set("overlay.hud", "compact", Some(&rig.game))
		.expect("game");
	let snapshot = rig
		.core
		.runtime_snapshot(&rig.game, fixed())
		.expect("snapshot");
	let actual = snapshot.to_json();
	let expected: Value =
		serde_json::from_str(include_str!("golden/runtime-snapshot.json")).expect("golden file");
	assert_eq!(
		actual,
		expected,
		"actual:\n{}",
		serde_json::to_string_pretty(&actual).expect("json")
	);
}

#[test]
fn runtime_snapshot_holds_menu_keys_and_no_path_or_other_settings() {
	let rig = rig();
	rig.core
		.settings()
		.set(
			"paths.library_dirs",
			&rig.dir.path().to_string_lossy(),
			None,
		)
		.expect("a path setting");
	let (path, _token) = rig.core.write_runtime_snapshot(&rig.game).expect("write");
	let text = fs::read_to_string(&path).expect("file");
	let json: Value = serde_json::from_str(&text).expect("json");
	let values = json["values"].as_object().expect("values");
	for key in values.keys() {
		assert!(
			["overlay.", "video.", "audio.", "run.", "ui.language"]
				.iter()
				.any(|p| key.starts_with(p)),
			"{key} is not a menu key"
		);
	}
	assert!(values.len() >= 30, "{}", values.len());
	assert!(!values.contains_key("paths.library_dirs"));
	assert!(!values.contains_key("engine.commit"));
	let data = rig.dir.path().to_string_lossy().into_owned();
	assert!(
		!text.contains(data.as_str()),
		"the data directory is in the snapshot"
	);
	assert!(!text.contains('\\'), "a Windows path is in the snapshot");
	assert_eq!(json["game"], rig.game.as_str());
	assert_eq!(json["schema"], 1);
}

#[test]
fn runtime_snapshot_tokens_are_fresh_and_well_formed() {
	let rig = rig();
	let mut seen = HashSet::new();
	for _ in 0..50 {
		let (path, token) = rig.core.write_runtime_snapshot(&rig.game).expect("write");
		let hex = token.hex();
		assert_eq!(hex.len(), 32);
		assert!(
			hex.bytes()
				.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
		);
		let json: Value = serde_json::from_slice(&fs::read(&path).expect("file")).expect("json");
		assert_eq!(json["token"], hex.as_str());
		assert!(seen.insert(hex), "a token repeated");
	}
	assert_ne!(seen.len(), 0);
}

#[test]
fn runtime_snapshot_token_comparison() {
	let token = fixed();
	assert!(token.matches(FIXED));
	for wrong in [
		"",
		"00112233445566778899aabbccddeef",
		"00112233445566778899aabbccddeeff0",
		"00112233445566778899AABBCCDDEEFF",
		"10112233445566778899aabbccddeeff",
		"00112233445566778899aabbccddeefe",
		"0011223344556677 8899aabbccddeef",
	] {
		assert!(!token.matches(wrong), "{wrong:?} matched");
	}
	for bad in [
		"",
		"zz",
		"00112233445566778899AABBCCDDEEFF",
		"0011223344556677",
	] {
		assert!(OverlayToken::from_hex(bad).is_none(), "{bad:?}");
	}
}

#[test]
fn runtime_snapshot_token_never_appears_in_debug_output() {
	let rig = rig();
	let token = fixed();
	assert!(!format!("{token:?}").contains("0011"));
	assert!(format!("{token:?}").contains("redacted"));
	let snapshot = rig
		.core
		.runtime_snapshot(&rig.game, token)
		.expect("snapshot");
	let debug = format!("{snapshot:?} {:#?}", snapshot.token);
	assert!(!debug.contains(FIXED));
	assert!(!debug.contains("00112233"));
}

#[test]
fn runtime_snapshot_leaves_one_file_and_no_backup() {
	let rig = rig();
	for _ in 0..3 {
		rig.core.write_runtime_snapshot(&rig.game).expect("write");
	}
	let names: Vec<String> = fs::read_dir(rig.core.layout().game_dir(&rig.game))
		.expect("dir")
		.flatten()
		.map(|e| e.file_name().to_string_lossy().into_owned())
		.collect();
	assert_eq!(names, [SNAPSHOT_FILE], "{names:?}");
}

#[cfg(unix)]
#[test]
fn runtime_snapshot_is_created_owner_only() {
	use std::os::unix::fs::PermissionsExt;
	let rig = rig();
	let (path, _) = rig.core.write_runtime_snapshot(&rig.game).expect("write");
	let mode = fs::metadata(&path).expect("meta").permissions().mode();
	assert_eq!(mode & 0o777, 0o600);
	// A second write replaces it through a new exclusive file, which is owner-only as well.
	let (path, _) = rig.core.write_runtime_snapshot(&rig.game).expect("write");
	assert_eq!(
		fs::metadata(&path).expect("meta").permissions().mode() & 0o777,
		0o600
	);
}

#[test]
fn runtime_snapshot_removal_is_complete_and_idempotent() {
	let rig = rig();
	let (path, _) = rig.core.write_runtime_snapshot(&rig.game).expect("write");
	assert!(path.is_file());
	rig.core.remove_runtime_snapshot(&rig.game).expect("remove");
	assert!(!path.exists());
	rig.core
		.remove_runtime_snapshot(&rig.game)
		.expect("nothing to remove");
}

#[test]
fn runtime_snapshot_a_stale_file_is_removed_at_open() {
	let rig = rig();
	let (path, _) = rig.core.write_runtime_snapshot(&rig.game).expect("write");
	let data = rig.core.data_dir().to_path_buf();
	drop(rig.core);
	assert!(path.is_file(), "premise: the crashed run left the file");
	let core = Core::open(CoreOptions {
		data_dir: data,
		offline: false,
	})
	.expect("reopen");
	assert!(!snapshot_path(core.layout(), &rig.game).exists());
}

#[test]
fn runtime_snapshot_a_running_game_keeps_its_file_at_open() {
	let rig = rig();
	let (path, _) = rig.core.write_runtime_snapshot(&rig.game).expect("write");
	let held = reforgeon_core::LockManager::new(rig.core.layout())
		.acquire(&reforgeon_core::LockName::Game(rig.game.clone()))
		.expect("the game lock");
	let other = Core::open(CoreOptions {
		data_dir: rig.core.data_dir().to_path_buf(),
		offline: false,
	})
	.expect("second open");
	assert!(path.is_file(), "a held game lock means the game runs");
	drop((held, other));
}

#[test]
fn runtime_snapshot_stays_out_of_the_diagnostic_bundle() {
	let rig = rig();
	let (_, token) = rig.core.write_runtime_snapshot(&rig.game).expect("write");
	let report = rig.core.doctor_bundle().expect("bundle");
	let bundle = report.bundle_path.expect("bundle path");
	let mut stack = vec![std::path::PathBuf::from(bundle)];
	let mut files = 0;
	while let Some(dir) = stack.pop() {
		for entry in fs::read_dir(&dir).expect("bundle dir").flatten() {
			let path = entry.path();
			if path.is_dir() {
				stack.push(path);
				continue;
			}
			files += 1;
			let name = entry.file_name().to_string_lossy().into_owned();
			assert_ne!(name, SNAPSHOT_FILE);
			let text = String::from_utf8_lossy(&fs::read(&path).expect("file")).into_owned();
			assert!(!text.contains(&token.hex()), "the token is in {name}");
			assert!(!text.contains(SNAPSHOT_FILE), "the file is named in {name}");
		}
	}
	assert!(files >= 1);
}
