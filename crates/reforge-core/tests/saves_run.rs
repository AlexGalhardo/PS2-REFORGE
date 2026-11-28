//! The run job and the saves: the pre-launch card check and the automatic backup.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fs;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use reforge_core::engine::BuildId;
use reforge_core::{CardPolicy, CoreError, GameRef, HasErrorCode, Subscription};
use serde_json::Value;

#[path = "support/bounded.rs"]
mod bounded;
#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared with the other core tests")]
mod fake_engine;
#[path = "support/games.rs"]
#[allow(dead_code, reason = "shared with the other core tests")]
mod games;
#[path = "support/links.rs"]
#[allow(dead_code, reason = "shared with the other core tests")]
mod links;
#[path = "support/saves_rig.rs"]
#[allow(dead_code, reason = "shared with the other saves tests")]
mod saves_rig;

use bounded::WaitBounded;
use saves_rig::{Rig, TestFaults, pattern};

fn collect(sub: &Subscription, job: &str) -> Vec<Value> {
	let mut out = Vec::new();
	while let Some(event) = sub.recv_timeout(Duration::from_millis(500)) {
		let json = event.to_json();
		if json["job_id"] != job {
			continue;
		}
		let end = matches!(json["event"].as_str(), Some("job.finished" | "job.failed"));
		out.push(json);
		if end {
			break;
		}
	}
	out
}

fn run_build(rig: &Rig, build: Option<&BuildId>) -> (Result<Value, CoreError>, Vec<Value>) {
	let sub = rig.core().subscribe();
	let handle = rig
		.core()
		.run(&GameRef::Id(rig.id.clone()), build)
		.expect("submit");
	let id = handle.id().as_str().to_owned();
	let result = handle.wait_bounded().map(|r| r.0);
	(result, collect(&sub, &id))
}

fn rig_with(policy: CardPolicy) -> (Rig, Arc<TestFaults>) {
	let faults = Arc::new(TestFaults::default());
	let f = faults.clone();
	let rig = Rig::with_deps(move |deps| deps.with_saves_faults(f).with_card_policy(policy));
	rig.games.build(&rig.id);
	(rig, faults)
}

#[test]
fn the_card_check_stops_a_run_on_a_card_the_policy_refuses_and_names_a_backup() {
	let (rig, faults) = rig_with(CardPolicy {
		max_bytes: 64 * 1024 * 1024,
		accepted_sizes: Some(vec![16]),
	});
	let backup = "20261128T120000Z";
	rig.make_backup(backup, "manual", &[("card.ps2", &pattern(16, 1))]);
	let card = pattern(15, 2);
	rig.write("card.ps2", &card);
	let (result, events) = run_build(&rig, None);
	let err = result.expect_err("the run is refused");
	assert_eq!(err.code(), Some("RF-IO-007"));
	assert_eq!(err.exit_code(), 30);
	assert!(
		err.detail()
			.is_some_and(|d| d.contains(&format!("restore available: {backup}"))),
		"{:?}",
		err.detail()
	);
	assert_eq!(rig.read("card.ps2"), card, "the card is byte-identical");
	assert_eq!(rig.games.engine.runs_started.load(Ordering::SeqCst), 0);
	assert_eq!(events.last().expect("last")["event"], "job.failed");
	assert_eq!(faults.opens.load(Ordering::SeqCst), 0);
}

#[test]
fn with_the_default_policy_the_same_card_runs() {
	let (rig, _faults) = rig_with(CardPolicy::default());
	rig.write("card.ps2", &pattern(15, 2));
	let (result, _events) = run_build(&rig, None);
	assert_eq!(result.expect("run")["exit_code"], 0);
	assert_eq!(rig.read("card.ps2"), pattern(15, 2));
}

#[test]
fn a_refused_card_without_any_backup_says_so() {
	let (rig, _faults) = rig_with(CardPolicy {
		max_bytes: 10,
		accepted_sizes: None,
	});
	rig.write("card.ps2", &pattern(15, 2));
	let err = run_build(&rig, None).0.expect_err("over the cap");
	assert_eq!(err.code(), Some("RF-IO-007"));
	assert!(
		err.detail()
			.is_some_and(|d| d.contains("no backup is available"))
	);
}

#[test]
fn a_directory_named_card_ps2_fails_the_run() {
	let (rig, _faults) = rig_with(CardPolicy::default());
	fs::create_dir_all(rig.saves().join("card.ps2")).expect("directory");
	let err = run_build(&rig, None).0.expect_err("not a file");
	assert_eq!(err.code(), Some("RF-IO-007"));
	assert_eq!(rig.games.engine.runs_started.load(Ordering::SeqCst), 0);
}

#[test]
fn no_card_is_not_an_error_and_the_engine_gets_the_card_path_under_saves() {
	let (rig, _faults) = rig_with(CardPolicy::default());
	let check = rig.core().saves().check_card(&rig.id).expect("check");
	assert!(!check.present && check.valid && check.size.is_none());
	let (result, _events) = run_build(&rig, None);
	result.expect("a game with no card runs");
	let expected = format!("{:?}", rig.saves().join("card.ps2"));
	let requests = rig.games.engine.recorded();
	let request = requests.last().expect("a run request");
	assert!(
		request.contains(&expected),
		"the request names games/<GameId>/saves/card.ps2: {request}"
	);
	assert!(
		rig.core()
			.layout()
			.saves_dir(&rig.id)
			.starts_with(rig.core().data_dir())
	);
}

#[test]
fn check_card_reports_the_size_and_the_reason() {
	let (rig, _faults) = rig_with(CardPolicy {
		max_bytes: 100,
		accepted_sizes: Some(vec![16]),
	});
	rig.write("card.ps2", &pattern(16, 1));
	let ok = rig.core().saves().check_card(&rig.id).expect("check");
	assert!(ok.present && ok.valid);
	assert_eq!(ok.size, Some(16));
	rig.write("card.ps2", &pattern(17, 1));
	let bad = rig.core().saves().check_card(&rig.id).expect("check");
	assert!(bad.present && !bad.valid);
	assert_eq!(bad.size, Some(17));
	assert!(bad.reason.is_some_and(|r| r.contains("policy")));
	rig.write("card.ps2", &pattern(101, 1));
	let over = rig.core().saves().check_card(&rig.id).expect("check");
	assert!(!over.valid);
	let unknown = reforge_core::GameId::new("SLES-00001").expect("id");
	assert_eq!(
		rig.core()
			.saves()
			.check_card(&unknown)
			.expect_err("unknown")
			.code(),
		Some("RF-LIB-001")
	);
}

#[test]
fn a_card_that_is_a_link_is_refused_by_the_check() {
	let (rig, _faults) = rig_with(CardPolicy::default());
	let real = rig.games.dir.path().join("real-card.bin");
	fs::write(&real, b"real").expect("real");
	if !links::link_made_or_skip(links::try_file_symlink(
		&real,
		&rig.saves().join("card.ps2"),
	)) {
		return;
	}
	let check = rig.core().saves().check_card(&rig.id).expect("check");
	assert!(check.present && !check.valid);
	assert_eq!(check.size, None);
	assert_eq!(
		run_build(&rig, None).0.expect_err("link").code(),
		Some("RF-IO-007")
	);
}
