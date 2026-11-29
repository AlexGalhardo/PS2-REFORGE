//! The coalescer and the handler against a real settings store (EPIC-021, TASK-379).

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

mod support {
	pub mod key_matrix;
}

use std::fs;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use reforgeon_core::overlay_events::{
	Coalescer, FLUSH_INTERVAL_MS, MAX_DISTINCT_KEYS, OverlayEvent, OverlayHandler, PushResult,
	reject_reason,
};
use reforgeon_core::runtime_settings::OverlayToken;
use reforgeon_core::{Core, CoreDeps, CoreOptions, GameId, LockManager, LockName};
use serde_json::{Value, json};
use support::key_matrix::{Rig, rig};

const TOKEN: &str = "00112233445566778899aabbccddeeff";

fn change(key: &str, value: Value) -> OverlayEvent {
	OverlayEvent::SettingChanged {
		key: key.to_owned(),
		value,
	}
}

fn game_file(rig: &Rig) -> String {
	fs::read_to_string(rig.core.layout().settings_path(&rig.game)).unwrap_or_default()
}

fn untouched(rig: &Rig) {
	assert!(!rig.core.layout().settings_path(&rig.game).exists());
	assert!(
		!rig.core.layout().config_path().exists() || {
			let text = fs::read_to_string(rig.core.layout().config_path()).unwrap_or_default();
			!text.contains("overlay") && !text.contains("audio")
		}
	);
}

#[test]
fn overlay_apply_the_last_value_of_a_burst_is_the_one_stored() {
	let rig = rig();
	let mut co = Coalescer::new();
	assert_eq!(
		co.push(change("video.fps_limit", json!(30))),
		PushResult::Accepted
	);
	for n in 31..=200 {
		assert_eq!(
			co.push(change("video.fps_limit", json!(n))),
			PushResult::Replaced
		);
	}
	assert_eq!(co.pending_keys(), 1);
	let report = co.flush(&rig.core, &rig.game);
	assert_eq!(report.applied, ["video.fps_limit"]);
	assert_eq!(report.rejected.len(), 0);
	assert_eq!(
		rig.core
			.settings()
			.get("video.fps_limit", Some(&rig.game))
			.expect("get")
			.value,
		json!(200)
	);
	assert_eq!(co.pending_keys(), 0);
	assert!(game_file(&rig).contains("fps_limit = 200"));
}

#[test]
fn overlay_apply_a_global_only_an_invalid_and_an_unknown_key_change_nothing() {
	let rig = rig();
	let bad: Vec<(&str, Value, &str)> = vec![
		("overlay.hotkey", json!("F2"), "global-key"),
		("audio.output_device", json!("Evil"), "global-key"),
		("overlay.scale", json!(150), "global-key"),
		("video.fps_limit", json!(5), "invalid-value"),
		("video.fps_limit", json!("60"), "invalid-value"),
		("video.msaa", json!(4), "invalid-value"),
		("video.texture_filter", json!(true), "invalid-value"),
		("audio.volume", json!(101), "invalid-value"),
		("audio.volume", json!(50.5), "invalid-value"),
		("audio.volume", json!(null), "invalid-value"),
		("no.such.key", json!(1), "unknown-key"),
		("../config", json!(1), "unknown-key"),
		("..\\config", json!(1), "unknown-key"),
		(
			"paths.library_dirs",
			json!(["/etc"]),
			"unknown-key-or-global",
		),
		(
			"engine.commit",
			json!("0".repeat(40)),
			"unknown-key-or-global",
		),
		("", json!(1), "unknown-key"),
		("video.fps_limit\u{0}", json!(60), "unknown-key"),
	];
	for (key, value, why) in bad {
		let mut co = Coalescer::new();
		co.push(change(key, value.clone()));
		let report = co.flush(&rig.core, &rig.game);
		assert!(report.applied.is_empty(), "{key} = {value}");
		let [(got_key, got)] = report.rejected.as_slice() else {
			panic!("{key}: {report:?}");
		};
		assert_eq!(got_key, key);
		if why == "unknown-key-or-global" {
			assert!(
				*got == "unknown-key" || *got == "global-key",
				"{key}: {got}"
			);
		} else {
			assert_eq!(*got, why, "{key} = {value}");
		}
	}
	untouched(&rig);
}

