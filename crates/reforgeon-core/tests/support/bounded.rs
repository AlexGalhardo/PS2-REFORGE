//! Deadlines for the waits of the integration tests: a job that never ends fails the test
//! with the job's identifier instead of stalling the whole suite.

#![expect(
	clippy::expect_used,
	clippy::panic,
	reason = "test helpers fail loudly by design"
)]

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use reforgeon_core::{CoreError, JobHandle, JobResult};

/// Far above any job of these tests on a loaded machine, far below a stuck CI run.
pub const DEADLINE: Duration = Duration::from_secs(60);

pub trait WaitBounded {
	/// Like `JobHandle::wait`, but panics with the job id when no outcome comes in time.
	fn wait_bounded(self) -> Result<JobResult, CoreError>;
}

impl WaitBounded for JobHandle {
	fn wait_bounded(self) -> Result<JobResult, CoreError> {
		let id = self.id().as_str().to_owned();
		let (tx, rx) = channel();
		// A stuck waiter is left behind; the panic below ends the test either way.
		thread::Builder::new()
			.name(format!("wait-{id}"))
			.spawn(move || {
				let _ = tx.send(self.wait());
			})
			.expect("spawn the waiter");
		match rx.recv_timeout(DEADLINE) {
			Ok(outcome) => outcome,
			Err(RecvTimeoutError::Timeout) => {
				panic!("job {id} produced no outcome within {DEADLINE:?}")
			}
			Err(RecvTimeoutError::Disconnected) => panic!("the waiter of job {id} vanished"),
		}
	}
}
