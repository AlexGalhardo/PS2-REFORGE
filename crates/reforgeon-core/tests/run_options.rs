//! EPIC-029 `TASK-572`, core half: the run options reach the engine request through the real
//! run path, in the priority the settings give them, and the two keys that now take effect
//! are no longer marked "not applied". The fake engine records the request it receives. What
//! the real runner does with the options is the business of the engine half and its tests.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::sync::atomic::Ordering;

use reforgeon_core::{GameRef, HasErrorCode, Source, registry};

#[path = "support/bounded.rs"]
mod bounded;
#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared with the build tests")]
mod fake_engine;
#[path = "support/games.rs"]
#[allow(dead_code, reason = "shared with the scan tests")]
mod games;

use games::Games;

const A: (&str, &str) = ("SLUS_216.72", "SLUS-21672");
const B: (&str, &str) = ("SLUS_200.01", "SLUS-20001");

/// The back ends that this host accepts in the settings and the engine request shows: `auto`
/// is always there and is not listed. There is no runner back end on macOS (`metal` is not one).
fn host_backends() -> &'static [(&'static str, &'static str)] {
	if cfg!(windows) {
		&[("dx12", "Dx12"), ("vulkan", "Vulkan")]
	} else if cfg!(target_os = "linux") {
		&[("vulkan", "Vulkan")]
	} else {
		&[]
	}
}

/// A back end that the settings refuse on this host.
fn refused_backend() -> &'static str {
	if cfg!(target_os = "macos") {
		"dx12"
	} else {
		"metal"
	}
}

fn last_request(g: &Games, game: &str) -> String {
	g.engine
		.recorded()
		.into_iter()
		.rev()
		.find(|r| r.contains(game))
		.expect("a request for the game")
}

fn options_of(request: &str) -> &str {
	let start = request.find("options: RunOptions").expect("the options");
	let rest = &request[start..];
	&rest[..rest.find('}').expect("end of the options")]
}

#[test]
fn the_default_sends_no_back_end_and_a_window() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	g.build(&a);
	g.run(&a);
	let options = last_request(&g, A.1);
	let options = options_of(&options);
	assert!(options.contains("backend: Auto"), "{options}");
	assert!(options.contains("fullscreen: false"), "{options}");
	assert!(options.contains("scale: 1"), "{options}");
}

#[test]
fn each_back_end_of_this_host_reaches_the_request() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	g.build(&a);
	let s = g.core.settings();
	for (setting, typed) in host_backends() {
		s.set("run.backend", setting, None).expect("set");
		g.run(&a);
		let request = last_request(&g, A.1);
		assert!(
			options_of(&request).contains(&format!("backend: {typed}")),
			"{setting}: {request}"
		);
	}
	s.set("run.backend", "auto", None).expect("auto");
	g.run(&a);
	assert!(options_of(&last_request(&g, A.1)).contains("backend: Auto"));
}

#[test]
fn a_game_value_beats_the_global_one_and_unset_returns_to_it() {
	let Some(&(global, global_typed)) = host_backends().first() else {
		return;
	};
	let g = Games::new();
	let a = g.add(A.0, A.1);
	let b = g.add(B.0, B.1);
	g.build(&a);
	g.build(&b);
	let s = g.core.settings();
	s.set("run.backend", global, None).expect("global");
	s.set("run.fullscreen", "true", None).expect("global");
	s.set("run.backend", "auto", Some(&a)).expect("game");
	s.set("run.fullscreen", "false", Some(&a)).expect("game");

	g.run(&a);
	let request = last_request(&g, A.1);
	assert!(options_of(&request).contains("backend: Auto"), "{request}");
	assert!(
		options_of(&request).contains("fullscreen: false"),
		"{request}"
	);
	g.run(&b);
	let request = last_request(&g, B.1);
	assert!(
		options_of(&request).contains(&format!("backend: {global_typed}")),
		"{request}"
	);
	assert!(
		options_of(&request).contains("fullscreen: true"),
		"{request}"
	);

	s.unset("run.backend", Some(&a)).expect("unset");
	s.unset("run.fullscreen", Some(&a)).expect("unset");
	g.run(&a);
	let request = last_request(&g, A.1);
	assert!(
		options_of(&request).contains(&format!("backend: {global_typed}")),
		"{request}"
	);
	assert!(
		options_of(&request).contains("fullscreen: true"),
		"{request}"
	);
}

#[test]
fn a_stored_window_mode_decides_full_screen_and_a_game_value_beats_it() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	g.build(&a);
	let s = g.core.settings();
	let fullscreen_in_request = |g: &Games| {
		g.run(&a);
		options_of(&last_request(g, A.1)).contains("fullscreen: true")
	};
	s.set("run.fullscreen", "true", None).expect("set");
	assert!(fullscreen_in_request(&g), "run.fullscreen alone");
	// D-10: a stored window mode decides, in either direction.
	s.set("video.window_mode", "windowed", None).expect("mode");
	assert!(!fullscreen_in_request(&g), "windowed beats run.fullscreen");
	s.set("run.fullscreen", "false", None).expect("set");
	s.set("video.window_mode", "fullscreen", None)
		.expect("mode");
	assert!(fullscreen_in_request(&g), "the mode fullscreen");
	// A game value of the window mode beats the global one.
	s.set("video.window_mode", "borderless", Some(&a))
		.expect("game mode");
	assert!(
		!fullscreen_in_request(&g),
		"a game mode beats the global mode"
	);
	assert_eq!(
		s.get("run.fullscreen", Some(&a)).expect("get").source,
		Source::Game
	);
}

