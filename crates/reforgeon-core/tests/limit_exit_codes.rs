//! EPIC-029, D-071: the exit code of `RF-ENGINE-007` (a child stopped at a limit) and the
//! other engine errors, from the job failure through the core error and the JSON event. The
//! fake engine raises the error the real supervisor raises; the supervisor itself is tested in
//! the engine crate.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::time::Duration;

use reforgeon_core::{GameRef, HasErrorCode, JobHandle};
use serde_json::Value;

#[path = "support/bounded.rs"]
mod bounded;
#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared with the build tests")]
mod fake_engine;
#[path = "support/games.rs"]
#[allow(dead_code, reason = "shared with the scan tests")]
mod games;

use bounded::WaitBounded;
use fake_engine::{BuildScript, RunScript};
use games::Games;

const A: (&str, &str) = ("SLUS_216.72", "SLUS-21672");

/// The code and the exit code of the job's `job.failed` event, which decides the process exit.
fn failure(g: &Games, submit: impl FnOnce() -> JobHandle) -> (String, i64) {
	let sub = g.core.subscribe();
	let handle = submit();
	let id = handle.id().as_str().to_owned();
	let err = handle.wait_bounded().expect_err("the job fails");
	let mut failed: Option<Value> = None;
	while let Some(event) = sub.recv_timeout(Duration::from_millis(500)) {
		let json = event.to_json();
		if json["job_id"] == id.as_str() && json["event"] == "job.failed" {
			failed = Some(json);
			break;
		}
	}
	let failed = failed.expect("a job.failed event");
	assert_eq!(err.code(), failed["code"].as_str(), "{failed}");
	(
		failed["code"].as_str().expect("code").to_owned(),
		failed["exit_code"].as_i64().expect("exit code"),
	)
}

fn built() -> (Games, reforgeon_core::GameId) {
	let g = Games::new();
	let a = g.add(A.0, A.1);
	(g, a)
}

#[test]
fn a_build_stopped_at_a_limit_gives_rf_engine_007_and_exit_21() {
	let (g, a) = built();
	g.engine.set_build(BuildScript::Limit);
	let (code, exit) = failure(&g, || {
		g.core.build(&GameRef::Id(a.clone()), None).expect("submit")
	});
	assert_eq!((code.as_str(), exit), ("RF-ENGINE-007", 21));
}

#[test]
fn a_preparation_stopped_at_a_limit_keeps_exit_21_until_the_sdd_gives_one() {
	// SDD-000 section 6.3 names only a build and a run; the table's 21 is kept for preparation.
	let g = Games::new();
	g.engine
		.prepare_limit
		.store(true, std::sync::atomic::Ordering::SeqCst);
	let (code, exit) = failure(&g, || g.core.engine_prepare().expect("submit"));
	assert_eq!((code.as_str(), exit), ("RF-ENGINE-007", 21));
}

#[test]
fn the_other_engine_errors_keep_their_exit_codes_in_both_operations() {
	let (g, a) = built();
	g.engine.set_build(BuildScript::FailAtStage(3));
	let (code, exit) = failure(&g, || {
		g.core.build(&GameRef::Id(a.clone()), None).expect("submit")
	});
	assert_eq!((code.as_str(), exit), ("RF-ENGINE-004", 21));

	g.engine.set_build(BuildScript::Succeed);
	g.build(&a);
	g.engine.set_run(RunScript::Fail);
	let (code, exit) = failure(&g, || {
		g.core.run(&GameRef::Id(a.clone()), None).expect("submit")
	});
	assert_eq!((code.as_str(), exit), ("RF-ENGINE-006", 22));
}

#[test]
fn a_run_stopped_at_a_limit_gives_rf_engine_007_and_exit_22() {
	let (g, a) = built();
	g.build(&a);
	g.engine.set_run(RunScript::Limit);
	let (code, exit) = failure(&g, || {
		g.core.run(&GameRef::Id(a.clone()), None).expect("submit")
	});
	assert_eq!((code.as_str(), exit), ("RF-ENGINE-007", 22));
}
