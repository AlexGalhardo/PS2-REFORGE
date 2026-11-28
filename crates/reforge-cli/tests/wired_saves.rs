//! The saves commands and `library remove --everything`, end to end: the real `reforge` binary
//! against a temporary data directory, with synthetic cards (a repeating pattern and a sentinel,
//! never a real memory card).

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::path::PathBuf;

#[path = "support/elf.rs"]
mod elf;
#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod fake_engine;
#[path = "support/harness.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod harness;
#[path = "support/iso.rs"]
#[allow(dead_code, reason = "shared helpers; each test file uses some")]
mod iso;

use harness::{GAME, Rig};

fn rig_with_game() -> Rig {
	let rig = Rig::new(true, false);
	let image = rig.game_image();
	let added = rig.binary(&["library", "add", &image]);
	assert_eq!(added.code, 0, "{}", added.stderr);
	rig
}

fn saves_dir(rig: &Rig) -> PathBuf {
	rig.data().join("games").join(GAME).join("saves")
}

fn card_bytes(seed: u8) -> Vec<u8> {
	let mut bytes: Vec<u8> = (0..200_u8).map(|i| i.wrapping_add(seed)).collect();
	bytes.extend_from_slice(b"SYNTHETIC-CARD");
	bytes
}

fn write_card(rig: &Rig, seed: u8) {
	let dir = saves_dir(rig);
	fs::create_dir_all(&dir).expect("saves dir");
	fs::write(dir.join("card.ps2"), card_bytes(seed)).expect("card");
}

/// Holds the game lock on another thread until dropped, as a running game would.
struct Held {
	release: Option<std::sync::mpsc::Sender<()>>,
	thread: Option<std::thread::JoinHandle<()>>,
}

impl Held {
	fn new(rig: &Rig) -> Self {
		let (release, wait) = std::sync::mpsc::channel::<()>();
		let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
		let data = rig.data();
		let thread = std::thread::spawn(move || {
			let layout = reforge_core::DataDirLayout::new(data);
			let id = reforge_core::GameId::new(GAME).expect("id");
			let _guard = reforge_core::LockManager::new(&layout)
				.acquire(&reforge_core::LockName::Game(id))
				.expect("hold the game lock");
			held_tx.send(()).expect("announce");
			let _ = wait.recv();
		});
		held_rx.recv().expect("the lock is held");
		Self {
			release: Some(release),
			thread: Some(thread),
		}
	}
}

impl Drop for Held {
	fn drop(&mut self) {
		drop(self.release.take());
		if let Some(t) = self.thread.take() {
			let _ = t.join();
		}
	}
}

#[test]
fn library_remove_without_everything_keeps_the_card_and_the_backups_and_says_so() {
	let rig = rig_with_game();
	write_card(&rig, 1);
	let backup = rig.binary(&["--json", "saves", "backup", GAME]);
	assert_eq!(backup.code, 0, "{}", backup.stderr);

	let human = rig.binary(&["library", "remove", GAME, "--yes"]);
	assert_eq!(human.code, 0, "{}", human.stderr);
	assert!(
		human
			.stdout
			.contains("saves, patches, mods and settings kept")
	);
	assert_eq!(
		fs::read(saves_dir(&rig).join("card.ps2")).expect("the card is kept"),
		card_bytes(1)
	);
	assert_eq!(
		fs::read_dir(saves_dir(&rig).join("backups"))
			.expect("backups")
			.count(),
		1
	);
	let listing = rig.binary(&["--json", "library", "list"]);
	assert_eq!(
		listing.last()["data"]["games"].as_array().map(Vec::len),
		Some(0)
	);
}

#[test]
fn library_remove_with_everything_and_yes_deletes_the_game_directory() {
	let rig = rig_with_game();
	write_card(&rig, 2);
	let run = rig.binary(&["--json", "library", "remove", GAME, "--everything", "--yes"]);
	assert_eq!(run.code, 0, "{}", run.stderr);
	assert_eq!(run.lines().len(), 1, "one document");
	assert_eq!(run.last()["data"]["removed"], GAME);
	assert_eq!(run.last()["data"]["everything"], true);
	assert!(!rig.data().join("games").join(GAME).exists());

	let again = rig_with_game();
	write_card(&again, 3);
	let human = again.binary(&["library", "remove", GAME, "--everything", "--yes"]);
	assert_eq!(human.code, 0, "{}", human.stderr);
	assert!(human.stdout.contains("everything stored for it"));
	assert!(human.stdout.contains("saves"));
	assert!(!again.data().join("games").join(GAME).exists());
}

#[test]
fn everything_without_yes_exits_2_and_removes_nothing() {
	let rig = rig_with_game();
	write_card(&rig, 4);
	for args in [
		&["library", "remove", GAME, "--everything"][..],
		&["--json", "library", "remove", GAME, "--everything"],
		&["--quiet", "library", "remove", GAME, "--everything"],
	] {
		let run = rig.binary(args);
		assert_eq!(run.code, 2, "{args:?}");
		let text = format!("{}{}", run.stdout, run.stderr);
		assert!(
			text.contains("RF-CFG-004") && text.contains("--yes"),
			"{text}"
		);
	}
	assert!(saves_dir(&rig).join("card.ps2").exists());
	let listing = rig.binary(&["--json", "library", "list"]);
	assert_eq!(
		listing.last()["data"]["games"].as_array().map(Vec::len),
		Some(1)
	);
}

#[test]
fn everything_is_refused_while_the_game_lock_is_held() {
	let rig = rig_with_game();
	write_card(&rig, 5);
	let held = Held::new(&rig);
	let run = rig.binary(&["--json", "library", "remove", GAME, "--everything", "--yes"]);
	assert_eq!(run.code, 1);
	assert_eq!(run.json_code().as_deref(), Some("RF-LIB-006"));
	assert!(saves_dir(&rig).join("card.ps2").exists());
	drop(held);
	let ok = rig.binary(&["library", "remove", GAME, "--everything", "--yes"]);
	assert_eq!(ok.code, 0, "{}", ok.stderr);
}
