//! Resolved settings reach the engine requests, end to end with the fake engine.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared with the build tests")]
mod fake_engine;

#[path = "support/bounded.rs"]
mod bounded;

#[path = "support/games.rs"]
#[allow(dead_code, reason = "shared with the scan tests")]
mod games;

use games::Games;
use reforgeon_core::Source;
use serde_json::json;

const A: (&str, &str) = ("SLUS_216.72", "SLUS-21672");
const B: (&str, &str) = ("SLUS_200.01", "SLUS-20001");

/// The last recorded engine request that mentions `needle`'s game.
fn last_request(g: &Games, game: &str) -> String {
	g.engine
		.recorded()
		.into_iter()
		.rev()
		.find(|r| r.contains(game))
		.expect("a request for the game")
}

#[test]
fn per_game_scale_beats_global_and_unset_returns_to_global() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	let b = g.add(B.0, B.1);
	g.build(&a);
	g.build(&b);
	let s = g.core.settings();
	s.set("run.scale", "2", None).expect("global");
	s.set("run.scale", "3", Some(&a)).expect("game a");

	g.run(&a);
	assert!(last_request(&g, A.1).contains("scale: 3"), "game a");
	g.run(&b);
	assert!(last_request(&g, B.1).contains("scale: 2"), "game b");

	s.unset("run.scale", Some(&a)).expect("unset");
	g.run(&a);
	assert!(
		last_request(&g, A.1).contains("scale: 2"),
		"back to the global value"
	);
}

#[test]
fn engine_jobs_reach_the_build_request_and_unset_resets_it() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	let s = g.core.settings();
	s.set("engine.jobs", "4", None).expect("set");
	g.build(&a);
	assert!(last_request(&g, A.1).contains("jobs: 4"));
	s.unset("engine.jobs", None).expect("unset");
	g.build(&a);
	assert!(last_request(&g, A.1).contains("jobs: 0"));
}

#[test]
fn backend_and_fullscreen_reach_the_request_and_are_applied() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	g.build(&a);
	let s = g.core.settings();
	let (backend, typed) = if cfg!(windows) {
		("dx12", "Dx12")
	} else if cfg!(target_os = "linux") {
		("vulkan", "Vulkan")
	} else {
		("auto", "Auto")
	};
	s.set("run.backend", backend, Some(&a)).expect("backend");
	s.set("run.fullscreen", "true", Some(&a))
		.expect("fullscreen");
	g.run(&a);
	let request = last_request(&g, A.1);
	assert!(request.contains("fullscreen: true"), "{request}");
	assert!(request.contains(&format!("backend: {typed}")), "{request}");
	for key in ["run.backend", "run.fullscreen"] {
		let r = s.get(key, Some(&a)).expect("get");
		assert!(!r.not_applied, "{key}");
		assert_eq!(r.source, Source::Game);
	}
}

#[test]
fn run_options_return_what_config_get_prints() {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	let s = g.core.settings();
	s.set("run.scale", "5", Some(&a)).expect("scale");
	s.set("run.fullscreen", "true", None).expect("fullscreen");
	let options = g.core.run_options(&a).expect("options");
	assert_eq!(
		json!(options.scale),
		s.get("run.scale", Some(&a)).expect("get").value
	);
	assert_eq!(
		json!(options.fullscreen),
		s.get("run.fullscreen", Some(&a)).expect("get").value
	);
}