#[test]
fn overlay_apply_a_mixed_batch_stores_only_what_is_valid() {
	let rig = rig();
	let mut co = Coalescer::new();
	co.push(change("audio.volume", json!(40)));
	co.push(change("overlay.hotkey", json!("F2")));
	co.push(change("video.vsync", json!(false)));
	co.push(change("video.msaa", json!(4)));
	let report = co.flush(&rig.core, &rig.game);
	assert_eq!(report.applied, ["audio.volume", "video.vsync"]);
	assert_eq!(report.rejected.len(), 2);
	let text = game_file(&rig);
	assert!(
		text.contains("volume = 40") && text.contains("vsync = false"),
		"{text}"
	);
	assert!(!text.contains("hotkey") && !text.contains("msaa"), "{text}");
}

#[test]
fn overlay_apply_cross_key_rules_hold_inside_a_batch() {
	let rig = rig();
	let mut co = Coalescer::new();
	// Keys are applied in key order: fps_floor comes before fps_limit.
	co.push(change("video.fps_limit", json!(30)));
	co.push(change("video.fps_floor", json!(60)));
	let report = co.flush(&rig.core, &rig.game);
	assert_eq!(report.applied, ["video.fps_floor"]);
	assert_eq!(
		report.rejected,
		[("video.fps_limit".to_owned(), "invalid-value")]
	);
}

#[test]
fn overlay_apply_the_key_cap_drops_new_keys_only() {
	let mut co = Coalescer::new();
	for i in 0..MAX_DISTINCT_KEYS {
		assert_eq!(
			co.push(change(&format!("video.k{i:03}"), json!(i))),
			PushResult::Accepted
		);
	}
	assert_eq!(
		co.push(change("video.one_more", json!(1))),
		PushResult::DroppedKeyCap
	);
	assert_eq!(co.pending_keys(), MAX_DISTINCT_KEYS);
	// A key that is already pending is replaced, never dropped, even at the cap.
	assert_eq!(
		co.push(change("video.k007", json!(99))),
		PushResult::Replaced
	);
	assert_eq!(co.push(OverlayEvent::Opened), PushResult::NotASetting);
	// The largest entries the parser lets through keep the set under the documented bound.
	let mut full = Coalescer::new();
	for i in 0..1000 {
		full.push(change(&format!("{i:0>256}"), json!("v".repeat(256))));
	}
	assert!(full.pending_bytes() <= 262_144, "{}", full.pending_bytes());
	assert_eq!(full.pending_keys(), MAX_DISTINCT_KEYS);
}

#[test]
fn overlay_apply_a_held_settings_lock_drops_the_batch_and_returns() {
	let tmp = tempfile::tempdir().expect("tempdir");
	let core = Core::open_with(
		CoreOptions {
			data_dir: tmp.path().join("data"),
			offline: false,
		},
		CoreDeps::default().with_lock_timeout(Duration::from_millis(150)),
	)
	.expect("open");
	let game = GameId::new("SLUS-21672").expect("id");
	fs::create_dir_all(core.layout().game_dir(&game)).expect("game dir");
	let layout = core.layout().clone();
	let (held_tx, held_rx) = mpsc::channel();
	let (release_tx, release_rx) = mpsc::channel::<()>();
	let holder = thread::spawn(move || {
		let _guard = LockManager::new(&layout)
			.acquire(&LockName::Settings)
			.expect("lock");
		held_tx.send(()).expect("signal");
		let _ = release_rx.recv();
	});
	held_rx.recv().expect("lock held");
	let mut co = Coalescer::new();
	co.push(change("audio.volume", json!(10)));
	co.push(change("video.vsync", json!(false)));
	let started = Instant::now();
	let report = co.flush(&core, &game);
	assert!(
		started.elapsed() < Duration::from_secs(5),
		"{:?}",
		started.elapsed()
	);
	assert_eq!(report.batch_failure, Some("lock-timeout"));
	assert_eq!(report.applied.len(), 0);
	assert_eq!(report.rejected.len(), 2);
	assert!(!core.layout().settings_path(&game).exists());
	release_tx.send(()).expect("release");
	holder.join().expect("holder");
	// Once the lock is free the same key can be stored again.
	co.push(change("audio.volume", json!(10)));
	assert_eq!(co.flush(&core, &game).applied, ["audio.volume"]);
}

