//! Hostile input against the whole patch API: names, paths, links, a tampered index, limits,
//! concurrency and an interrupted add. Fixtures are synthetic text written from test code.
//!
//! Backslashes in Windows corpus paths are written as `~` and converted, so no escape has to
//! survive an editor.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use reforgeon_core::{
	BootExecutable, Core, CoreError, CoreOptions, ErrorCode, Extra, GameId, HasErrorCode,
	IdentityRecord, ImageInfo, NewPatch,
};

#[path = "support/links.rs"]
#[allow(dead_code, reason = "shared with the other link tests")]
mod links;

const GAME: &str = "SLUS-21672";

struct Env {
	dir: tempfile::TempDir,
	core: Core,
	id: GameId,
}

fn env() -> Env {
	let dir = tempfile::tempdir().expect("tempdir");
	let core = Core::open(CoreOptions {
		data_dir: dir.path().join("data"),
		offline: false,
	})
	.expect("open");
	let identity = IdentityRecord {
		schema_version: 1,
		game_id: GAME.to_owned(),
		region: "NTSC-U".to_owned(),
		disc_version: Some("1.00".to_owned()),
		media: "dvd".to_owned(),
		boot_executable: BootExecutable {
			name: "SLUS_216.72".to_owned(),
			size_bytes: 1024,
		},
		video_mode: None,
		image: ImageInfo {
			format: "iso".to_owned(),
			size_bytes: 4096,
			sha256: "a".repeat(64),
		},
		identified_at: "2026-11-28T12:00:00Z".to_owned(),
		tool_version: "0.1.0".to_owned(),
		serial_raw: None,
		volume_id: None,
		extra: Extra::new(),
	};
	core.library().add(&identity, "/x/a.iso").expect("add game");
	fs::create_dir_all(dir.path().join("user files")).expect("user dir");
	Env {
		dir,
		core,
		id: GameId::new(GAME).expect("id"),
	}
}

impl Env {
	fn source(&self, name: &str, bytes: &[u8]) -> PathBuf {
		let path = self.dir.path().join("user files").join(name);
		fs::write(&path, bytes).expect("write");
		path
	}

	fn add(&self, name: &str, bytes: &[u8]) -> Result<reforgeon_core::PatchView, CoreError> {
		let path = self.source(name, bytes);
		self.core
			.patches()
			.add(&self.id, &path, NewPatch::default())
	}

	fn patches_dir(&self) -> PathBuf {
		self.core.layout().patches_dir(&self.id)
	}

	/// Every file of the data directory except the lock files.
	fn files(&self) -> BTreeSet<PathBuf> {
		let mut out = BTreeSet::new();
		walk(self.core.data_dir(), &mut out);
		out.retain(|p| !p.to_string_lossy().contains("locks"));
		out
	}
}

fn walk(dir: &Path, out: &mut BTreeSet<PathBuf>) {
	for entry in fs::read_dir(dir).expect("read dir").flatten() {
		let path = entry.path();
		if path.is_dir() {
			walk(&path, out);
		} else {
			out.insert(path);
		}
	}
}

/// Every failure carries a registered code.
fn code<T>(result: Result<T, CoreError>) -> &'static str {
	let code = result
		.err()
		.and_then(|e| e.code())
		.expect("a coded failure");
	assert!(ErrorCode::parse(code).is_some(), "{code} is registered");
	code
}

#[cfg(windows)]
fn bs(text: &str) -> PathBuf {
	PathBuf::from(text.replace('~', "\u{5c}"))
}

