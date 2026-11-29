//! The accept, reject and scope matrix every registry key of EPIC-021 goes through.

#![allow(dead_code, reason = "shared by several integration test files")]
#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;

use reforgeon_core::{Core, CoreOptions, GameId, HasErrorCode, registry};
use serde_json::{Value, json};
use tempfile::TempDir;

pub struct Rig {
	pub dir: TempDir,
	pub core: Core,
	pub game: GameId,
}

pub fn rig() -> Rig {
	let dir = tempfile::tempdir().expect("tempdir");
	let core = Core::open(CoreOptions {
		data_dir: dir.path().join("data"),
		offline: false,
	})
	.expect("open");
	let game = GameId::new("SLUS-21672").expect("id");
	fs::create_dir_all(core.layout().game_dir(&game)).expect("game dir");
	Rig { dir, core, game }
}

/// What one key accepts and rejects.
pub struct Spec<'a> {
	pub key: &'a str,
	pub per_game: bool,
	pub default: Value,
	/// Texts as typed in `config set`, with the value they store.
	pub valid: &'a [(&'a str, Value)],
	pub invalid: &'a [&'a str],
}

/// Runs the matrix: registry entry, defaults, every valid text (global and, when allowed, per
/// game), every invalid text refused with `RF-CFG-002` and the file left alone, and the
/// refusal of a per-game value for a global-only key.
pub fn check(spec: &Spec<'_>) {
	check_with(spec, &[]);
}

/// [`check`] after storing the `(key, text)` pairs of `prepare` globally, for a key whose valid
/// values depend on another one.
pub fn check_with(spec: &Spec<'_>, prepare: &[(&str, &str)]) {
	let rig = rig();
	let settings = rig.core.settings();
	for (key, text) in prepare {
		settings.set(key, text, None).expect(text);
	}
	let info = registry()
		.into_iter()
		.find(|k| k.name == spec.key)
		.expect("the key is in the registry");
	assert_eq!(info.default, spec.default, "{} default", spec.key);
	assert_eq!(info.per_game, spec.per_game, "{} scope", spec.key);
	// No engine reads the key until the runtime half of EPIC-021 exists.
	assert!(!info.applied, "{} is marked applied", spec.key);
	let got = settings.get(spec.key, None).expect("get");
	assert_eq!(
		(got.value, got.source.as_str()),
		(spec.default.clone(), "default")
	);

	for (text, stored) in spec.valid {
		let set = settings.set(spec.key, text, None).expect(text);
		assert_eq!(&set.value, stored, "{} = {text}", spec.key);
		assert_eq!(set.source.as_str(), "global");
		if spec.per_game {
			let set = settings.set(spec.key, text, Some(&rig.game)).expect(text);
			assert_eq!((&set.value, set.source.as_str()), (stored, "game"));
		}
	}
	let file = rig.core.layout().config_path();
	let before = fs::read(&file).expect("config file");
	for bad in spec.invalid {
		let err = settings.set(spec.key, bad, None).expect_err(bad);
		assert_eq!(err.code(), Some("RF-CFG-002"), "{} = {bad:?}", spec.key);
	}
	assert_eq!(
		fs::read(&file).expect("config file"),
		before,
		"{}",
		spec.key
	);

	if !spec.per_game {
		let (text, _) = spec.valid.first().expect("a valid sample");
		let err = settings
			.set(spec.key, text, Some(&rig.game))
			.expect_err("global-only key");
		assert_eq!(err.code(), Some("RF-CFG-004"), "{}", spec.key);
		assert!(!rig.core.layout().settings_path(&rig.game).exists());
	}
	let back = settings.unset(spec.key, None).expect("unset");
	assert_eq!(back.value, spec.default);
}

pub fn bools(key: &str, per_game: bool, default: bool) {
	check(&Spec {
		key,
		per_game,
		default: json!(default),
		valid: &[("true", json!(true)), ("false", json!(false))],
		invalid: &["yes", "1", "True", "", "on"],
	});
}

pub fn ints(key: &str, per_game: bool, default: i64, min: i64, max: i64) {
	let (lo, hi) = (min.to_string(), max.to_string());
	let (below, above) = ((min - 1).to_string(), (max + 1).to_string());
	check(&Spec {
		key,
		per_game,
		default: json!(default),
		valid: &[(lo.as_str(), json!(min)), (hi.as_str(), json!(max))],
		invalid: &[below.as_str(), above.as_str(), "abc", "1.5", ""],
	});
}

pub fn choices(key: &str, per_game: bool, default: &str, options: &[&str], bad: &[&str]) {
	let valid: Vec<(&str, Value)> = options.iter().map(|o| (*o, json!(o))).collect();
	check(&Spec {
		key,
		per_game,
		default: json!(default),
		valid: &valid,
		invalid: bad,
	});
}