#[test]
fn overlay_apply_an_io_error_or_a_missing_game_never_panics() {
	let rig = rig();
	// The settings file is a directory: reading it fails.
	fs::create_dir_all(rig.core.layout().settings_path(&rig.game)).expect("dir in the way");
	let mut co = Coalescer::new();
	co.push(change("audio.volume", json!(10)));
	let report = co.flush(&rig.core, &rig.game);
	assert!(report.batch_failure.is_some(), "{report:?}");
	assert_eq!(report.applied.len(), 0);
	let other = GameId::new("SLUS-00000").expect("id");
	co.push(change("audio.volume", json!(10)));
	let report = co.flush(&rig.core, &other);
	assert_eq!(report.batch_failure, Some("unknown-game"));
}

#[test]
fn overlay_apply_reasons_come_from_the_registered_codes() {
	let rig = rig();
	let settings = rig.core.settings();
	let e = settings.set("no.such", "1", None).expect_err("unknown");
	assert_eq!(reject_reason(&e), "unknown-key");
	let e = settings
		.set("video.fps_limit", "5", None)
		.expect_err("range");
	assert_eq!(reject_reason(&e), "invalid-value");
	let e = settings
		.set("overlay.hotkey", "F2", Some(&rig.game))
		.expect_err("scope");
	assert_eq!(reject_reason(&e), "global-key");
}

fn handler(rig: &Rig) -> OverlayHandler {
	OverlayHandler::new(
		OverlayToken::from_hex(TOKEN).expect("token"),
		rig.game.clone(),
		rig.core.settings(),
	)
}

fn line(body: &Value) -> String {
	format!("@@reforge-overlay {body}")
}

fn event(name: &str, extra: &Value) -> String {
	let mut body = json!({"token": TOKEN, "event": name});
	if let (Some(map), Some(more)) = (body.as_object_mut(), extra.as_object()) {
		map.extend(more.clone());
	}
	line(&body)
}

fn set(key: &str, value: impl Into<Value>) -> String {
	let value: Value = value.into();
	event(
		"overlay.setting_changed",
		&json!({"key": key, "value": value, "scope": "game"}),
	)
}

#[test]
fn overlay_apply_the_handler_flushes_on_the_interval_on_close_and_at_the_end() {
	let rig = rig();
	let h = handler(&rig);
	let t0 = Instant::now();
	let step = Duration::from_millis(FLUSH_INTERVAL_MS);
	// Inside the interval nothing is stored yet.
	let out = h.handle_line(&set("audio.volume", json!(10)), t0 + step / 5);
	assert!(out.accepted && out.changed.is_empty());
	assert_eq!(game_file(&rig), "");
	// A line after the interval stores the last value of the burst.
	h.handle_line(&set("audio.volume", json!(20)), t0 + step / 2);
	let out = h.handle_line(
		&set("audio.volume", json!(30)),
		t0 + step + Duration::from_millis(1),
	);
	assert!(out.accepted);
	// The writer thread stores it; the output thread never waits for it.
	h.wait_idle();
	assert_eq!(h.drain_changed(), ["audio.volume"]);
	assert!(game_file(&rig).contains("volume = 30"));
	// A closing menu flushes at once.
	h.handle_line(
		&set("video.vsync", json!(false)),
		t0 + step + Duration::from_millis(2),
	);
	assert!(!game_file(&rig).contains("vsync"));
	let out = h.handle_line(
		&event("overlay.closed", &json!({"paused_ms": 1500})),
		t0 + step + Duration::from_millis(3),
	);
	assert!(out.accepted);
	h.wait_idle();
	assert_eq!(h.drain_changed(), ["video.vsync"]);
	// The end of the run flushes what is left.
	h.handle_line(
		&set("video.aspect", json!("16:9")),
		t0 + step + Duration::from_millis(4),
	);
	let (report, changed) = h.finish(None);
	assert_eq!(changed, ["video.aspect"]);
	assert_eq!(report.paused_ms, 1500);
	assert_eq!(
		report.applied,
		["audio.volume", "video.aspect", "video.vsync"]
	);
	assert_eq!(report.dropped(), 0);
}

#[test]
fn overlay_apply_the_idle_call_stores_the_last_change_of_a_quiet_run() {
	let rig = rig();
	let h = handler(&rig);
	let t0 = Instant::now();
	h.handle_line(&set("audio.volume", json!(55)), t0);
	assert_eq!(h.idle(t0 + Duration::from_millis(100)).len(), 0);
	h.idle(t0 + Duration::from_millis(300));
	h.wait_idle();
	assert_eq!(h.drain_changed(), ["audio.volume"]);
	assert_eq!(
		h.idle(t0 + Duration::from_secs(5)).len(),
		0,
		"nothing pending"
	);
	assert!(game_file(&rig).contains("volume = 55"));
}

