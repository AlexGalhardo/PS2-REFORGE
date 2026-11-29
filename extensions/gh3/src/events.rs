//! Import events (EPIC-020 D-10), as JSON lines.
//!
//! An event carries counts, a stage name and registered codes. It never carries a path, a
//! folder or file name, a song title or file content.

use crate::error::GhCode;

/// A stage of an import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportStage {
	Scan,
	Validate,
	Read,
	Register,
}

impl ImportStage {
	/// The stage name used in events.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			ImportStage::Scan => "scan",
			ImportStage::Validate => "validate",
			ImportStage::Read => "read",
			ImportStage::Register => "register",
		}
	}
}

/// A song folder that was not imported: its place in the sorted list of song folders (from
/// 1) and the code. The folder name is not shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RejectedRef {
	pub position: usize,
	pub code: GhCode,
}

/// One event of an import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportEvent {
	/// `import.started`: how many song folders were found.
	Started { total: usize },
	/// `import.progress`.
	Progress {
		stage: ImportStage,
		done: usize,
		total: usize,
	},
	/// `import.finished`: songs added, and the rejected ones with their codes.
	Finished {
		songs: usize,
		rejected: Vec<RejectedRef>,
	},
	/// `import.cancelled`: nothing was written.
	Cancelled,
	/// `import.failed`: the registered code and its fixed message.
	Failed { code: GhCode },
}

impl ImportEvent {
	/// The event as one JSON object, without a line break.
	#[must_use]
	pub fn to_json_line(&self) -> String {
		use serde_json::json;
		let value = match self {
			ImportEvent::Started { total } => {
				json!({ "event": "import.started", "schema_version": 1, "total": total })
			}
			ImportEvent::Progress { stage, done, total } => json!({
				"event": "import.progress", "schema_version": 1,
				"stage": stage.as_str(), "done": done, "total": total,
			}),
			ImportEvent::Finished { songs, rejected } => {
				let list: Vec<_> = rejected
					.iter()
					.map(|r| json!({ "position": r.position, "code": r.code.as_str() }))
					.collect();
				json!({
					"event": "import.finished", "schema_version": 1,
					"songs": songs, "rejected": list,
				})
			}
			ImportEvent::Cancelled => json!({ "event": "import.cancelled", "schema_version": 1 }),
			ImportEvent::Failed { code } => json!({
				"event": "import.failed", "schema_version": 1,
				"code": code.as_str(), "message": code.message(),
			}),
		};
		value.to_string()
	}
}
