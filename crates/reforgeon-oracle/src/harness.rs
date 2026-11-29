//! The differential harness: compares two states checkpoint by checkpoint and
//! stops at the first divergence.

use crate::OracleError;
use crate::checkpoint::{CheckpointFile, MemoryRange};
use crate::diff::diff_ranges;
use crate::source::StateSource;

/// Most mask ranges a [`Harness`] accepts.
pub const MAX_MASK_RANGES: usize = 1024;

/// Default number of difference runs kept in a [`Divergence`].
pub const DEFAULT_MAX_RUNS: usize = 16;

/// Drives one side of the comparison to a named checkpoint.
///
/// For a live emulator this may pause it at the right point; for a recompiled
/// game it runs the game and writes the snapshot file. A failure is an error
/// of the run, never a divergence.
pub trait Stepper {
	/// Brings the side to `checkpoint`.
	///
	/// # Errors
	///
	/// Any [`OracleError`]; the harness stops and reports it.
	fn advance_to(&mut self, checkpoint: &str) -> Result<(), OracleError>;
}

/// A [`StateSource`] and a [`Stepper`] used together as one side.
#[derive(Debug)]
pub struct Side<S, T> {
	/// Where the side's bytes come from.
	pub source: S,
	/// How the side reaches a checkpoint.
	pub stepper: T,
}

impl<S: StateSource, T> StateSource for Side<S, T> {
	fn read(&mut self, checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError> {
		self.source.read(checkpoint, range)
	}
}

impl<S, T: Stepper> Stepper for Side<S, T> {
	fn advance_to(&mut self, checkpoint: &str) -> Result<(), OracleError> {
		self.stepper.advance_to(checkpoint)
	}
}

/// Where two states first differ. Holds addresses, lengths and counts only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divergence {
	/// Name of the checkpoint.
	pub checkpoint: String,
	/// Address of the first differing byte.
	pub first_address: u32,
	/// Number of differing bytes in the range that diverged.
	pub mismatch_bytes: u64,
	/// Length of the range that diverged.
	pub range_length: u32,
	/// Runs of differing bytes as `(address, length)`, capped.
	pub runs: Vec<(u32, u32)>,
	/// Runs found by the diff but cut by its run cap.
	pub runs_omitted: u64,
}

/// Result of a completed run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessReport {
	/// Checkpoints compared, counting the one that diverged.
	pub checkpoints_compared: u32,
	/// The first divergence, `None` when every checkpoint matched.
	pub first_divergence: Option<Divergence>,
}

/// Compares a reference side `A` with a candidate side `B`.
pub struct Harness<A, B> {
	reference: A,
	candidate: B,
	checkpoints: CheckpointFile,
	mask: Vec<MemoryRange>,
	max_runs: usize,
}