#[test]
fn every_scale_of_the_setting_reaches_the_request_unchanged() {
	// The runner stops at 4 (docs/engine/runner-options.md); the setting allows 8 and the core
	// passes it as it is. Whether to refuse more than 4 is an open question of the report.
	let g = Games::new();
	let a = g.add(A.0, A.1);
	g.build(&a);
	let s = g.core.settings();
	for scale in 1..=8 {
		s.set("run.scale", &scale.to_string(), None).expect("set");
		g.run(&a);
		let request = last_request(&g, A.1);
		assert!(
			options_of(&request).contains(&format!("scale: {scale}")),
			"{scale}: {request}"
		);
	}
}

#[test]
fn a_back_end_this_host_refuses_starts_nothing_and_gives_rf_cfg_002() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	g.build(&a);
	let refused = refused_backend();
	// Only a hand-edited file can hold it: `config set` refuses it first.
	assert_eq!(
		g.core
			.settings()
			.set("run.backend", refused, None)
			.expect_err("refused by the setting")
			.code(),
		Some("RF-CFG-002")
	);
	std::fs::write(
		g.core.layout().config_path(),
		format!("[run]\nbackend = \"{refused}\"\n"),
	)
	.expect("hand-edited config");
	let before = g.engine.runs_started.load(Ordering::SeqCst);
	let Err(err) = g.core.run(&GameRef::Id(a.clone()), None) else {
		panic!("the run must be refused before a job starts");
	};
	assert_eq!(err.code(), Some("RF-CFG-002"));
	assert_eq!(g.engine.runs_started.load(Ordering::SeqCst), before);
}

/// Settings files that must be refused, with the error code of each. `mark` stands for private
/// text.
fn bad_settings(mark: &str) -> Vec<(String, &'static str)> {
	let value = "RF-CFG-002";
	let file = "RF-CFG-003";
	let backend = |v: &str| {
		format!(
			"[run]
backend = {v}
"
		)
	};
	let mut cases = vec![
		(backend(&format!("\"dx12 --{mark}\"")), value),
		(backend(&format!("[\"{mark}\"]")), value),
		(backend(&format!("\"{}\"", "x".repeat(1 << 19))), value),
		(backend(&format!("\"{}\"", "x".repeat(1 << 20))), file),
		(
			backend(
				"\"auto\"
backend = \"dx12\"",
			),
			file,
		),
		(
			"[run
backend = "
				.to_owned(),
			file,
		),
		(
			format!(
				"[run]
fullscreen = \"{mark}\"
"
			),
			value,
		),
		(
			format!(
				"[video]
window_mode = \"{mark}\"
"
			),
			value,
		),
		(
			"[run]
fullscreen = 1
"
			.to_owned(),
			value,
		),
	];
	cases.extend(["\"DX12\"", "\"\"", "1"].map(|v| (backend(v), value)));
	cases.extend(["9", "-1", "1.5", "4294967297"].map(|n| {
		(
			format!(
				"[run]
scale = {n}
"
			),
			value,
		)
	}));
	cases
}

/// A stored value is untrusted: whatever it holds, it is one of the fixed choices or the run is
/// refused before a job exists. The errors hold no path and do not repeat the value.
#[test]
fn a_damaged_or_very_large_stored_value_starts_no_job_and_is_not_repeated() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	g.build(&a);
	let mark = "PRIVATE-MARK";
	let cases = bad_settings(mark);
	let data = g.data().to_string_lossy().into_owned();
	for file in [
		g.core.layout().config_path(),
		g.core.layout().settings_path(&a),
	] {
		let before = std::fs::read(&file).ok();
		for (text, code) in &cases {
			std::fs::write(&file, text).expect("hand-edited file");
			let short: String = text.chars().take(60).collect();
			let sub = g.core.subscribe();
			let runs = g.engine.runs_started.load(Ordering::SeqCst);
			let Err(err) = g.core.run(&GameRef::Id(a.clone()), None) else {
				panic!("{short}: the run must be refused before a job starts");
			};
			assert_eq!(err.code(), Some(*code), "{short}");
			let shown = format!("{err:?} {err}");
			assert!(!shown.contains(mark), "{short}: {shown}");
			assert!(!shown.contains(&data), "{short}: {shown}");
			assert!(shown.len() < 2000, "{short}: {} bytes", shown.len());
			assert_eq!(
				g.engine.runs_started.load(Ordering::SeqCst),
				runs,
				"{short}"
			);
			assert!(
				sub.recv_timeout(std::time::Duration::from_millis(20))
					.is_none(),
				"{short}: an event was sent"
			);
		}
		match before {
			Some(bytes) => std::fs::write(&file, bytes).expect("restore"),
			None => std::fs::remove_file(&file).expect("restore"),
		}
	}
	// With the files as they were, the same game runs.
	g.run(&a);
}

#[test]
fn back_end_and_full_screen_are_applied_and_the_menu_only_keys_are_not() {
	let marked: Vec<&str> = registry()
		.iter()
		.filter(|k| !k.applied)
		.map(|k| k.name)
		.collect();
	assert!(!marked.contains(&"run.backend"), "{marked:?}");
	assert!(!marked.contains(&"run.fullscreen"), "{marked:?}");
	assert!(!marked.contains(&"run.scale"), "{marked:?}");
	// The 29 keys of the in-game menu keep their flag: no runner reads them.
	assert_eq!(marked.len(), 29, "{marked:?}");
	let g = Games::new();
	let a = g.add(A.0, A.1);
	for key in ["run.backend", "run.fullscreen", "run.scale"] {
		assert!(
			!g.core
				.settings()
				.get(key, Some(&a))
				.expect("get")
				.not_applied,
			"{key}"
		);
	}
	for key in ["overlay.enabled", "video.vsync", "audio.volume"] {
		assert!(
			g.core
				.settings()
				.get(key, Some(&a))
				.expect("get")
				.not_applied,
			"{key}"
		);
	}
}
