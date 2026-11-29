//! Generic conformance suite for [`Engine`] implementations (SDD-030 section 16).
//!
//! The suite exercises one engine through the public contract only. It returns the list
//! of violations instead of panicking so that its own ability to detect a broken engine
//! can be tested; [`engine_contract_tests`] panics on any violation.

use std::any::Any;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::contract::{Engine, RunCtx};
use crate::error::EngineError;
use crate::events::{EngineEvent, StageStatus};
use crate::process::{ALLOWED_ENV, SYSTEM_ENV};
use crate::test_support::CollectingSink;
use crate::types::{BuildRequest, EngineDirs, RunRequest};

/// Behaviour the fixture's engine must exhibit in a scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
	/// Builds and runs succeed.
	Success,
	/// The build fails in stage 3.
	FailingBuild,
	/// The build blocks until cancelled.
	HangingBuild,
	/// The build prints its environment as `ENV name=value` lines and then stops.
	DumpEnv,
}

/// One engine under test with the requests to drive it.
pub struct Fixture<E: Engine> {
	/// Engine under test.
	pub engine: E,
	/// Directories to operate in.
	pub dirs: EngineDirs,
	/// Build request.
	pub build: BuildRequest,
	/// Run request.
	pub run: RunRequest,
	/// Path of the user's original image; it must never show up in any event.
	pub original_image: PathBuf,
	/// Anything that must outlive the test, such as a temporary directory.
	pub keepalive: Box<dyn Any + Send + Sync>,
}

fn strings_of(event: &EngineEvent) -> Vec<&str> {
	match event {
		EngineEvent::DownloadProgress { item, .. } | EngineEvent::VerifyResult { item, .. } => {
			vec![item.as_str()]
		}
		EngineEvent::Progress { message, .. } => vec![message.as_str()],
		EngineEvent::Log { line, .. } => vec![line.as_str()],
		EngineEvent::BuildStage { .. }
		| EngineEvent::RunStarted { .. }
		| EngineEvent::RunExited { .. } => Vec::new(),
	}
}

/// Checks the ordering rules of build stage events; `complete` also requires all six stages.
fn stage_violations(events: &[EngineEvent], complete: bool) -> Vec<String> {
	let mut out = Vec::new();
	let mut open: Option<u8> = None;
	let mut last_started = 0_u8;
	let mut finished = 0_u8;
	for e in events {
		let EngineEvent::BuildStage { n, status, .. } = e else {
			continue;
		};
		match status {
			StageStatus::Started => {
				if open.is_some() || *n != last_started + 1 {
					out.push(format!("stage {n} started out of order"));
				}
				open = Some(*n);
				last_started = *n;
			}
			StageStatus::Finished => {
				if open != Some(*n) {
					out.push(format!("stage {n} finished without being open"));
				}
				open = None;
				finished += 1;
			}
			StageStatus::Failed => {
				if open != Some(*n) {
					out.push(format!("stage {n} failed without being open"));
				}
				open = None;
			}
		}
	}
	if complete && (finished != 6 || open.is_some()) {
		out.push(format!("expected six finished stages, saw {finished}"));
	}
	out
}

fn leaks_original(events: &[EngineEvent], original: &str) -> bool {
	events
		.iter()
		.any(|e| strings_of(e).iter().any(|s| s.contains(original)))
}

fn run_build<E: Engine>(
	fx: &Fixture<E>,
	cancel: &AtomicBool,
) -> (Result<(), EngineError>, Vec<EngineEvent>, bool) {
	let sink = CollectingSink::new();
	let mut ctx = RunCtx {
		sink: &sink,
		cancel,
		offline: true,
	};
	let result = fx.engine.build(&fx.build, &fx.dirs, &mut ctx).map(|_| ());
	let count = sink.events().len();
	thread::sleep(Duration::from_millis(150));
	let quiet = sink.events().len() == count;
	(result, sink.events(), quiet)
}

