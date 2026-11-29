//! Jobs of this session as the Jobs page and the tray show them (EPIC-008 FR-RECOMP-009).
//! Events are matched by job id; the terminal event is the only thing that ends a job.

use std::time::Instant;

use reforgeon_core::{Event, EventBody, FinishState, JobKind, JobState, StageStatus, lookup};
use serde_json::Value;

use super::text::{LogRing, MAX_ERROR, elapsed, sanitize};

/// The session keeps this many jobs.
pub const MAX_JOBS: usize = 50;

/// The six build stages, in order, with the words the page shows.
pub const STAGES: [&str; 6] = [
	"disc",
	"executable",
	"translate",
	"explore",
	"vector-units",
	"build",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageState {
	Pending,
	Running,
	Ok,
	Failed,
}

impl StageState {
	#[must_use]
	pub fn word(self) -> &'static str {
		match self {
			Self::Pending => "pending",
			Self::Running => "running",
			Self::Ok => "ok",
			Self::Failed => "failed",
		}
	}

	#[must_use]
	pub fn glyph(self) -> &'static str {
		match self {
			Self::Pending => "\u{25cb}",
			Self::Running => "\u{25b6}",
			Self::Ok => "\u{2713}",
			Self::Failed => "\u{2715}",
		}
	}

	/// 0 pending, 1 running, 2 ok, 3 failed.
	#[must_use]
	pub fn tone(self) -> i32 {
		match self {
			Self::Pending => 0,
			Self::Running => 1,
			Self::Ok => 2,
			Self::Failed => 3,
		}
	}
}

/// A failure as shown: the registered code, the message and what the code means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
	pub code: String,
	pub message: String,
	pub meaning: String,
	pub exit_code: Option<i32>,
}

#[must_use]
pub fn failure(code: &str, message: &str) -> Failure {
	let info = lookup(code);
	Failure {
		code: sanitize(code, 32),
		message: sanitize(message, MAX_ERROR),
		meaning: info.map_or_else(
			|| "unregistered code".to_owned(),
			|i| sanitize(i.meaning, MAX_ERROR),
		),
		exit_code: info.map(|i| i.exit_code),
	}
}

/// One job of the session.
#[derive(Debug, Clone)]
pub struct JobView {
	pub id: String,
	pub kind: String,
	pub game: Option<String>,
	pub state: JobState,
	pub percent: Option<f64>,
	pub message: String,
	pub stages: [(StageState, Option<u64>); 6],
	pub log: LogRing,
	pub started: Option<Instant>,
	pub duration_ms: Option<u64>,
	pub failure: Option<Failure>,
	pub result: Option<Value>,
	pub exit_status: Option<i32>,
	pub cancel_requested: bool,
}

impl JobView {
	#[must_use]
	pub fn new(id: &str, kind: &str, game: Option<&str>) -> Self {
		Self {
			id: id.to_owned(),
			kind: kind.to_owned(),
			game: game.map(str::to_owned),
			state: JobState::Queued,
			percent: None,
			message: String::new(),
			stages: [(StageState::Pending, None); 6],
			log: LogRing::default(),
			started: None,
			duration_ms: None,
			failure: None,
			result: None,
			exit_status: None,
			cancel_requested: false,
		}
	}

	#[must_use]
	pub fn is_terminal(&self) -> bool {
		self.state.is_terminal()
	}

	/// Elapsed time: the recorded duration once ended, else the time since the start.
	#[must_use]
	pub fn elapsed_text(&self, now: Instant) -> String {
		match (self.duration_ms, self.started) {
			(Some(ms), _) => elapsed(ms),
			(None, Some(t)) => elapsed(
				u64::try_from(now.saturating_duration_since(t).as_millis()).unwrap_or(u64::MAX),
			),
			(None, None) => elapsed(0),
		}
	}

	/// Progress for the bars: the reported percent as 0 to 1, else the share of build stages
	/// that are done, else `None` (shown as working).
	#[must_use]
	pub fn overall_percent(&self) -> Option<f64> {
		if let Some(p) = self.percent {
			return Some(if p > 1.0 {
				(p / 100.0).clamp(0.0, 1.0)
			} else {
				p.clamp(0.0, 1.0)
			});
		}
		let done = self.stages.iter().filter(|s| s.0 == StageState::Ok).count();
		(done > 0 && self.kind == "build").then(|| progress_ratio(done as u64, 6))
	}

	/// The word of the state; a cancelled job is shown as cancelled, never as failed.
	#[must_use]
	pub fn state_word(&self) -> String {
		if self.cancel_requested && !self.is_terminal() {
			"cancelling".to_owned()
		} else {
			self.state.to_string()
		}
	}

