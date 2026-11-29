//! The event pump and the job session (EPIC-008 TASK-215, D-8, D-9).

#![allow(
	clippy::expect_used,
	clippy::assert_is_empty,
	reason = "test helpers fail loudly by design; emptiness checks read best as asserts"
)]

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::TempDir;
use reforgeon_app::backend::{Backend, CoreBackend};
use reforgeon_app::bridge::{Bridge, CHANNEL_CAPACITY, Msg};
use reforgeon_app::view::jobs::Session;
use reforgeon_core::{
	Core, CoreOptions, Event, EventBody, EventBus, FinishState, JobKind, JobState, LogLevel,
	LogSource, StageStatus,
};
use serde_json::json;

fn ev(job: &str, body: EventBody) -> Event {
	Event::new(Some(job.to_owned()), Some("SLUS-00000".to_owned()), body)
}

fn collect(bridge: &Bridge, want: usize) -> Vec<Msg> {
	let mut out = Vec::new();
	// Returns as soon as `want` messages arrived; the long deadline only absorbs a slow runner.
	let deadline = Instant::now() + Duration::from_secs(60);
	while out.len() < want && Instant::now() < deadline {
		out.extend(bridge.drain());
		std::thread::sleep(Duration::from_millis(5));
	}
	out
}

fn lifecycle(job: &str) -> Vec<Event> {
	vec![
		ev(
			job,
			EventBody::JobStarted {
				kind: JobKind::Build,
				args: json!({}),
			},
		),
		ev(
			job,
			EventBody::BuildStage {
				stage: 1,
				name: "disc".into(),
				status: StageStatus::Started,
				duration_ms: None,
				engine_line: String::new(),
			},
		),
		ev(
			job,
			EventBody::JobLog {
				level: LogLevel::Info,
				message: "hello".into(),
				source: LogSource::Engine,
			},
		),
		ev(
			job,
			EventBody::BuildStage {
				stage: 1,
				name: "disc".into(),
				status: StageStatus::Ok,
				duration_ms: Some(7),
				engine_line: String::new(),
			},
		),
		ev(
			job,
			EventBody::JobFinished {
				state: FinishState::Succeeded,
				duration_ms: 1500,
				result: Some(json!({"build_id": "b1"})),
			},
		),
	]
}

#[test]
fn a_fake_event_sequence_updates_the_job_in_order_and_ends_it_once() {
	let bus = EventBus::new();
	let bridge = Bridge::start(bus.subscribe(), {
		let bus = bus.clone();
		move || bus.subscribe()
	});
	let events = lifecycle("j1");
	for e in &events {
		bus.publish(e);
	}
	// A second terminal event for the same job is ignored.
	bus.publish(&ev(
		"j1",
		EventBody::JobFinished {
			state: FinishState::Cancelled,
			duration_ms: 9,
			result: None,
		},
	));
	let msgs = collect(&bridge, events.len() + 1);
	assert_eq!(msgs.len(), events.len() + 1);
	let mut session = Session::default();
	session.register("j1", JobKind::Build, Some("SLUS-00000"));
	let mut ended = 0;
	for m in msgs {
		if let Msg::Event(e) = m
			&& session.apply(&e, Instant::now()).is_some()
		{
			ended += 1;
		}
	}
	assert_eq!(ended, 1, "the terminal event ends the job once");
	let job = session.get("j1").expect("job");
	assert_eq!(job.state, JobState::Succeeded);
	assert_eq!(job.duration_ms, Some(1500));
	assert_eq!(job.log.len(), 1);
	assert_eq!(job.stages[0].0.word(), "ok");
	assert_eq!(job.stages[0].1, Some(7));
}

#[test]
fn a_lagging_subscription_asks_for_a_library_read_and_keeps_working() {
	let bus = EventBus::with_limits(Duration::from_millis(1), Duration::from_millis(100));
	let slow = bus.subscribe_with_capacity(1);
	for i in 0..4 {
		bus.publish(&ev(
			&format!("j{i}"),
			EventBody::JobStarted {
				kind: JobKind::Analyze,
				args: json!({}),
			},
		));
	}
	assert!(slow.is_lagging());
	let bridge = Bridge::start(slow, {
		let bus = bus.clone();
		move || bus.subscribe()
	});
	let msgs = collect(&bridge, 2);
	assert!(msgs.contains(&Msg::Lagged), "{msgs:?}");
	bus.publish(&ev(
		"after",
		EventBody::JobStarted {
			kind: JobKind::Build,
			args: json!({}),
		},
	));
	let later = collect(&bridge, 1);
	assert!(
		later
			.iter()
			.any(|m| matches!(m, Msg::Event(e) if e.job_id.as_deref() == Some("after"))),
		"{later:?}"
	);
}

#[test]
fn the_pump_ends_with_the_bridge() {
	let bus = EventBus::new();
	let mut bridge = Bridge::start(bus.subscribe(), {
		let bus = bus.clone();
		move || bus.subscribe()
	});
	assert!(bridge.is_running());
	bridge.shutdown();
	assert!(!bridge.is_running(), "the thread was joined");
	// The bus drops the dead subscriber without trouble.
	bus.publish(&lifecycle("j")[0]);
}

#[test]
fn a_ui_thread_that_falls_behind_bounds_the_queue_and_still_shuts_down() {
	// Security review of EPIC-008: the hand-over must not grow without limit when the UI thread
	// does not drain; the core's bounded subscription takes the overflow and is marked lagging.
	let bus = EventBus::with_limits(Duration::from_millis(1), Duration::from_millis(100));
	let mut bridge = Bridge::start(bus.subscribe(), {
		let bus = bus.clone();
		move || bus.subscribe()
	});
	let total = CHANNEL_CAPACITY * 4;
	for i in 0..total {
		bus.publish(&ev(
			"flood",
			EventBody::JobLog {
				level: LogLevel::Info,
				message: format!("line {i}"),
				source: LogSource::Engine,
			},
		));
	}
	std::thread::sleep(Duration::from_millis(200));
	let started = Instant::now();
	bridge.shutdown();
	assert!(
		started.elapsed() < Duration::from_secs(5),
		"a full channel must not block the shutdown"
	);
	assert!(!bridge.is_running());
	let held = bridge.drain();
	assert!(
		held.len() <= CHANNEL_CAPACITY,
		"{} messages were queued for the UI thread",
		held.len()
	);
	assert!(held.len() < total, "the overflow stayed with the bus");
}

#[test]
fn the_real_backend_opens_a_core_and_subscribes() {
	let dir = TempDir::new("bridge");
	let core = Core::open(CoreOptions {
		data_dir: dir.path().join("data"),
		offline: false,
	})
	.expect("core");
	let backend: Arc<dyn Backend> = Arc::new(CoreBackend::new(core));
	assert!(backend.library_list().expect("list").is_empty());
	let _sub = backend.subscribe();
	assert!(backend.open_report().index_error.is_none());
}