#[test]
fn hostile_names_as_arguments_are_refused_and_nothing_is_written() {
	let env = env();
	let before = env.files();
	let patches = env.core.patches();
	for name in [
		"../x.pnach",
		"..",
		"a/b.pnach",
		"a~b.pnach",
		"C:a.pnach",
		"a.pnach:s",
		"CON.pnach",
		"com1.PNACH",
		"COM0.pnach",
		"lpt0.pnach",
		"a..pnach",
		"a.pnach.",
		"",
		"x",
		"\u{202e}a.pnach",
		"a\0b.pnach",
	] {
		let name = name.replace('~', "\u{5c}");
		assert_eq!(
			code(patches.show(&env.id, &name)),
			"RF-PATCH-001",
			"{name:?}"
		);
		assert_eq!(
			code(patches.set_enabled(&env.id, &name, true)),
			"RF-PATCH-001"
		);
		assert_eq!(code(patches.remove(&env.id, &name)), "RF-PATCH-001");
		let dest = env.dir.path().join("out.pnach");
		assert_eq!(code(patches.export(&env.id, &name, &dest)), "RF-PATCH-001");
		assert!(!dest.exists());
	}
	assert_eq!(env.files(), before);
}

#[test]
fn bad_names_and_bytes_on_add_leave_no_trace() {
	let env = env();
	let before = env.files();
	for name in ["a.txt", "noextension", "-ab.pnach", "aa..pnach"] {
		assert_eq!(code(env.add(name, b"x\n")), "RF-PATCH-001", "{name}");
	}
	for bytes in [
		&b"a\0b\n"[..],
		b"\xff\xfe\n",
		b"a\x1bb\n",
		b"",
		"a\u{202e}b\n".as_bytes(),
	] {
		assert_eq!(code(env.add("synthetic-h.pnach", bytes)), "RF-PATCH-001");
	}
	let big = vec![b'a'; 1_048_577];
	assert_eq!(code(env.add("synthetic-big.pnach", &big)), "RF-PATCH-001");
	let long_line = format!("{}\n", "a".repeat(2049));
	assert_eq!(
		code(env.add("synthetic-long.pnach", long_line.as_bytes())),
		"RF-PATCH-001"
	);
	let description = NewPatch {
		description: "a\u{202e}b".to_owned(),
		author: String::new(),
	};
	let path = env.source("synthetic-d.pnach", b"x\n");
	assert_eq!(
		code(env.core.patches().add(&env.id, &path, description)),
		"RF-PATCH-001"
	);
	let mut after = env.files();
	after.retain(|p| !p.starts_with(env.dir.path().join("user files")));
	let mut before = before;
	before.retain(|p| !p.starts_with(env.dir.path().join("user files")));
	assert_eq!(after, before);
}

#[test]
fn case_collisions_and_unregistered_files_never_overwrite() {
	let env = env();
	env.add("Synthetic-A.pnach", b"one\n").expect("first");
	assert_eq!(code(env.add("synthetic-a.pnach", b"two\n")), "RF-PATCH-003");
	assert_eq!(code(env.add("SYNTHETIC-A.pnach", b"two\n")), "RF-PATCH-003");
	fs::write(env.patches_dir().join("Synthetic-U.pnach"), b"mine\n").expect("stray");
	assert_eq!(code(env.add("synthetic-u.pnach", b"two\n")), "RF-PATCH-003");
	fs::write(env.patches_dir().join("synthetic-v.pnach.bak"), b"old\n").expect("bak");
	assert_eq!(code(env.add("synthetic-v.pnach", b"two\n")), "RF-PATCH-003");
	assert_eq!(
		fs::read(env.patches_dir().join("Synthetic-A.pnach")).expect("read"),
		b"one\n"
	);
	assert_eq!(
		fs::read(env.patches_dir().join("Synthetic-U.pnach")).expect("read"),
		b"mine\n"
	);
	let listing = env.core.patches().list(&env.id).expect("list");
	assert_eq!(
		listing.unregistered,
		["Synthetic-U.pnach".to_owned()],
		"only the unregistered valid name is listed"
	);
}

#[test]
fn an_unregistered_source_placed_in_the_directory_is_a_collision() {
	let env = env();
	env.add("synthetic-a.pnach", b"one\n").expect("first");
	let inside = env.patches_dir().join("synthetic-s.pnach");
	fs::write(&inside, b"mine\n").expect("write");
	let e = env
		.core
		.patches()
		.add(&env.id, &inside, NewPatch::default());
	assert_eq!(code(e), "RF-PATCH-003");
	assert_eq!(fs::read(&inside).expect("read"), b"mine\n");
}

