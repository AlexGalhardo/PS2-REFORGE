//! The folders of the extension's data (`ensure_ext_dir`): made one at a time, with user-only
//! permissions on Unix, and never behind a link or a file. Every folder is made here.

mod support;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::thread;

use reforgeon_core::{DataDirLayout, GameId};
use reforgeon_gh3::ext_data::{ensure_ext_dir, ext_dir};
use support::{game, snapshot};

fn fresh() -> (tempfile::TempDir, DataDirLayout, GameId) {
	let root = tempfile::tempdir().expect("data dir");
	let layout = DataDirLayout::new(root.path());
	(root, layout, game())
}

fn games(layout: &DataDirLayout) -> std::path::PathBuf {
	layout.root().join("games")
}

#[test]
fn the_extension_folder_is_made_with_every_missing_parent() {
	let (_root, layout, game) = fresh();
	let dir = ensure_ext_dir(&layout, &game).expect("made");
	assert_eq!(dir, ext_dir(&layout, &game).expect("path"));
	assert!(dir.is_dir());
	assert!(
		dir.ends_with(
			Path::new("games")
				.join("SLUS-21672")
				.join("extensions")
				.join("gh3")
		)
	);
	// A second call changes nothing.
	let before = snapshot(layout.root());
	assert_eq!(ensure_ext_dir(&layout, &game).expect("again"), dir);
	assert_eq!(snapshot(layout.root()), before);
}

#[test]
fn a_missing_data_root_is_made_too() {
	let (root, _layout, game) = fresh();
	let layout = DataDirLayout::new(root.path().join("new-root"));
	let dir = ensure_ext_dir(&layout, &game).expect("made");
	assert!(dir.is_dir());
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
	use std::os::unix::fs::PermissionsExt;
	fs::metadata(path).expect("meta").permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn every_folder_it_makes_is_user_only_and_existing_ones_keep_their_mode() {
	use std::os::unix::fs::PermissionsExt;
	let (root, _layout, game) = fresh();
	let layout = DataDirLayout::new(root.path().join("data"));
	fs::create_dir(layout.root()).expect("root");
	fs::set_permissions(layout.root(), fs::Permissions::from_mode(0o755)).expect("mode");
	fs::create_dir(games(&layout)).expect("games");
	fs::set_permissions(games(&layout), fs::Permissions::from_mode(0o750)).expect("mode");
	let dir = ensure_ext_dir(&layout, &game).expect("made");
	assert_eq!(mode_of(layout.root()), 0o755, "the root keeps its mode");
	assert_eq!(
		mode_of(&games(&layout)),
		0o750,
		"an existing parent keeps its mode"
	);
	let mut path = games(&layout);
	for part in ["SLUS-21672", "extensions", "gh3"] {
		path.push(part);
		assert_eq!(mode_of(&path), 0o700, "{}", path.display());
	}
	assert!(dir.is_dir());
}

#[test]
fn a_file_in_the_place_of_any_parent_is_refused_and_nothing_is_written_behind_it() {
	for depth in 0..3 {
		let (_root, layout, game) = fresh();
		let mut path = games(&layout);
		let names = ["SLUS-21672", "extensions", "gh3"];
		fs::create_dir_all(path.parent().expect("parent")).expect("root");
		if depth == 0 {
			fs::write(&path, b"a file").expect("file");
		} else {
			fs::create_dir_all(&path).expect("games");
			for name in &names[..depth - 1] {
				path.push(name);
				fs::create_dir(&path).expect("parent");
			}
			path.push(names[depth - 1]);
			fs::write(&path, b"a file").expect("file");
		}
		let before = snapshot(layout.root());
		let refused = ensure_ext_dir(&layout, &game).expect_err("a file is not a folder");
		assert_eq!(refused.code, reforgeon_gh3::GhCode::InvalidValue);
		assert!(
			!refused
				.to_string()
				.contains(&layout.root().to_string_lossy().into_owned())
		);
		assert_eq!(
			snapshot(layout.root()),
			before,
			"depth {depth}: nothing was made"
		);
		assert!(path.is_file(), "the file is untouched");
	}
}

#[test]
fn a_link_in_the_place_of_any_parent_is_refused_and_nothing_is_written_behind_it() {
	for depth in 0..3 {
		let (_root, layout, game) = fresh();
		let outside = tempfile::tempdir().expect("outside");
		let names = ["SLUS-21672", "extensions", "gh3"];
		let mut path = games(&layout);
		fs::create_dir_all(layout.root()).expect("root");
		if depth == 0 {
			let made = support::dir_link(outside.path(), &path);
			if !support::link_made_or_skip(made) {
				return;
			}
		} else {
			fs::create_dir_all(&path).expect("games");
			for name in &names[..depth - 1] {
				path.push(name);
				fs::create_dir(&path).expect("parent");
			}
			path.push(names[depth - 1]);
			if !support::link_made_or_skip(support::dir_link(outside.path(), &path)) {
				return;
			}
		}
		let refused = ensure_ext_dir(&layout, &game).expect_err("a link is refused");
		assert_eq!(refused.code, reforgeon_gh3::GhCode::InvalidValue);
		assert_eq!(
			fs::read_dir(outside.path()).expect("outside").count(),
			0,
			"depth {depth}: nothing was made behind the link"
		);
	}
}

#[test]
fn two_writers_can_make_the_same_folders_at_the_same_time() {
	for _ in 0..8 {
		let (root, _layout, game) = fresh();
		let layout = Arc::new(DataDirLayout::new(root.path().join("data")));
		let barrier = Arc::new(Barrier::new(6));
		let handles: Vec<_> = (0..6)
			.map(|_| {
				let (layout, game, barrier) =
					(Arc::clone(&layout), game.clone(), Arc::clone(&barrier));
				thread::spawn(move || {
					barrier.wait();
					ensure_ext_dir(&layout, &game)
				})
			})
			.collect();
		let dirs: Vec<_> = handles
			.into_iter()
			.map(|h| h.join().expect("thread").expect("every writer succeeds"))
			.collect();
		assert!(dirs.iter().all(|d| d == &dirs[0] && d.is_dir()));
	}
}
