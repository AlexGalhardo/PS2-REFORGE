//! Privacy test: a report built from sources full of recognisable byte
//! patterns must contain none of them (epic D-7).

use reforgeon_oracle::OracleError;
use reforgeon_oracle::checkpoint::{Checkpoint, CheckpointFile, MemoryRange};
use reforgeon_oracle::harness::{Divergence, Harness, HarnessReport, Side, Stepper};
use reforgeon_oracle::snapshot::write_snapshot;
use reforgeon_oracle::source::SnapshotFileSource;
use serde_json::Value;

const MARKER: &[u8] = b"SECRETGAMEDATA";
const ALLOWED_KEYS: [&str; 9] = [
	"checkpoints_compared",
	"first_divergence",
	"checkpoint",
	"first_address",
	"mismatch_bytes",
	"range_length",
	"runs",
	"runs_omitted",
	"address",
];

struct NoStep;

impl Stepper for NoStep {
	fn advance_to(&mut self, _checkpoint: &str) -> Result<(), OracleError> {
		Ok(())
	}
}

/// Walks the JSON and fails on anything that could carry memory contents.
fn scan(value: &Value, depth: usize) {
	assert!(depth < 8, "report nests too deeply");
	match value {
		Value::String(s) => {
			assert!(s.chars().count() <= 64, "string longer than a name: {s}");
			assert!(s.chars().all(|c| (' '..='~').contains(&c)), "unprintable");
		}
		Value::Array(items) => {
			assert!(items.len() <= 64, "array too long");
			let all_small_ints = !items.is_empty()
				&& items
					.iter()
					.all(|i| i.as_u64().is_some_and(|n| u8::try_from(n).is_ok()));
			assert!(!all_small_ints, "array looks like a byte array");
			for i in items {
				scan(i, depth + 1);
			}
		}
		Value::Object(map) => {
			for (k, v) in map {
				assert!(
					ALLOWED_KEYS.contains(&k.as_str()) || k == "length",
					"unexpected key {k}"
				);
				scan(v, depth + 1);
			}
		}
		_ => {}
	}
}

fn marker_bytes(len: usize, shift: usize) -> Vec<u8> {
	(0..len)
		.map(|i| MARKER.get((i + shift) % MARKER.len()).copied().unwrap_or(0))
		.collect()
}

#[test]
fn report_from_patterned_sources_contains_no_content() {
	let dir = tempfile::tempdir().expect("tempdir");
	let left = dir.path().join("a.snap");
	let right = dir.path().join("b.snap");
	let range = MemoryRange {
		address: 0x0010_0000,
		length: 4096,
	};
	write_snapshot(&left, "boot", &[(range, marker_bytes(4096, 0))]).expect("write a");
	write_snapshot(&right, "boot", &[(range, marker_bytes(4096, 3))]).expect("write b");

	let file = CheckpointFile {
		checkpoints: vec![Checkpoint {
			name: "boot".into(),
			ranges: vec![range],
		}],
	};
	let a = Side {
		source: SnapshotFileSource::open(&left).expect("open a"),
		stepper: NoStep,
	};
	let b = Side {
		source: SnapshotFileSource::open(&right).expect("open b"),
		stepper: NoStep,
	};
	let report = Harness::new(a, b, file).run().expect("run");
	let d = report.first_divergence.as_ref().expect("they differ");
	assert!(d.mismatch_bytes > 0);

	let json = report.to_json();
	let marker = String::from_utf8_lossy(MARKER);
	assert!(!json.contains(marker.as_ref()));
	assert!(!json.contains("SECRET"));
	let decimal: Vec<String> = MARKER.iter().map(u8::to_string).collect();
	assert!(!json.contains(&decimal.join(",")));
	let hex = String::from_utf8_lossy(MARKER)
		.bytes()
		.fold(String::new(), |mut acc, b| {
			use std::fmt::Write;
			// Writing to a String cannot fail.
			let _ = write!(acc, "{b:02x}");
			acc
		});
	assert!(!json.to_lowercase().contains(&hex));

	let parsed: Value = serde_json::from_str(&json).expect("valid JSON");
	scan(&parsed, 0);
}

#[test]
fn hostile_names_and_huge_run_lists_stay_within_limits() {
	let report = HarnessReport {
		checkpoints_compared: 7,
		first_divergence: Some(Divergence {
			checkpoint: format!("\u{0}\n\t\u{1F600}{}", "x".repeat(10_000)),
			first_address: 1,
			mismatch_bytes: 5_000,
			range_length: 5_000,
			runs: (0..5_000).map(|i| (i, 1)).collect(),
			runs_omitted: 0,
		}),
	};
	let json = report.to_json();
	assert!(json.len() < 8_192, "report is not bounded: {}", json.len());
	let parsed: Value = serde_json::from_str(&json).expect("valid JSON");
	scan(&parsed, 0);
	let name = parsed["first_divergence"]["checkpoint"]
		.as_str()
		.expect("name");
	assert_eq!(name.chars().count(), 64);
}