#[test]
fn a_tampered_index_is_refused_as_corrupt_and_never_followed() {
	let env = env();
	env.add("synthetic-a.pnach", b"one\n").expect("first");
	let index_path = env.patches_dir().join("index.json");
	let original = fs::read_to_string(&index_path).expect("index");
	let tampered = [
		original.replace("synthetic-a.pnach", "../x.pnach"),
		original.replace("synthetic-a.pnach", "synthetic-a.PNACH"),
		original.replace("synthetic-a.pnach", "a..b.pnach"),
		original.replace("synthetic-a.pnach", "CON.pnach"),
		original.replace("\"description\": \"\"", "\"description\": \"a\\u202eb\""),
		original.replace("\"author\": \"\"", "\"author\": \"line\\nbreak\""),
		original.replace("\"origin\": \"user\"", "\"origin\": \"lookup:Bad Id\""),
		original.replacen("\"sha256\": \"", "\"sha256\": \"G", 1),
	];
	for text in tampered {
		fs::write(&index_path, &text).expect("tamper");
		assert_eq!(
			code(env.core.patches().list(&env.id)),
			"RF-LIB-003",
			"{text}"
		);
		assert_eq!(code(env.core.patches().enabled_set(&env.id)), "RF-LIB-003");
		assert!(!env.dir.path().join("x.pnach").exists());
	}
	let newer = original.replace("\"schema_version\": 1", "\"schema_version\": 2");
	fs::write(&index_path, &newer).expect("newer");
	assert_eq!(code(env.core.patches().list(&env.id)), "RF-LIB-003");
	assert_eq!(fs::read_to_string(&index_path).expect("read"), newer);
	let huge = " ".repeat(1_048_577);
	fs::write(&index_path, huge).expect("huge");
	assert_eq!(code(env.core.patches().list(&env.id)), "RF-LIB-003");
}

#[cfg(windows)]
#[test]
fn the_windows_screening_corpus_is_refused_as_source_and_as_destination() {
	let env = env();
	env.add("synthetic-a.pnach", b"one\n").expect("first");
	let stream = format!("{}:s", env.dir.path().join("existing.txt").display());
	let verbatim = format!("~~?~{}~name.pnach.", env.dir.path().display());
	let mut corpus: Vec<PathBuf> = [
		"~??~C:~x",
		"~~??~C:~x",
		"~??~UNC~h~s~x",
		"~~?~UNC~h~s~x",
		"//?/UNC/h/s/x",
		"~/?~UNC~h~s",
		"~~?~GLOBALROOT~Device~Mup~h~s~x",
		"~~.~C:~x",
		"~~.~pipe~x",
		"~~h~s~x",
		"NUL",
		"~~?~C:",
		"~~?~C:~",
		"~~?~C:~a~..~b",
		"C:~dir~CON",
		"C:~dir~nul.txt",
		"C:~di:r~x",
		"C:~dir~a?b.pnach",
		"C:~dir~a*b.pnach",
	]
	.iter()
	.map(|t| bs(t))
	.collect();
	corpus.push(PathBuf::from(stream));
	let patches = env.core.patches();
	let before = env.files();
	for path in &corpus {
		assert_eq!(
			code(patches.add(&env.id, path, NewPatch::default())),
			"RF-PATCH-001",
			"source {path:?}"
		);
		assert_eq!(
			code(patches.export(&env.id, "synthetic-a.pnach", path)),
			"RF-PATCH-005",
			"destination {path:?}"
		);
	}
	assert_eq!(
		code(patches.export(&env.id, "synthetic-a.pnach", &bs(&verbatim))),
		"RF-PATCH-005"
	);
	assert_eq!(env.files(), before);
}

