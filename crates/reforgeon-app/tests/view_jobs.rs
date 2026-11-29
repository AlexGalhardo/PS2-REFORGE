//! Job views, stages, failures and the session (EPIC-008 TASK-216, FR-RECOMP-009).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design; emptiness checks read best as asserts"
)]

mod common;

use std::time::{Duration, Instant};

use common::snapshot;
use reforgeon_app::view::jobs::{JobView, MAX_JOBS, STAGES, Session, StageState, failure};
use reforgeon_core::{
	Event, EventBody, FinishState, JobKind, JobState, LogLevel, LogSource, StageStatus,
};
use serde_json::{Value, json};

fn ev(job: &str, body: EventBody) -> Event {
	Event::new(Some(job.to_owned()), Some("SLUS-00000".to_owned()), body)
}

fn stage(job: &str, n: u8, status: StageStatus, ms: Option<u64>) -> Event {
	ev(
		job,
		EventBody::BuildStage {
			stage: n,
			name: STAGES[usize::from(n) - 1].into(),
			status,
			duration_ms: ms,
			engine_line: String::new(),
		},
	)
}

fn started(job: &str) -> Event {
	ev(
		job,
		EventBody::JobStarted {
			kind: JobKind::Build,
			args: json!({}),
		},
	)
}

fn finished(job: &str, state: FinishState, ms: u64) -> Event {
	ev(
		job,
		EventBody::JobFinished {
			state,
			duration_ms: ms,
			result: None,
		},
	)
}

fn summary(job: &JobView) -> Value {
	json!({
		"kind": job.kind, "state": job.state_word(), "glyph": job.state_glyph(),
		"tone": job.state_tone(),
		"stages": job.stages.iter().map(|(s, d)| json!([s.word(), d])).collect::<Vec<_>>(),
		"failure": job.failure.as_ref().map(|f| json!([f.code, f.message, f.meaning, f.exit_code])),
		"log": job.log.iter().map(|(l, t)| json!([l, t])).collect::<Vec<_>>(),
	})
}

#[test]
fn six_stages_run_in_order_then_the_job_succeeds() {
	let mut s = Session::default();
	let t0 = Instant::now();
	s.register("j1", JobKind::Build, Some("SLUS-00000"));
	assert_eq!(s.get("j1").expect("job").state, JobState::Queued);
	s.apply(&started("j1"), t0);
	for n in 1..=6u8 {
		s.apply(&stage("j1", n, StageStatus::Started, None), t0);
		let slot = s.get("j1").expect("job").stages[usize::from(n) - 1].0;
		assert_eq!(slot, StageState::Running);
		s.apply(
			&stage("j1", n, StageStatus::Ok, Some(u64::from(n) * 10)),
			t0,
		);
	}
	let ended = s.apply(&finished("j1", FinishState::Succeeded, 61_000), t0);
	assert_eq!(ended.expect("ended").state, JobState::Succeeded);
	let job = s.get("j1").expect("job");
	assert!(job.stages.iter().all(|s| s.0 == StageState::Ok));
	assert_eq!(job.elapsed_text(t0 + Duration::from_secs(999)), "1:01");
	assert_eq!(job.percent, Some(1.0));
	snapshot("job_build_succeeded", &summary(job));
}

