//! The engine directory is named by the first 12 digits of the commit.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;

use reforgeon_core::{DataDirLayout, HasErrorCode};

const COMMIT_A: &str = "955a125621343c5dfbb08d3e9724fea4d6bfb299";
const COMMIT_B: &str = "955a12562134ffffffffffffffffffffffffffff";

fn layout() -> (tempfile::TempDir, DataDirLayout) {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = DataDirLayout::new(dir.path());
	(dir, layout)
}

fn write_record(dir: &std::path::Path, commit: &str) {
	fs::create_dir_all(dir).expect("create engine dir");
	let record = format!(r#"{{"schema_version":1,"engine_ref":{{"commit":"{commit}"}}}}"#);
	fs::write(dir.join(".reforge-prepared.json"), record).expect("write record");
}

#[test]
fn a_full_commit_maps_to_twelve_digits() {
	let (_dir, l) = layout();
	let path = l.engine_dir(COMMIT_A).expect("plain name");
	assert_eq!(path, l.root().join("engine").join("955a12562134"));
}

#[test]
fn a_short_name_is_kept_as_is() {
	let (_dir, l) = layout();
	let path = l.engine_dir("0123abcd").expect("plain name");
	assert!(path.ends_with("0123abcd"));
}

#[test]
fn the_same_commit_is_reused() {
	let (_dir, l) = layout();
	let path = l.engine_dir(COMMIT_A).expect("plain name");
	write_record(&path, COMMIT_A);
	assert_eq!(l.engine_dir(COMMIT_A).expect("same commit"), path);
}

#[test]
fn two_commits_sharing_twelve_digits_are_refused() {
	let (_dir, l) = layout();
	let path = l.engine_dir(COMMIT_A).expect("plain name");
	write_record(&path, COMMIT_A);
	let err = l.engine_dir(COMMIT_B).expect_err("collision");
	assert_eq!(err.code(), Some("RF-ENGINE-008"));
	assert!(!err.to_string().contains(COMMIT_B));
}

#[test]
fn a_directory_named_with_the_full_commit_is_ignored_and_kept() {
	let (_dir, l) = layout();
	let old = l.root().join("engine").join(COMMIT_A);
	write_record(&old, COMMIT_A);
	let path = l.engine_dir(COMMIT_A).expect("plain name");
	assert_ne!(path, old);
	assert!(old.join(".reforge-prepared.json").is_file());
	assert!(!path.exists());
}

#[test]
fn non_plain_names_are_still_rejected() {
	let (_dir, l) = layout();
	for bad in ["", ".", "..", "../x", "a/b", "a\\b", "a b", "/abs", "c:"] {
		let code = l.engine_dir(bad).err().and_then(|e| e.code());
		assert_eq!(code, Some("RF-IO-004"), "{bad:?}");
	}
}