	#[must_use]
	pub fn state_glyph(&self) -> &'static str {
		match self.state {
			JobState::Queued => "\u{25cb}",
			JobState::Running => "\u{25b6}",
			JobState::Succeeded => "\u{2713}",
			JobState::Failed => "\u{2715}",
			JobState::Cancelled => "\u{2205}",
		}
	}

	/// 0 neutral, 1 info, 2 success, 3 warning, 4 danger.
	#[must_use]
	pub fn state_tone(&self) -> i32 {
		match self.state {
			JobState::Queued => 0,
			JobState::Running => 1,
			JobState::Succeeded => 2,
			JobState::Cancelled => 3,
			JobState::Failed => 4,
		}
	}

	/// Applies one event of this job.
	pub fn apply(&mut self, event: &Event, now: Instant) {
		match &event.body {
			EventBody::JobStarted { kind, .. } => {
				self.kind = kind.to_string();
				self.state = JobState::Running;
				self.started = Some(now);
			}
			EventBody::JobProgress {
				percent, message, ..
			} => {
				self.percent = *percent;
				self.message = sanitize(message, MAX_ERROR);
			}
			EventBody::JobLog {
				level,
				message,
				source,
			} => {
				let l = match level.as_str() {
					"error" => 2,
					"warn" => 1,
					_ => 0,
				};
				self.log
					.push(l, &format!("[{}] {message}", source.as_str()));
			}
			EventBody::BuildStage {
				stage,
				status,
				duration_ms,
				..
			} => {
				if let Some(slot) = usize::from(*stage)
					.checked_sub(1)
					.and_then(|i| self.stages.get_mut(i))
				{
					let s = match status {
						StageStatus::Started => StageState::Running,
						StageStatus::Ok => StageState::Ok,
						StageStatus::Failed => StageState::Failed,
					};
					*slot = (s, duration_ms.or(slot.1));
				}
			}
			EventBody::RunExited { exit_status, .. } => {
				self.exit_status = *exit_status;
			}
			EventBody::EngineDownloadProgress {
				artifact,
				bytes_done,
				bytes_total,
				..
			} => {
				self.percent = bytes_total
					.filter(|t| *t > 0)
					.map(|t| progress_ratio(*bytes_done, t));
				self.message = sanitize(artifact, 80);
			}
			EventBody::JobFinished {
				state,
				duration_ms,
				result,
			} => {
				self.state = match state {
					FinishState::Succeeded => JobState::Succeeded,
					FinishState::Cancelled => JobState::Cancelled,
				};
				self.duration_ms = Some(*duration_ms);
				self.result.clone_from(result);
				if *state == FinishState::Succeeded {
					self.percent = Some(1.0);
				}
			}
			EventBody::JobFailed {
				code,
				message,
				duration_ms,
				..
			} => {
				self.state = JobState::Failed;
				self.duration_ms = Some(*duration_ms);
				self.failure = Some(failure(code, message));
			}
			// Not about the state of the job. The settings screen reads its values each time it
			// opens, so it needs no refresh here.
			EventBody::RunStarted { .. }
			| EventBody::EngineVerifyResult { .. }
			| EventBody::RunOverlayDropped { .. }
			| EventBody::ConfigChanged { .. } => {}
		}
	}
}

fn progress_ratio(done: u64, total: u64) -> f64 {
	// Sizes far below 2^53, so the conversion is exact for display purposes.
	#[allow(clippy::cast_precision_loss)]
	let r = done as f64 / total as f64;
	r.clamp(0.0, 1.0)
}

/// What a terminal event means to the rest of the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
	pub job_id: String,
	pub kind: String,
	pub game: Option<String>,
	pub state: JobState,
}

/// The jobs of this session, newest first.
#[derive(Debug, Default)]
pub struct Session {
	jobs: Vec<JobView>,
}

impl Session {
	#[must_use]
	pub fn jobs(&self) -> &[JobView] {
		&self.jobs
	}

	#[must_use]
	pub fn get(&self, id: &str) -> Option<&JobView> {
		self.jobs.iter().find(|j| j.id == id)
	}

	pub fn get_mut(&mut self, id: &str) -> Option<&mut JobView> {
		self.jobs.iter_mut().find(|j| j.id == id)
	}

	/// Registers a job right after it was submitted (state `queued`).
	pub fn register(&mut self, id: &str, kind: JobKind, game: Option<&str>) {
		if self.get(id).is_none() {
			self.jobs.insert(0, JobView::new(id, kind.as_str(), game));
			self.jobs.truncate(MAX_JOBS);
		}
	}

	/// A job interrupted before this session, listed as failed (`RF-LIB-006`, detail `interrupted`).
	pub fn register_interrupted(&mut self, id: &str) {
		self.register(id, JobKind::Build, None);
		if let Some(j) = self.get_mut(id) {
			j.state = JobState::Failed;
			j.failure = Some(failure("RF-LIB-006", "interrupted"));
			"interrupted".clone_into(&mut j.message);
		}
	}

	/// Applies one event. Returns what ended when it was a terminal event of a known job.
	pub fn apply(&mut self, event: &Event, now: Instant) -> Option<Ended> {
		let id = event.job_id.as_deref()?;
		if self.get(id).is_none() {
			let kind = match &event.body {
				EventBody::JobStarted { kind, .. } => *kind,
				_ => JobKind::Build,
			};
			self.register(id, kind, event.game_id.as_deref());
		}
		let job = self.get_mut(id)?;
		if job.game.is_none() {
			job.game.clone_from(&event.game_id);
		}
		// A terminal job never reopens.
		if job.is_terminal() {
			return None;
		}
		job.apply(event, now);
		job.is_terminal().then(|| Ended {
			job_id: job.id.clone(),
			kind: job.kind.clone(),
			game: job.game.clone(),
			state: job.state,
		})
	}

	/// Jobs that are neither finished nor failed nor cancelled.
	#[must_use]
	pub fn running(&self) -> Vec<&JobView> {
		self.jobs.iter().filter(|j| !j.is_terminal()).collect()
	}
}
