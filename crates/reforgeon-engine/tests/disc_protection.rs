//! The user's original image is never reachable from a child process.
#![expect(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use reforgeon_disc::GameId;
use reforgeon_engine::{
	LogOverflow, PrivateDisc, ProcessLimits, ProcessSpec, Supervision,
	ensure_args_exclude_original, link_into_engine_root, seal_read_only, supervise,
};

const FAKE: &str = env!("CARGO_BIN_EXE_reforgeon-fake-engine");

struct World {
	_dir: tempfile::TempDir,
	original: PathBuf,
	cache_disc: PathBuf,
	engine_root: PathBuf,
	copy: PathBuf,
	sha: String,
}

/// Minimal hex SHA-256 through the crate itself is private, so the recorded hash is a
/// fixed synthetic value: `adopt` trusts it and only `verify_hash` recomputes.
fn world() -> World {
	let dir = tempfile::tempdir().unwrap();
	let original = dir.path().join("my games").join("original image.iso");
	fs::create_dir_all(original.parent().unwrap()).unwrap();
	fs::write(&original, b"the user's synthetic image bytes").unwrap();
	let cache_disc = dir.path().join("cache").join("disc");
	fs::create_dir_all(&cache_disc).unwrap();
	let sha = "ab".repeat(32);
	let copy = cache_disc.join(format!("{sha}.iso"));
	fs::copy(&original, &copy).unwrap();
	seal_read_only(&copy).unwrap();
	let engine_root = dir.path().join("engine").join("c0ffee");
	fs::create_dir_all(&engine_root).unwrap();
	World {
		original,
		cache_disc,
		engine_root,
		copy,
		sha,
		_dir: dir,
	}
}

fn snapshot(path: &Path) -> (Vec<u8>, u64, SystemTime) {
	let meta = fs::metadata(path).unwrap();
	(
		fs::read(path).unwrap(),
		meta.len(),
		meta.modified().unwrap(),
	)
}

fn game() -> GameId {
	GameId::new("SCUS-97481").unwrap()
}

#[test]
fn adopt_refuses_the_original_and_other_misplaced_files() {
	let w = world();
	let e = PrivateDisc::adopt(&w.cache_disc, &w.original, &w.sha).unwrap_err();
	assert_eq!(e.code(), Some("RF-ENGINE-009"));
	let outside = w.engine_root.join("copy.iso");
	fs::copy(&w.copy, &outside).unwrap();
	seal_read_only(&outside).unwrap();
	let e = PrivateDisc::adopt(&w.cache_disc, &outside, &w.sha).unwrap_err();
	assert_eq!(e.code(), Some("RF-ENGINE-009"));
}

#[test]
#[expect(
	clippy::permissions_set_readonly_false,
	reason = "unseals a synthetic copy on purpose"
)]
fn a_writable_or_resized_copy_is_refused() {
	let w = world();
	let writable = w.cache_disc.join("writable.iso");
	fs::write(&writable, b"x").unwrap();
	let e = PrivateDisc::adopt(&w.cache_disc, &writable, &w.sha).unwrap_err();
	assert_eq!(e.code(), Some("RF-ENGINE-009"));

	let disc = PrivateDisc::adopt(&w.cache_disc, &w.copy, &w.sha).unwrap();
	disc.validate().unwrap();
	let mut perms = fs::metadata(&w.copy).unwrap().permissions();
	perms.set_readonly(false);
	fs::set_permissions(&w.copy, perms).unwrap();
	assert_eq!(disc.validate().unwrap_err().code(), Some("RF-ENGINE-009"));
	fs::write(&w.copy, b"resized content").unwrap();
	assert_eq!(disc.validate().unwrap_err().code(), Some("RF-ENGINE-009"));
	seal_read_only(&w.copy).unwrap();
	assert_eq!(disc.validate().unwrap_err().code(), Some("RF-ENGINE-009"));
}

#[test]
fn verify_hash_detects_a_content_change() {
	let w = world();
	let disc = PrivateDisc::adopt(&w.cache_disc, &w.copy, &w.sha).unwrap();
	// The recorded hash is synthetic, so the real content never matches it.
	assert_eq!(
		disc.verify_hash().unwrap_err().code(),
		Some("RF-ENGINE-009")
	);
}

#[test]
fn a_child_writing_through_disc_iso_fails_and_the_original_is_untouched() {
	let w = world();
	let before = snapshot(&w.original);
	let copy_before = snapshot(&w.copy);
	let disc = PrivateDisc::adopt(&w.cache_disc, &w.copy, &w.sha).unwrap();
	let placed = link_into_engine_root(&disc, &w.engine_root, &game()).unwrap();
	assert!(
		placed.ends_with("games/SCUS-97481/disc.iso")
			|| placed.ends_with("games\\SCUS-97481\\disc.iso")
	);

	let spec = ProcessSpec {
		program: FAKE.into(),
		args: vec!["write-disc".into(), "SCUS-97481".into()],
		cwd: w.engine_root.clone(),
		path_dirs: Vec::new(),
		scratch: w.engine_root.join("scratch"),
		jobs: None,
		scale: None,
		gpu_backend: None,
		settings_snapshot: None,
	};
	ensure_args_exclude_original(&spec.args, &w.original).unwrap();
	let cancel = AtomicBool::new(false);
	let sup = Supervision {
		limits: ProcessLimits::default(),
		log_path: None,
		cancel: &cancel,
		overflow: LogOverflow::Terminate,
		pid_record: None,
	};
	let mut out_lines = Vec::new();
	let out = supervise(&spec, &sup, &mut |_| {}, &mut |_, l| {
		out_lines.push(l.to_owned());
	})
	.unwrap();
	assert_eq!(out.exit_code, Some(5), "the write must fail: {out_lines:?}");
	assert_eq!(snapshot(&w.original), before);
	assert_eq!(snapshot(&w.copy), copy_before);
	disc.validate().unwrap();
}

#[test]
fn relinking_replaces_the_name_without_touching_the_copy() {
	let w = world();
	let disc = PrivateDisc::adopt(&w.cache_disc, &w.copy, &w.sha).unwrap();
	let first = link_into_engine_root(&disc, &w.engine_root, &game()).unwrap();
	let second = link_into_engine_root(&disc, &w.engine_root, &game()).unwrap();
	assert_eq!(first, second);
	assert_eq!(fs::read(&second).unwrap(), fs::read(&w.copy).unwrap());
	disc.validate().unwrap();
}

#[test]
fn the_argument_check_rejects_the_original_in_any_spelling() {
	let w = world();
	let args = vec![
		"scripts/port.sh".into(),
		"SCUS-97481".into(),
		w.original.clone().into_os_string(),
	];
	assert!(ensure_args_exclude_original(&args, &w.original).is_err());
	let roundabout = w
		.original
		.parent()
		.unwrap()
		.join("..")
		.join("my games")
		.join("original image.iso");
	assert!(ensure_args_exclude_original(&[roundabout.into_os_string()], &w.original).is_err());
	ensure_args_exclude_original(&[w.copy.clone().into_os_string()], &w.original).unwrap();
}