impl<A, B> Harness<A, B>
where
	A: StateSource + Stepper,
	B: StateSource + Stepper,
{
	/// Creates a harness over the checkpoints of `checkpoints`.
	#[must_use]
	pub const fn new(reference: A, candidate: B, checkpoints: CheckpointFile) -> Self {
		Self {
			reference,
			candidate,
			checkpoints,
			mask: Vec::new(),
			max_runs: DEFAULT_MAX_RUNS,
		}
	}

	/// Ranges whose differences are ignored (timers, pointers to heap, ...).
	#[must_use]
	pub fn with_mask(mut self, mask: Vec<MemoryRange>) -> Self {
		self.mask = mask;
		self
	}

	/// Number of difference runs kept in a divergence.
	#[must_use]
	pub const fn with_max_runs(mut self, max_runs: usize) -> Self {
		self.max_runs = max_runs;
		self
	}

	/// Runs every checkpoint in order and stops at the first divergence.
	///
	/// # Errors
	///
	/// [`OracleError::Setup`] or [`OracleError::Limit`] for invalid
	/// checkpoints or mask ranges (checked before anything runs); a stepper or
	/// source failure, or a source that returns a different
	/// number of bytes than asked, is returned as an error and is never
	/// reported as a divergence.
	pub fn run(&mut self) -> Result<HarnessReport, OracleError> {
		self.checkpoints.validate()?;
		if self.mask.len() > MAX_MASK_RANGES {
			return Err(OracleError::Limit("too many mask ranges".into()));
		}
		for m in &self.mask {
			m.validate()?;
		}
		let mut compared: u32 = 0;
		for checkpoint in &self.checkpoints.checkpoints {
			self.reference.advance_to(&checkpoint.name)?;
			self.candidate.advance_to(&checkpoint.name)?;
			compared = compared
				.checked_add(1)
				.ok_or_else(|| OracleError::Limit("too many checkpoints".into()))?;
			for range in &checkpoint.ranges {
				let left = self.reference.read(&checkpoint.name, range)?;
				let right = self.candidate.read(&checkpoint.name, range)?;
				let expected = usize::try_from(range.length)
					.map_err(|_| OracleError::Limit("range length overflow".into()))?;
				if left.len() != expected || right.len() != expected {
					return Err(OracleError::Source(
						"a source returned a different length than requested".into(),
					));
				}
				let diff = diff_ranges(&left, &right, range.address, &self.mask, self.max_runs);
				if let Some(first_address) = diff.first_address {
					return Ok(HarnessReport {
						checkpoints_compared: compared,
						first_divergence: Some(Divergence {
							checkpoint: checkpoint.name.clone(),
							first_address,
							mismatch_bytes: diff.mismatch_bytes,
							range_length: range.length,
							runs: diff.runs,
							runs_omitted: diff.runs_omitted,
						}),
					});
				}
			}
		}
		Ok(HarnessReport {
			checkpoints_compared: compared,
			first_divergence: None,
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::checkpoint::Checkpoint;
	use std::cell::RefCell;
	use std::rc::Rc;

	type Log = Rc<RefCell<Vec<String>>>;

	/// Memory is `fill(checkpoint, address)`, optionally overridden.
	struct Fake {
		name: &'static str,
		log: Log,
		patch: Option<(String, u32, u8)>,
		fail_step_at: Option<String>,
		fail_read: bool,
		short_read: bool,
	}

	impl Fake {
		fn new(name: &'static str, log: &Log) -> Self {
			Self {
				name,
				log: Rc::clone(log),
				patch: None,
				fail_step_at: None,
				fail_read: false,
				short_read: false,
			}
		}
	}

	impl Stepper for Fake {
		fn advance_to(&mut self, checkpoint: &str) -> Result<(), OracleError> {
			self.log
				.borrow_mut()
				.push(format!("{}:step:{checkpoint}", self.name));
			if self.fail_step_at.as_deref() == Some(checkpoint) {
				return Err(OracleError::Stepper("scripted failure".into()));
			}
			Ok(())
		}
	}

	impl StateSource for Fake {
		fn read(&mut self, checkpoint: &str, range: &MemoryRange) -> Result<Vec<u8>, OracleError> {
			self.log
				.borrow_mut()
				.push(format!("{}:read:{checkpoint}", self.name));
			if self.fail_read {
				return Err(OracleError::Source("scripted failure".into()));
			}
			let mut out: Vec<u8> = (0..range.length)
				.map(|i| (range.address.wrapping_add(i) % 251) as u8)
				.collect();
			if let Some((cp, addr, value)) = &self.patch
				&& cp == checkpoint
				&& *addr >= range.address
				&& u64::from(*addr) < range.end()
				&& let Some(slot) = out.get_mut((*addr - range.address) as usize)
			{
				*slot = *value;
			}
			if self.short_read {
				out.pop();
			}
			Ok(out)
		}
	}

	fn file(n: usize) -> CheckpointFile {
		CheckpointFile {
			checkpoints: (1..=n)
				.map(|i| Checkpoint {
					name: format!("c{i}"),
					ranges: vec![
						MemoryRange {
							address: 0x1000,
							length: 64,
						},
						MemoryRange {
							address: 0x2000,
							length: 64,
						},
					],
				})
				.collect(),
		}
	}

	fn pair() -> (Log, Fake, Fake) {
		let log: Log = Rc::new(RefCell::new(Vec::new()));
		let a = Fake::new("A", &log);
		let b = Fake::new("B", &log);
		(log, a, b)
	}

	#[test]
	fn equal_sources_compare_every_checkpoint() {
		let (log, a, b) = pair();
		let report = Harness::new(a, b, file(5)).run().expect("run");
		assert_eq!(report.checkpoints_compared, 5);
		assert_eq!(report.first_divergence, None);
		let log = log.borrow();
		assert_eq!(log.first().map(String::as_str), Some("A:step:c1"));
		assert_eq!(log.get(1).map(String::as_str), Some("B:step:c1"));
		assert_eq!(log.get(2).map(String::as_str), Some("A:read:c1"));
	}

	#[test]
	fn divergence_at_checkpoint_three_stops_there() {
		let (log, a, mut b) = pair();
		b.patch = Some(("c3".into(), 0x2010, 0xEE));
		let report = Harness::new(a, b, file(5)).run().expect("run");
		assert_eq!(report.checkpoints_compared, 3);
		let d = report.first_divergence.expect("divergence");
		assert_eq!(d.checkpoint, "c3");
		assert_eq!(d.first_address, 0x2010);
		assert_eq!(d.mismatch_bytes, 1);
		assert_eq!(d.range_length, 64);
		assert_eq!(d.runs, vec![(0x2010, 1)]);
		assert!(!log.borrow().iter().any(|l| l.ends_with("c4")));
	}

	#[test]
	fn mask_hides_a_planted_difference() {
		let (_log, a, mut b) = pair();
		b.patch = Some(("c2".into(), 0x1004, 0xEE));
		let mask = vec![MemoryRange {
			address: 0x1000,
			length: 16,
		}];
		let report = Harness::new(a, b, file(3))
			.with_mask(mask)
			.run()
			.expect("run");
		assert_eq!(report.first_divergence, None);
		assert_eq!(report.checkpoints_compared, 3);
	}

	#[test]
	fn stepper_failure_is_an_error_not_a_divergence() {
		let (_log, mut a, b) = pair();
		a.fail_step_at = Some("c2".into());
		let err = Harness::new(a, b, file(3)).run().expect_err("error");
		assert_eq!(err.kind(), "stepper");
		let (_log, a, mut b) = pair();
		b.fail_step_at = Some("c1".into());
		assert_eq!(
			Harness::new(a, b, file(3)).run().expect_err("e").kind(),
			"stepper"
		);
	}

	#[test]
	fn source_failure_and_wrong_length_are_errors() {
		let (_log, a, mut b) = pair();
		b.fail_read = true;
		let err = Harness::new(a, b, file(2)).run().expect_err("error");
		assert_eq!(err.kind(), "source");
		let (_log, mut a, b) = pair();
		a.short_read = true;
		let err = Harness::new(a, b, file(2)).run().expect_err("error");
		assert_eq!(err.kind(), "source");
	}

	#[test]
	fn runs_are_capped_by_the_limit() {
		let (_log, a, mut b) = pair();
		b.patch = Some(("c1".into(), 0x1000, 0xEE));
		let report = Harness::new(a, b, file(1))
			.with_max_runs(0)
			.run()
			.expect("run");
		let d = report.first_divergence.expect("divergence");
		assert_eq!(d.runs.len(), 0);
		assert_eq!(d.mismatch_bytes, 1);
	}

	#[test]
	fn runs_cut_by_the_cap_are_counted_in_the_report() {
		let (_log, a, mut b) = pair();
		b.patch = Some(("c1".into(), 0x1000, 0xEE));
		let report = Harness::new(a, b, file(1))
			.with_max_runs(0)
			.run()
			.expect("run");
		let d = report.first_divergence.clone().expect("divergence");
		assert_eq!(d.runs_omitted, 1);
		assert!(report.to_json().contains(r#""runs_omitted":1"#));
	}

	#[test]
	fn invalid_checkpoints_and_masks_are_rejected_before_any_step() {
		let rg = |address, length| MemoryRange { address, length };
		let cp = |name: &str, ranges: Vec<MemoryRange>| Checkpoint {
			name: name.into(),
			ranges,
		};
		let bad_files = [
			CheckpointFile::default(),
			CheckpointFile {
				checkpoints: vec![cp("a", vec![rg(0, 4)]), cp("a", vec![rg(8, 4)])],
			},
			CheckpointFile {
				checkpoints: vec![cp("", vec![rg(0, 4)])],
			},
			CheckpointFile {
				checkpoints: vec![cp("a", vec![])],
			},
			CheckpointFile {
				checkpoints: vec![cp("a", vec![rg(0, 8), rg(4, 8)])],
			},
			CheckpointFile {
				checkpoints: vec![cp(
					"a",
					vec![rg(0, crate::checkpoint::MAX_RANGE_LENGTH + 1)],
				)],
			},
			CheckpointFile {
				checkpoints: vec![cp("a", vec![rg(u32::MAX, 2)])],
			},
		];
		for bad in bad_files {
			let (log, a, b) = pair();
			let err = Harness::new(a, b, bad).run().expect_err("must be rejected");
			assert!(matches!(err.kind(), "setup" | "limit"), "{}", err.kind());
			assert!(log.borrow().is_empty(), "nothing may run");
		}
		let (log, a, b) = pair();
		let err = Harness::new(a, b, file(1))
			.with_mask(vec![rg(0, 0)])
			.run()
			.expect_err("empty mask range");
		assert_eq!(err.kind(), "setup");
		let (_log, a, b) = pair();
		let many = vec![rg(0, 1); MAX_MASK_RANGES + 1];
		let err = Harness::new(a, b, file(1))
			.with_mask(many)
			.run()
			.expect_err("too many mask ranges");
		assert_eq!(err.kind(), "limit");
		assert!(log.borrow().is_empty());
	}

	#[test]
	fn side_adapter_forwards_both_roles() {
		let log: Log = Rc::new(RefCell::new(Vec::new()));
		let mut side = Side {
			source: Fake::new("S", &log),
			stepper: Fake::new("T", &log),
		};
		side.advance_to("x").expect("step");
		let range = MemoryRange {
			address: 0,
			length: 4,
		};
		assert_eq!(side.read("x", &range).expect("read").len(), 4);
		assert_eq!(log.borrow().len(), 2);
		assert_eq!(log.borrow()[0], "T:step:x");
		assert_eq!(log.borrow()[1], "S:read:x");
	}
}
