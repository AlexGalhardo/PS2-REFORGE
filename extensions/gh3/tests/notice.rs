//! The rights notice, the catalogue and the acknowledgement (TASK-413).

mod support;

use std::fs;

use reforgeon_core::GameId;
use reforgeon_gh3::GhCode;
use reforgeon_gh3::ext_data::ext_dir;
use reforgeon_gh3::notice::{
	NOTICE_KEY, NOTICE_VERSION, USED_KEYS, accept, accepted_version, catalogue_source, is_accepted,
	missing_keys, notice_text, parse_catalogue, require_accepted,
};
use support::{game, layout};

#[test]
fn the_notice_is_in_both_catalogues() {
	for lang in ["en", "pt-BR"] {
		let catalogue = parse_catalogue(catalogue_source(lang).expect("source")).expect("parse");
		assert!(catalogue.contains_key(NOTICE_KEY), "{lang}");
		assert_eq!(notice_text(lang).expect("text"), catalogue[NOTICE_KEY]);
	}
}

#[test]
fn both_catalogues_define_every_used_key_and_the_same_keys() {
	let en = parse_catalogue(catalogue_source("en").expect("en")).expect("parse");
	let pt = parse_catalogue(catalogue_source("pt-BR").expect("pt")).expect("parse");
	for lang in ["en", "pt-BR"] {
		let missing =
			missing_keys(catalogue_source(lang).expect("source"), USED_KEYS).expect("parse");
		assert!(missing.is_empty(), "{lang} lacks {missing:?}");
	}
	assert_eq!(
		en.keys().collect::<Vec<_>>(),
		pt.keys().collect::<Vec<_>>(),
		"the catalogues differ in their key sets"
	);
}

#[test]
fn a_catalogue_without_a_used_key_is_reported() {
	let broken = "schema_version = 1\n\"gh3.name\" = \"x\"\n";
	let missing = missing_keys(broken, USED_KEYS).expect("parse");
	assert!(missing.contains(&NOTICE_KEY.to_owned()));
	assert_eq!(missing.len(), USED_KEYS.len() - 1);
}

#[test]
fn malformed_catalogues_are_refused() {
	for text in [
		"",
		"schema_version = 2\n",
		"schema_version = 1\nk = 3\n",
		"schema_version = 1\nk = [\"a\"]\n",
		"not toml [",
	] {
		let result = parse_catalogue(text);
		assert!(result.is_err(), "{text:?} should be refused");
	}
	assert_eq!(
		notice_text("fr").expect_err("unknown language").code,
		GhCode::InvalidValue
	);
}

#[test]
fn the_english_notice_states_the_rights_and_the_non_affiliation() {
	let text = notice_text("en").expect("text");
	assert!(
		text.contains("you must have the right to use every song"),
		"{text}"
	);
	assert!(text.contains("ships no songs"), "{text}");
	assert!(
		text.contains("not affiliated with or endorsed by the owners"),
		"{text}"
	);
}

#[test]
fn acceptance_is_stored_per_game_and_per_version() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	assert!(!is_accepted(&layout, &g).expect("read"));
	assert_eq!(
		require_accepted(&layout, &g)
			.expect_err("not accepted")
			.code,
		GhCode::NoticeNotAccepted
	);

	accept(&layout, &g).expect("accept");
	accept(&layout, &g).expect("accept is idempotent");
	assert!(is_accepted(&layout, &g).expect("read"));
	assert_eq!(
		accepted_version(&layout, &g).expect("read"),
		Some(NOTICE_VERSION)
	);
	require_accepted(&layout, &g).expect("accepted");

	let config = ext_dir(&layout, &g).expect("dir").join("config.toml");
	let text = fs::read_to_string(&config).expect("config");
	assert!(text.starts_with("schema_version = 1\n"), "{text}");

	// An acknowledgement of an older notice version asks again.
	fs::write(
		&config,
		"schema_version = 1\n[notice]\naccepted_version = 0\n",
	)
	.expect("write");
	assert!(!is_accepted(&layout, &g).expect("read"));

	// Another game is not affected.
	let other = GameId::new("SLUS-20000").expect("id");
	assert!(!is_accepted(&layout, &other).expect("read"));
	assert_eq!(
		accept(&layout, &other).expect_err("unsupported").code,
		GhCode::UnsupportedGame
	);
}

#[test]
fn damaged_or_newer_config_fails_closed() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	accept(&layout, &g).expect("accept");
	let config = ext_dir(&layout, &g).expect("dir").join("config.toml");

	for junk in [&b"\xff\xfe\x00"[..], b"{{{", b"schema_version = \"x\"\n"] {
		fs::write(&config, junk).expect("write");
		assert!(!is_accepted(&layout, &g).expect("read"), "{junk:?}");
	}

	let newer = "schema_version = 2\n[notice]\naccepted_version = 9\nfuture = true\n";
	fs::write(&config, newer).expect("write");
	assert!(accepted_version(&layout, &g).is_err());
	assert!(accept(&layout, &g).is_err());
	assert_eq!(
		fs::read_to_string(&config).expect("read"),
		newer,
		"a newer file is never rewritten"
	);

	fs::write(&config, vec![b' '; 70 * 1024]).expect("write");
	assert!(accepted_version(&layout, &g).is_err(), "over the size cap");
}

#[test]
fn a_stale_lock_file_does_not_block_the_next_writer() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	accept(&layout, &g).expect("accept");
	let lock = ext_dir(&layout, &g).expect("dir").join("writer.lock");
	assert!(lock.is_file(), "the lock file stays after the writer ends");
	accept(&layout, &g).expect("a leftover lock file is not a held lock");
}

#[test]
fn the_portuguese_notice_states_the_rights_and_the_non_affiliation() {
	let text = notice_text("pt-BR").expect("text");
	assert!(text.contains("direito de usar"), "{text}");
	assert!(text.contains("não inclui músicas"), "{text}");
	assert!(text.contains("Não é afiliada nem endossada"), "{text}");
}

#[test]
fn a_config_that_is_not_a_regular_file_is_an_error_never_an_acceptance() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	accept(&layout, &g).expect("accept");
	let config = ext_dir(&layout, &g).expect("dir").join("config.toml");
	let good = fs::read(&config).expect("config");

	fs::remove_file(&config).expect("remove");
	fs::create_dir(&config).expect("a directory in its place");
	assert!(accepted_version(&layout, &g).is_err());
	assert!(is_accepted(&layout, &g).is_err());
	assert!(require_accepted(&layout, &g).is_err());
	assert!(accept(&layout, &g).is_err());
	fs::remove_dir(&config).expect("remove dir");

	let real = config.with_file_name("real.toml");
	fs::write(&real, &good).expect("real");
	if support::link_made_or_skip(support::symlink_file(&real, &config)) {
		assert!(is_accepted(&layout, &g).is_err(), "a link is not followed");
		assert!(require_accepted(&layout, &g).is_err());
	}
}

#[test]
fn a_held_lock_stops_a_second_writer_with_an_error() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	accept(&layout, &g).expect("accept");
	let ext = ext_dir(&layout, &g).expect("dir");
	let held = reforgeon_gh3::ext_data::ExtLock::acquire(&ext).expect("first writer");
	let config = ext.join("config.toml");
	fs::remove_file(&config).expect("remove");
	assert!(accept(&layout, &g).is_err(), "the lock is held");
	assert!(
		!config.exists(),
		"nothing was written while the lock was held"
	);
	drop(held);
	accept(&layout, &g).expect("free again");
}