fn success_checks<E: Engine>(fx: &Fixture<E>, out: &mut Vec<String>) {
	let original = fx.original_image.to_string_lossy().into_owned();
	let (result, events, quiet) = run_build(fx, &AtomicBool::new(false));
	if let Err(e) = result {
		out.push(format!("success scenario: build failed: {e}"));
	}
	out.extend(stage_violations(&events, true));
	if leaks_original(&events, &original) {
		out.push("build events mention the original image path".into());
	}
	if !quiet {
		out.push("build emitted events after it returned".into());
	}

	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline: true,
	};
	let run = fx.engine.run(&fx.run, &fx.dirs, &mut ctx);
	let events = sink.events();
	if let Err(e) = run {
		out.push(format!("success scenario: run failed: {e}"));
	}
	let started = events
		.iter()
		.filter(|e| matches!(e, EngineEvent::RunStarted { .. }))
		.count();
	let exited = events
		.iter()
		.filter(|e| matches!(e, EngineEvent::RunExited { .. }))
		.count();
	if (started, exited) != (1, 1) {
		out.push(format!(
			"run must emit exactly one RunStarted and one RunExited, saw {started} and {exited}"
		));
	} else if !matches!(events.first(), Some(EngineEvent::RunStarted { .. }))
		|| !matches!(events.last(), Some(EngineEvent::RunExited { .. }))
	{
		out.push("RunStarted must come first and RunExited last".into());
	}
	if leaks_original(&events, &original) {
		out.push("run events mention the original image path".into());
	}
}

fn failing_checks<E: Engine>(fx: &Fixture<E>, out: &mut Vec<String>) {
	let (result, events, _) = run_build(fx, &AtomicBool::new(false));
	match result {
		Ok(()) => out.push("failing scenario: build reported success".into()),
		Err(EngineError::Cancelled) => {
			out.push("failing scenario: build reported Cancelled".into());
		}
		Err(e) if e.code().is_none() => out.push("a failure must carry a registered code".into()),
		Err(_) => {}
	}
	out.extend(stage_violations(&events, false));
	if !events.iter().any(|e| {
		matches!(
			e,
			EngineEvent::BuildStage {
				status: StageStatus::Failed,
				..
			}
		)
	}) {
		out.push("a failed build must mark the open stage as failed".into());
	}
}

fn cancel_checks<E: Engine>(fx: &Fixture<E>, out: &mut Vec<String>) {
	let cancel = AtomicBool::new(false);
	let start = Instant::now();
	let result = thread::scope(|s| {
		let worker = s.spawn(|| run_build(fx, &cancel));
		thread::sleep(Duration::from_millis(400));
		cancel.store(true, Ordering::SeqCst);
		worker.join()
	});
	match result {
		Ok((Err(EngineError::Cancelled), _, _)) => {}
		Ok((other, _, _)) => out.push(format!("cancellation must return Cancelled, got {other:?}")),
		Err(_) => out.push("the engine panicked while being cancelled".into()),
	}
	if start.elapsed() > Duration::from_secs(30) {
		out.push("cancellation took longer than 30 seconds".into());
	}
	if EngineError::Cancelled.code().is_some() {
		out.push("Cancelled must not have a code".into());
	}
}

fn env_checks<E: Engine>(fx: &Fixture<E>, out: &mut Vec<String>) {
	let (_, events, _) = run_build(fx, &AtomicBool::new(false));
	let mut seen = 0;
	for e in &events {
		let EngineEvent::Log { line, .. } = e else {
			continue;
		};
		let Some(rest) = line.strip_prefix("ENV ") else {
			continue;
		};
		seen += 1;
		let name = rest.split('=').next().unwrap_or_default();
		if !ALLOWED_ENV
			.iter()
			.chain(SYSTEM_ENV)
			.any(|a| a.eq_ignore_ascii_case(name))
		{
			out.push(format!("environment variable {name} reached the child"));
		}
	}
	if seen == 0 {
		out.push("the environment scenario printed no variables".into());
	}
}

/// Runs every scenario against the engines the factory builds and returns the violations.
pub fn check_engine_contract<E: Engine>(factory: impl Fn(Scenario) -> Fixture<E>) -> Vec<String> {
	let mut out = Vec::new();
	success_checks(&factory(Scenario::Success), &mut out);
	failing_checks(&factory(Scenario::FailingBuild), &mut out);
	cancel_checks(&factory(Scenario::HangingBuild), &mut out);
	env_checks(&factory(Scenario::DumpEnv), &mut out);
	out
}

/// Runs [`check_engine_contract`] and panics listing every violation.
///
/// # Panics
///
/// Panics when the engine violates the contract.
pub fn engine_contract_tests<E: Engine>(factory: impl Fn(Scenario) -> Fixture<E>) {
	let violations = check_engine_contract(factory);
	assert!(
		violations.is_empty(),
		"engine contract violations:\n{}",
		violations.join("\n")
	);
}
