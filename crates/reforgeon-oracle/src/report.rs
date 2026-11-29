//! Metadata-only JSON report (epic D-7).
//!
//! The JSON holds checkpoint names (printable ASCII, at most 64 characters),
//! addresses, lengths and counts. No byte value read from memory can reach it:
//! the report types carry none.

use serde::Serialize;

use crate::checkpoint::MAX_NAME_LEN;
use crate::harness::{Divergence, HarnessReport};

/// Most runs written to the JSON, whatever the divergence holds.
pub const MAX_REPORT_RUNS: usize = 64;

#[derive(Serialize)]
struct RunView {
	address: u32,
	length: u32,
}

#[derive(Serialize)]
struct DivergenceView {
	checkpoint: String,
	first_address: u32,
	mismatch_bytes: u64,
	range_length: u32,
	runs: Vec<RunView>,
	runs_omitted: u64,
}

#[derive(Serialize)]
struct ReportView {
	checkpoints_compared: u32,
	first_divergence: Option<DivergenceView>,
}

/// Printable ASCII only, at most [`MAX_NAME_LEN`] characters.
fn safe_name(name: &str) -> String {
	name.chars()
		.take(MAX_NAME_LEN)
		.map(|c| if (' '..='~').contains(&c) { c } else { '?' })
		.collect()
}

fn view(d: &Divergence) -> DivergenceView {
	let runs: Vec<RunView> = d
		.runs
		.iter()
		.take(MAX_REPORT_RUNS)
		.map(|&(address, length)| RunView { address, length })
		.collect();
	let omitted = (d.runs.len().saturating_sub(runs.len()) as u64).saturating_add(d.runs_omitted);
	DivergenceView {
		checkpoint: safe_name(&d.checkpoint),
		first_address: d.first_address,
		mismatch_bytes: d.mismatch_bytes,
		range_length: d.range_length,
		runs,
		runs_omitted: omitted,
	}
}

impl HarnessReport {
	/// Serialises the report as one line of JSON. Metadata only.
	#[must_use]
	pub fn to_json(&self) -> String {
		let report = ReportView {
			checkpoints_compared: self.checkpoints_compared,
			first_divergence: self.first_divergence.as_ref().map(view),
		};
		serde_json::to_string(&report)
			.unwrap_or_else(|_| String::from("{\"error\":\"report serialisation failed\"}"))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn clean_report_serialises_to_literal_json() {
		let r = HarnessReport {
			checkpoints_compared: 4,
			first_divergence: None,
		};
		assert_eq!(
			r.to_json(),
			r#"{"checkpoints_compared":4,"first_divergence":null}"#
		);
	}

	#[test]
	fn divergence_serialises_to_literal_json() {
		let r = HarnessReport {
			checkpoints_compared: 3,
			first_divergence: Some(Divergence {
				checkpoint: "menu".into(),
				first_address: 4096,
				mismatch_bytes: 2,
				range_length: 64,
				runs: vec![(4096, 2)],
				runs_omitted: 0,
			}),
		};
		assert_eq!(
			r.to_json(),
			concat!(
				r#"{"checkpoints_compared":3,"first_divergence":{"checkpoint":"menu","#,
				r#""first_address":4096,"mismatch_bytes":2,"range_length":64,"#,
				r#""runs":[{"address":4096,"length":2}],"runs_omitted":0}}"#
			)
		);
	}

	#[test]
	fn hostile_names_are_sanitised_and_runs_capped() {
		let r = HarnessReport {
			checkpoints_compared: 1,
			first_divergence: Some(Divergence {
				checkpoint: format!("a\nb\u{e9}{}", "z".repeat(500)),
				first_address: 0,
				mismatch_bytes: 1000,
				range_length: 1000,
				runs: (0..100).map(|i| (i, 1)).collect(),
				runs_omitted: 7,
			}),
		};
		let json = r.to_json();
		assert!(json.contains(r#""checkpoint":"a?b?zzz"#));
		assert!(!json.contains('\n'));
		assert!(json.contains(r#""runs_omitted":43"#));
		assert_eq!(safe_name(&"q".repeat(500)).len(), MAX_NAME_LEN);
	}
}