#[test]
fn a_failure_shows_its_registered_code_message_and_meaning() {
	let mut s = Session::default();
	let now = Instant::now();
	s.apply(&started("j2"), now);
	s.apply(&stage("j2", 1, StageStatus::Ok, Some(1)), now);
	s.apply(&stage("j2", 2, StageStatus::Ok, Some(1)), now);
	s.apply(&stage("j2", 3, StageStatus::Started, None), now);
	s.apply(&stage("j2", 3, StageStatus::Failed, Some(2)), now);
	s.apply(
		&ev(
			"j2",
			EventBody::JobLog {
				level: LogLevel::Error,
				message: "boom\u{202E}".into(),
				source: LogSource::Engine,
			},
		),
		now,
	);
	s.apply(
		&ev(
			"j2",
			EventBody::JobFailed {
				code: "RF-ENGINE-004".into(),
				message: "stage 3 failed".into(),
				exit_code: 24,
				duration_ms: 5,
				detail: None,
			},
		),
		now,
	);
	let job = s.get("j2").expect("job");
	assert_eq!(job.state, JobState::Failed);
	assert_eq!(job.stages[2].0, StageState::Failed);
	assert_eq!(job.stages[3].0, StageState::Pending);
	let f = job.failure.as_ref().expect("failure");
	assert_eq!(f.code, "RF-ENGINE-004");
	assert!(f.exit_code.is_some());
	snapshot("job_build_failed", &summary(job));
	let unknown = failure("RF-FUTURE-999", "new code");
	assert_eq!(unknown.meaning, "unregistered code");
	assert_eq!(unknown.exit_code, None);
}

#[test]
fn a_cancelled_job_is_never_shown_as_failed() {
	let mut s = Session::default();
	let now = Instant::now();
	s.apply(&started("j3"), now);
	s.get_mut("j3").expect("job").cancel_requested = true;
	assert_eq!(s.get("j3").expect("job").state_word(), "cancelling");
	s.apply(&finished("j3", FinishState::Cancelled, 3), now);
	let job = s.get("j3").expect("job");
	assert_eq!(job.state_word(), "cancelled");
	assert!(job.failure.is_none());
	assert!(s.running().is_empty());
}

#[test]
fn the_session_keeps_the_last_fifty_jobs_newest_first() {
	let mut s = Session::default();
	for i in 0..(MAX_JOBS + 5) {
		s.register(&format!("j{i}"), JobKind::Analyze, None);
	}
	assert_eq!(s.jobs().len(), MAX_JOBS);
	assert_eq!(s.jobs()[0].id, format!("j{}", MAX_JOBS + 4));
	assert!(s.get("j0").is_none());
	s.register_interrupted("orphan");
	let o = s.get("orphan").expect("orphan");
	assert_eq!(o.state, JobState::Failed);
	assert_eq!(
		o.failure.as_ref().map(|f| f.code.as_str()),
		Some("RF-LIB-006")
	);
}

#[test]
fn an_unknown_job_is_created_and_a_terminal_job_never_reopens() {
	let mut s = Session::default();
	let now = Instant::now();
	s.apply(&stage("late", 1, StageStatus::Started, None), now);
	assert!(s.get("late").is_some());
	s.apply(&finished("late", FinishState::Succeeded, 1), now);
	assert!(s.apply(&started("late"), now).is_none());
	assert_eq!(s.get("late").expect("job").state, JobState::Succeeded);
	let anonymous = Event::new(None, None, started("x").body);
	assert!(s.apply(&anonymous, now).is_none());
}

#[test]
fn the_events_of_the_in_game_menu_leave_the_job_as_it_was() {
	let now = Instant::now();
	let mut s = Session::default();
	s.register("r1", JobKind::Run, Some("SLUS-00000"));
	let run = EventBody::JobStarted {
		kind: JobKind::Run,
		args: json!({}),
	};
	assert!(s.apply(&ev("r1", run), now).is_none());
	let before = format!("{:?}", s.get("r1").expect("job"));
	for body in [
		EventBody::ConfigChanged {
			keys: vec!["audio.volume".to_owned()],
		},
		EventBody::RunOverlayDropped {
			build_id: "bld-1".to_owned(),
			dropped: 1,
			reasons: [("wrong-token".to_owned(), 1)].into_iter().collect(),
		},
	] {
		assert!(s.apply(&ev("r1", body), now).is_none());
		assert_eq!(format!("{:?}", s.get("r1").expect("job")), before);
	}
	assert_eq!(s.running().len(), 1);
}
