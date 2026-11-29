//! The simple build flow of the core (EPIC-025). `TASK-476`: the platform check and the plan.

mod plan;
mod support;

use std::path::Path;

use reforgeon_engine::PinSet;

use crate::core::Core;
use crate::error::CoreError;
use crate::output::FsSpaceProbe;
#[cfg(feature = "test-support")]
use crate::output::SpaceProbe;

pub use plan::{DownloadBlock, DownloadItem, EngineNeed, SimplePlan};
pub use support::{Support, support_for};

use plan::PlanInput;

impl Core {
	/// Whether this system can build games at all: Windows on x86-64 today. No I/O.
	#[must_use]
	pub fn simple_support(&self) -> Support {
		support_for(std::env::consts::OS, std::env::consts::ARCH)
	}

	/// What Build will do for `image`: whether the build tools are ready, what a download
	/// would fetch (host, size, and whether each file is already in the cache), why a download
	/// is blocked, and the space of the volume of the data folder. It opens no connection,
	/// starts no job and writes nothing. The system can still use the network by itself to find
	/// the size of the image, when the image is on a network drive or behind a link to one.
	///
	/// It is synchronous and not cheap: it reads and hashes every archive of the download cache
	/// that has the size of the pin (361 MB for the built-in pin), in the calling thread. A
	/// front end calls it from a worker, never from the thread of its window. The size of a disc
	/// image is the length of its file, so for a CHD the estimate leaves out the decoded size.
	///
	/// # Errors
	/// `RF-DISC-001` when the image cannot be read as a file; `RF-IO-003` when the data
	/// folder's volume has less room than the estimate; `RF-CFG-*` and `RF-ENGINE-*` when the
	/// settings or the engine cannot be read; `RF-ENGINE-008` also when an archive to download
	/// has an address but no host that can be shown.
	pub fn simple_plan(&self, image: &Path) -> Result<SimplePlan, CoreError> {
		self.plan_build(&PlanInput {
			image,
			pins: &PinSet::builtin(),
			os: std::env::consts::OS,
			arch: std::env::consts::ARCH,
			probe: &FsSpaceProbe,
		})
	}

	/// [`Core::simple_plan`] with the pins, the system and the probe of free space given by the
	/// caller. Only for tests: no front end can choose another pin.
	///
	/// # Errors
	/// As [`Core::simple_plan`].
	#[cfg(feature = "test-support")]
	pub fn simple_plan_with(
		&self,
		image: &Path,
		pins: &PinSet,
		os: &str,
		arch: &str,
		probe: &dyn SpaceProbe,
	) -> Result<SimplePlan, CoreError> {
		self.plan_build(&PlanInput {
			image,
			pins,
			os,
			arch,
			probe,
		})
	}
}
