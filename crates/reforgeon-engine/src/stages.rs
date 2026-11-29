//! Turns classified build output into stage events and a record for the manifest.

use std::time::{Duration, Instant};

use crate::events::{EngineEvent, EngineEventSink, LogStream, StageName, StageStatus};
use crate::output::{OutputItem, classify};

/// Minimum spacing of `Progress` events (at most ten per second).
const PROGRESS_SPACING: Duration = Duration::from_millis(100);

/// Outcome of one stage as recorded in the manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StageResult {
	Ok,
	Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StageRecord {
	pub(crate) stage: StageName,
	pub(crate) result: StageResult,
	pub(crate) duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoundRecord {
	pub(crate) round: u32,
	pub(crate) reason: String,
	pub(crate) new_entry_points: u32,
	pub(crate) new_window_images: u32,
}

pub(crate) struct BuildTracker<'a> {
	sink: &'a dyn EngineEventSink,
	pub(crate) stages: Vec<StageRecord>,
	open: Option<(StageName, Instant)>,
	pub(crate) rounds: Vec<RoundRecord>,
	pub(crate) warnings: Vec<String>,
	pub(crate) boots: Option<String>,
	pub(crate) pnach_crc: Option<String>,
	max_rounds: Option<u32>,
	last_progress: Option<Instant>,
}

fn elapsed_ms(since: Instant) -> u64 {
	u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

impl<'a> BuildTracker<'a> {
	pub(crate) fn new(sink: &'a dyn EngineEventSink) -> Self {
		Self {
			sink,
			stages: Vec::new(),
			open: None,
			rounds: Vec::new(),
			warnings: Vec::new(),
			boots: None,
			pnach_crc: None,
			max_rounds: None,
			last_progress: None,
		}
	}

	fn close_open(&mut self, status: StageStatus) -> Option<StageName> {
		let (stage, since) = self.open.take()?;
		let duration_ms = elapsed_ms(since);
		self.stages.push(StageRecord {
			stage,
			result: if status == StageStatus::Failed {
				StageResult::Failed
			} else {
				StageResult::Ok
			},
			duration_ms,
		});
		self.sink.emit(EngineEvent::BuildStage {
			n: stage.number(),
			name: stage,
			status,
			duration_ms: Some(duration_ms),
		});
		Some(stage)
	}

	fn progress(&mut self, fraction: Option<f32>, message: String) {
		let now = Instant::now();
		if self
			.last_progress
			.is_some_and(|t| now.duration_since(t) < PROGRESS_SPACING)
		{
			return;
		}
		self.last_progress = Some(now);
		self.sink.emit(EngineEvent::Progress {
			stage: Some(StageName::Explore),
			fraction,
			message,
		});
	}

	#[expect(clippy::cast_precision_loss, reason = "small round counters")]
	fn fraction(done: u32, max: u32) -> Option<f32> {
		(max > 0).then(|| (done.min(max) as f32) / (max as f32))
	}

	pub(crate) fn on_line(&mut self, stream: LogStream, line: &str) {
		match classify(line) {
			OutputItem::Stage(s) => {
				self.close_open(StageStatus::Finished);
				if let Some(stage) = StageName::from_number(s.index) {
					self.open = Some((stage, Instant::now()));
					self.sink.emit(EngineEvent::BuildStage {
						n: stage.number(),
						name: stage,
						status: StageStatus::Started,
						duration_ms: None,
					});
				}
				return;
			}
			OutputItem::UnexpectedStage(s) => {
				self.warnings.push(format!(
					"unexpected stage line {}/{}: {}",
					s.index, s.total, s.name
				));
			}
			OutputItem::RoundStart { round, max } => {
				self.max_rounds = Some(max);
				self.progress(
					Self::fraction(round.saturating_sub(1), max),
					format!("testing round {round} of at most {max}"),
				);
			}
			OutputItem::RoundResult {
				round,
				reason,
				new_entry_points,
				new_window_images,
			} => {
				let fraction = self.max_rounds.and_then(|m| Self::fraction(round, m));
				self.progress(fraction, format!("round {round}: {reason}"));
				self.rounds.push(RoundRecord {
					round,
					reason,
					new_entry_points,
					new_window_images,
				});
			}
			OutputItem::Ps2RunExit { code } => {
				if code != 0 {
					self.warnings
						.push(format!("exploration run exited with code {code}"));
				}
			}
			OutputItem::Boots(name) => self.boots = Some(name),
			OutputItem::PnachCrc(crc) => self.pnach_crc = Some(crc),
			OutputItem::Other => {}
		}
		self.sink.emit(EngineEvent::Log {
			stream,
			line: line.to_owned(),
		});
	}

	/// Closes the open stage as finished (script exited zero).
	pub(crate) fn finish_ok(&mut self) {
		self.close_open(StageStatus::Finished);
	}

	/// Marks the open stage failed and returns its number.
	pub(crate) fn finish_failed(&mut self) -> Option<u8> {
		self.close_open(StageStatus::Failed).map(StageName::number)
	}

	pub(crate) fn stage_done(&self, stage: StageName) -> bool {
		self.stages
			.iter()
			.any(|r| r.stage == stage && r.result == StageResult::Ok)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::sync::Mutex;

	#[derive(Default)]
	struct Sink(Mutex<Vec<EngineEvent>>);

	impl EngineEventSink for Sink {
		fn emit(&self, event: EngineEvent) {
			self.0
				.lock()
				.unwrap_or_else(std::sync::PoisonError::into_inner)
				.push(event);
		}
	}

	#[test]
	fn progress_is_throttled_but_stage_events_are_not() {
		let sink = Sink::default();
		let mut t = BuildTracker::new(&sink);
		t.on_line(LogStream::Stdout, "== [4/6] exploring");
		for round in 1..=500 {
			t.on_line(
				LogStream::Stdout,
				&format!("[port] testing round {round} of at most 500"),
			);
		}
		t.on_line(LogStream::Stdout, "== [5/6] vector unit programs");
		let events = sink.0.lock().unwrap();
		let progress = events
			.iter()
			.filter(|e| matches!(e, EngineEvent::Progress { .. }))
			.count();
		let stages = events
			.iter()
			.filter(|e| matches!(e, EngineEvent::BuildStage { .. }))
			.count();
		assert!(progress <= 2, "{progress} progress events in a burst");
		// started 4, finished 4, started 5.
		assert_eq!(stages, 3);
	}

	#[test]
	fn rounds_and_warnings_are_recorded() {
		let sink = Sink::default();
		let mut t = BuildTracker::new(&sink);
		t.on_line(
			LogStream::Stdout,
			"round 1: no new code, 2 new entry points, 1 new window images",
		);
		t.on_line(LogStream::Stdout, "[port] ps2run exited with code 3");
		t.on_line(LogStream::Stdout, "== [1/9] odd");
		t.on_line(LogStream::Stdout, "boots SCUS_974.81");
		assert_eq!(t.rounds.len(), 1);
		assert_eq!(t.rounds[0].new_entry_points, 2);
		assert_eq!(t.warnings.len(), 2);
		assert_eq!(t.boots.as_deref(), Some("SCUS_974.81"));
	}
}