#[test]
fn a_link_is_refused_as_a_source_and_as_a_destination() {
	let env = env();
	env.add("synthetic-a.pnach", b"one\n").expect("first");
	let user = env.dir.path().join("user files");
	let target = env.source("target.pnach", b"synthetic\n");

	let file_link = user.join("link.pnach");
	if links::link_made_or_skip(links::try_file_symlink(&target, &file_link)) {
		let e = env
			.core
			.patches()
			.add(&env.id, &file_link, NewPatch::default());
		assert_eq!(code(e), "RF-PATCH-001");
		let e = env
			.core
			.patches()
			.export(&env.id, "synthetic-a.pnach", &file_link);
		assert_eq!(code(e), "RF-PATCH-005");
		assert_eq!(fs::read(&target).expect("read"), b"synthetic\n");
	}

	let real = user.join("real");
	fs::create_dir(&real).expect("dir");
	let dir_link = user.join("dirlink");
	if links::link_made_or_skip(links::try_dir_link(&real, &dir_link)) {
		let e =
			env.core
				.patches()
				.export(&env.id, "synthetic-a.pnach", &dir_link.join("copy.pnach"));
		assert_eq!(code(e), "RF-PATCH-005");
		assert!(!real.join("copy.pnach").exists());
		let e = env.core.patches().add(
			&env.id,
			&dir_link.join("synthetic-x.pnach"),
			NewPatch::default(),
		);
		assert!(e.is_err());
	}
}

#[test]
fn an_interrupted_add_leaves_an_unregistered_file_that_blocks_the_name_until_deleted() {
	let env = env();
	env.add("synthetic-a.pnach", b"one\n").expect("first");
	// The state a crash between the file write and the index write leaves.
	fs::write(env.patches_dir().join("synthetic-b.pnach"), b"two\n").expect("stray");
	let listing = env.core.patches().list(&env.id).expect("list");
	assert_eq!(listing.patches.len(), 1);
	assert_eq!(listing.unregistered, ["synthetic-b.pnach".to_owned()]);
	assert_eq!(code(env.add("synthetic-b.pnach", b"two\n")), "RF-PATCH-003");
	fs::remove_file(env.patches_dir().join("synthetic-b.pnach")).expect("delete by hand");
	env.add("synthetic-b.pnach", b"two\n").expect("add again");
}

#[test]
fn two_threads_adding_the_same_name_end_with_one_winner_and_a_consistent_index() {
	let env = env();
	let a = env.source("synthetic-race.pnach", b"one\n");
	let other_dir = env.dir.path().join("other files");
	fs::create_dir_all(&other_dir).expect("dir");
	let b = other_dir.join("synthetic-race.pnach");
	fs::write(&b, b"two\n").expect("write");
	let results: Vec<Result<_, CoreError>> = std::thread::scope(|scope| {
		let handles: Vec<_> = [&a, &b]
			.into_iter()
			.map(|path| scope.spawn(|| env.core.patches().add(&env.id, path, NewPatch::default())))
			.collect();
		handles
			.into_iter()
			.map(|h| h.join().expect("thread"))
			.collect()
	});
	let winners = results.iter().filter(|r| r.is_ok()).count();
	assert_eq!(winners, 1, "one winner per name");
	for failed in results.into_iter().filter(Result::is_err) {
		let c = code(failed);
		assert!(c == "RF-LIB-006" || c == "RF-PATCH-003", "{c}");
	}
	let listing = env.core.patches().list(&env.id).expect("consistent index");
	assert_eq!(listing.patches.len(), 1);
	assert_eq!(listing.patches[0].status.as_str(), "ok");
	assert_eq!(listing.unregistered.len(), 0);
}

#[test]
fn no_file_appears_outside_the_patch_directory() {
	let env = env();
	let before = env.files();
	let _ = env.add("synthetic-a.pnach", b"one\n");
	let _ = env.add("synthetic-a.pnach", b"two\n");
	let _ = env.add("a.txt", b"x\n");
	let dest = env.dir.path().join("exported.pnach");
	let _ = env
		.core
		.patches()
		.export(&env.id, "synthetic-a.pnach", &dest);
	let _ = env
		.core
		.patches()
		.set_enabled(&env.id, "synthetic-a.pnach", true);
	let _ = env.core.patches().remove(&env.id, "synthetic-a.pnach");
	let outside: Vec<PathBuf> = env
		.files()
		.difference(&before)
		.filter(|p| !p.starts_with(env.patches_dir()))
		.cloned()
		.collect();
	assert_eq!(outside, Vec::<PathBuf>::new());
}