#[test]
fn overlay_apply_the_handler_counts_what_it_drops_by_reason() {
	let rig = rig();
	let h = handler(&rig);
	let now = Instant::now();
	let mut wrong_token = set("audio.volume", json!(1));
	wrong_token = wrong_token.replace(TOKEN, &"0".repeat(32));
	for text in [
		wrong_token.as_str(),
		"@@reforge-overlay nope",
		"plain text",
		&set("overlay.hotkey", json!("F2")),
		&set("no.such.key", json!(1)),
		&set("video.msaa", json!(4)),
		&event(
			"overlay.capabilities",
			&json!({"live": ["video.fps_limit"]}),
		),
		&event("overlay.opened", &json!({})),
	] {
		h.handle_line(text, now);
	}
	let tap = reforgeon_core::engine::TapStats {
		oversized: 2,
		over_rate: 3,
		over_byte_cap: 4,
		..reforgeon_core::engine::TapStats::default()
	};
	let (report, _) = h.finish(Some(&tap));
	let expected: std::collections::BTreeMap<String, u64> = [
		("byte-cap", 4),
		("global-key", 1),
		("invalid-json", 1),
		("invalid-value", 1),
		("no-prefix", 1),
		("rate", 3),
		("too-long", 2),
		("unknown-key", 1),
		("wrong-token", 1),
	]
	.into_iter()
	.map(|(k, v)| (k.to_owned(), v))
	.collect();
	assert_eq!(report.reasons, expected);
	assert_eq!(report.dropped(), 15);
	assert_eq!(report.opened, 1);
	assert_eq!(
		report.capabilities.map(|c| c.live),
		Some(vec!["video.fps_limit".to_owned()])
	);
	untouched(&rig);
}

#[test]
fn overlay_apply_an_authenticated_line_is_accepted_even_when_its_event_is_dropped() {
	let rig = rig();
	let h = handler(&rig);
	let now = Instant::now();
	for i in 0..(MAX_DISTINCT_KEYS + 5) {
		let out = h.handle_line(&set(&format!("video.k{i:03}"), json!(i)), now);
		assert!(out.accepted, "a line with the token is never logged: {i}");
	}
	let (report, _) = h.finish(None);
	assert_eq!(report.reasons.get("key-cap"), Some(&5));
	assert_eq!(
		report.reasons.get("unknown-key"),
		Some(&(MAX_DISTINCT_KEYS as u64))
	);
}

#[test]
fn overlay_apply_per_game_keys_outside_the_menu_are_refused() {
	// Each has a per-game value, and none is in the menu: a game must not give the user's
	// consent to a lookup or weaken the protection of the saves.
	let rig = rig();
	for (key, value) in [
		("network.allow_patch_lookup", json!(true)),
		("saves.auto_backup", json!(false)),
		("saves.backup_retention", json!(1)),
	] {
		let mut co = Coalescer::new();
		co.push(change(key, value));
		let report = co.flush(&rig.core, &rig.game);
		assert_eq!(report.rejected, [(key.to_owned(), "global-key")]);
		assert_eq!(report.applied.len(), 0);
		untouched(&rig);
	}
	for (key, value) in [
		("run.scale", json!(2)),
		("run.fullscreen", json!(true)),
		("run.backend", json!("auto")),
	] {
		let mut co = Coalescer::new();
		co.push(change(key, value));
		assert_eq!(co.flush(&rig.core, &rig.game).applied, [key]);
	}
}

#[test]
fn overlay_apply_a_batch_that_is_valid_as_a_whole_is_stored_whatever_the_key_order() {
	let rig = rig();
	let mut co = Coalescer::new();
	co.push(change("video.fps_floor", json!(30)));
	co.push(change("video.dynamic_resolution", json!(true)));
	let report = co.flush(&rig.core, &rig.game);
	assert_eq!(report.rejected, []);
	assert_eq!(
		report.applied,
		["video.dynamic_resolution", "video.fps_floor"]
	);
	co.push(change("video.fps_limit", json!(40)));
	assert_eq!(co.flush(&rig.core, &rig.game).rejected, []);
	co.push(change("video.fps_floor", json!(60)));
	co.push(change("video.fps_limit", json!(90)));
	assert_eq!(co.flush(&rig.core, &rig.game).rejected, []);
}
