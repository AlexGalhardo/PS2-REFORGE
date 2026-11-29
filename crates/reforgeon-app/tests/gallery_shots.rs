//! The rules of the `gallery_shots` example, without a window (EPIC-030 TASK-604): its arguments,
//! its output folder, its twelve pictures and its PNG writer. The example is included as a module,
//! so what runs here is its code; only `main` and `run`, which open the window, are not called.
//! Whether the pictures look right needs a person.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]
#![allow(
	dead_code,
	reason = "the module also holds the window code, which is not called here"
)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::TempDir;

#[path = "../examples/gallery_shots.rs"]
mod shots;

use shots::{UsageError, parse_args, png, prepare_output, write_new};

fn args(list: &[&str]) -> Vec<String> {
	list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn components_shots_arguments_need_one_out_folder_and_nothing_else() {
	assert_eq!(parse_args(args(&[])), Err(UsageError::MissingOut));
	assert_eq!(parse_args(args(&["--out"])), Err(UsageError::MissingValue));
	assert_eq!(
		parse_args(args(&["--out", "--check"])),
		Err(UsageError::MissingValue)
	);
	assert_eq!(
		parse_args(args(&["--out", ""])),
		Err(UsageError::MissingValue)
	);
	assert_eq!(
		parse_args(args(&["--check"])),
		Err(UsageError::Unknown("--check".to_owned()))
	);
	assert_eq!(
		parse_args(args(&["--out", "a", "--force"])),
		Err(UsageError::Unknown("--force".to_owned()))
	);
	assert_eq!(
		parse_args(args(&["--out", "a", "--out", "b"])),
		Err(UsageError::Twice)
	);
	assert_eq!(
		parse_args(args(&["--out", "pictures"])).expect("one folder"),
		Path::new("pictures")
	);
}

#[test]
fn components_shots_output_folder_is_new_or_empty_and_nothing_is_replaced() {
	let dir = TempDir::new("shots-out");
	let root = &dir.0;
	let fresh = root.join("a").join("b");
	prepare_output(&fresh).expect("a new nested folder is made");
	assert!(fresh.is_dir());
	prepare_output(&fresh).expect("an empty folder is accepted");

	let file = root.join("file.txt");
	std::fs::write(&file, b"keep").expect("write");
	assert!(prepare_output(&file).is_err(), "an existing file");
	assert_eq!(std::fs::read(&file).expect("read"), b"keep");

	let full = root.join("full");
	std::fs::create_dir(&full).expect("mkdir");
	std::fs::write(full.join("x.png"), b"keep").expect("write");
	assert!(prepare_output(&full).is_err(), "a folder with a file");
	assert_eq!(std::fs::read(full.join("x.png")).expect("read"), b"keep");

	let nested = root.join("nested");
	std::fs::create_dir_all(nested.join("sub")).expect("mkdir");
	assert!(prepare_output(&nested).is_err(), "a folder with a folder");

	let below_file = file.join("pictures");
	assert!(
		prepare_output(&below_file).is_err(),
		"a path that cannot be created"
	);
	assert!(!below_file.exists());
}

#[test]
fn components_shots_never_replace_a_file() {
	let dir = TempDir::new("shots-new");
	let path = dir.0.join("one.png");
	write_new(&path, b"first").expect("a new file");
	assert!(write_new(&path, b"second").is_err());
	assert_eq!(std::fs::read(&path).expect("read"), b"first");
}

#[test]
fn components_shots_make_twelve_named_pictures_for_every_theme_motion_and_dialog() {
	let all = shots::shots();
	assert_eq!(all.len(), 12);
	let names: BTreeSet<_> = all.iter().map(|s| s.name()).collect();
	assert_eq!(names.len(), 12, "the names are unique");
	for theme in ["light", "dark", "high-contrast"] {
		for motion in ["motion", "reduced"] {
			for dialog in ["plain", "dialog"] {
				let name = format!("{theme}-{motion}-{dialog}.png");
				assert!(names.contains(&name), "{name}");
			}
		}
	}
}

#[test]
fn components_shots_png_writer_makes_a_file_that_decodes_to_the_same_pixels() {
	common::init();
	let dir = TempDir::new("shots-png");
	let rgba: Vec<u8> = vec![
		255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 10, 20, 30, 128,
	];
	let path = dir.0.join("two.png");
	write_new(&path, &png(2, 2, &rgba)).expect("write");
	let image = slint::Image::load_from_path(&path).expect("decodes");
	assert_eq!((image.size().width, image.size().height), (2, 2));
	let pixels = image.to_rgba8().expect("pixels");
	assert_eq!(pixels.as_bytes(), rgba.as_slice());
}

#[test]
fn components_shots_example_builds_the_gallery_alone() {
	let source = std::fs::read_to_string(
		Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/gallery_shots.rs"),
	)
	.expect("read");
	for forbidden in ["reforgeon_core", "Controller", "CoreBackend", "data_dir"] {
		assert!(!source.contains(forbidden), "{forbidden}");
	}
	assert!(source.contains("create_new(true)"));
}
