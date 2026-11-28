//! Validators for the attested levels C4 to C9 and for `unsupported`.
//!
//! The evidence object of a record is an allow-list: only the keys named for its kind are
//! accepted, so nothing but metadata can enter a report through it. These rules are those
//! of the table in EPIC-006 section 6.

use serde_json::{Map, Value};

use super::evidence::EvidenceKind;
use super::types::FrameTime;

/// Shortest stability run C7 accepts.
pub const C7_MIN_SECONDS: u64 = 1_800;
/// Longest note, in bytes.
pub const MAX_NOTE_BYTES: usize = 1_024;
const MAX_REFERENCE_CHARS: usize = 64;
const SOURCES: [&str; 2] = ["input_recording", "tester_record"];

/// True when `text` looks like a path, a drive, a home directory or a file URL.
pub(crate) fn looks_like_path(text: &str) -> bool {
	let bytes = text.as_bytes();
	let drive = bytes
		.windows(2)
		.any(|w| w[0].is_ascii_alphabetic() && w[1] == b':');
	text.contains(['/', '\\']) || text.contains("..") || text.contains('~') || drive
}

/// True when `text` holds a run of 32 or more hexadecimal digits (a hash).
pub(crate) fn has_hash_run(text: &str) -> bool {
	let mut run = 0;
	for b in text.bytes() {
		if b.is_ascii_hexdigit() {
			run += 1;
			if run >= 32 {
				return true;
			}
		} else {
			run = 0;
		}
	}
	false
}

/// A free-text note or reason: at most 1,024 bytes, one line, printable, no path, no hash.
pub(crate) fn check_text(what: &str, text: &str) -> Result<(), String> {
	if text.len() > MAX_NOTE_BYTES {
		return Err(format!("{what} is longer than {MAX_NOTE_BYTES} bytes"));
	}
	if text.chars().any(char::is_control) {
		return Err(format!("{what} must be one line of printable text"));
	}
	if looks_like_path(text) {
		return Err(format!("{what} must not contain a path"));
	}
	if has_hash_run(text) {
		return Err(format!("{what} must not contain a hash"));
	}
	Ok(())
}

fn object<'a>(evidence: &'a Value, allowed: &[&str]) -> Result<&'a Map<String, Value>, String> {
	let map = evidence
		.as_object()
		.ok_or("the evidence must be a JSON object")?;
	if let Some(extra) = map.keys().find(|k| !allowed.contains(&k.as_str())) {
		return Err(format!("the evidence key {extra:?} is not allowed here"));
	}
	Ok(map)
}

fn count(map: &Map<String, Value>, key: &str) -> Result<u64, String> {
	map.get(key)
		.and_then(Value::as_u64)
		.ok_or_else(|| format!("the evidence needs {key} as a non-negative integer"))
}

fn flag(map: &Map<String, Value>, key: &str) -> Result<bool, String> {
	map.get(key)
		.and_then(Value::as_bool)
		.ok_or_else(|| format!("the evidence needs {key} as true or false"))
}

/// A short name for a stored artifact: letters, digits, `.`, `_`, `-`; not a path or a hash.
fn reference(map: &Map<String, Value>, key: &str) -> Result<(), String> {
	let text = map
		.get(key)
		.and_then(Value::as_str)
		.ok_or_else(|| format!("the evidence needs {key} as text"))?;
	let plain = !text.is_empty()
		&& text.chars().count() <= MAX_REFERENCE_CHARS
		&& text
			.chars()
			.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
		&& !text.contains("..");
	if !plain || has_hash_run(text) {
		return Err(format!(
			"{key} must be a short name of letters, digits, dot, underscore or dash"
		));
	}
	Ok(())
}

fn recording(map: &Map<String, Value>) -> Result<(), String> {
	let source = map.get("source").and_then(Value::as_str);
	if !source.is_some_and(|s| SOURCES.contains(&s)) {
		return Err("the evidence needs source input_recording or tester_record".into());
	}
	reference(map, "reference")
}

/// The frame-time summary of a C7 evidence object.
pub(crate) fn frame_time_of(evidence: &Value) -> Result<FrameTime, String> {
	let value = evidence
		.get("frame_time")
		.ok_or("C7 needs frame_time with mean, 95th and 99th percentile and samples")?;
	let map = object(value, &["mean_ms", "p95_ms", "p99_ms", "samples"])?;
	let number = |key: &str| {
		map.get(key)
			.and_then(Value::as_f64)
			.ok_or_else(|| format!("frame_time needs {key} as a number"))
	};
	let frame_time = FrameTime {
		mean_ms: number("mean_ms")?,
		p95_ms: number("p95_ms")?,
		p99_ms: number("p99_ms")?,
		samples: count(map, "samples")?,
	};
	if !frame_time.is_plausible() {
		return Err("frame_time must be finite, ordered (p95 not above p99) and sampled".into());
	}
	Ok(frame_time)
}

/// Checks the evidence object and notes of a record of `kind`.
///
/// # Errors
/// The reason, as short text, when the record would not support its level.
pub(crate) fn validate_content(
	kind: EvidenceKind,
	evidence: &Value,
	notes: Option<&str>,
) -> Result<(), String> {
	if let Some(notes) = notes {
		check_text("the note", notes)?;
	}
	match kind {
		EvidenceKind::FirstFrame => {
			let map = object(evidence, &["frames_sampled", "non_black_frames", "aborted"])?;
			let sampled = count(map, "frames_sampled")?;
			let non_black = count(map, "non_black_frames")?;
			if sampled == 0 {
				return Err("no frame was sampled".into());
			}
			if non_black > sampled {
				return Err("more non-black frames than sampled frames".into());
			}
			if non_black == 0 {
				return Err("every sampled frame is black: C4 needs a non-black frame".into());
			}
			if flag(map, "aborted")? {
				return Err("the run aborted".into());
			}
		}
		EvidenceKind::MenuNavigation => {
			let map = object(
				evidence,
				&["source", "reference", "frames_changed", "aborted"],
			)?;
			recording(map)?;
			if !flag(map, "frames_changed")? {
				return Err("menu navigation needs changing frames".into());
			}
			if flag(map, "aborted")? {
				return Err("the run aborted".into());
			}
		}
		EvidenceKind::Gameplay => {
			let map = object(evidence, &["source", "reference", "aborted"])?;
			recording(map)?;
			if flag(map, "aborted")? {
				return Err("the run aborted".into());
			}
		}
		EvidenceKind::StableGameplay => {
			let map = object(evidence, &["duration_seconds", "crashed", "frame_time"])?;
			let seconds = count(map, "duration_seconds")?;
			if seconds < C7_MIN_SECONDS {
				return Err(format!(
					"C7 needs at least {C7_MIN_SECONDS} seconds, got {seconds}"
				));
			}
			if flag(map, "crashed")? {
				return Err("the session crashed".into());
			}
			frame_time_of(evidence)?;
		}
		EvidenceKind::CampaignComplete => {
			let map = object(evidence, &["storyline_completed"])?;
			if !flag(map, "storyline_completed")? {
				return Err("the main storyline is not completed".into());
			}
			if notes.is_none_or(|n| n.trim().is_empty()) {
				return Err("C8 needs notes".into());
			}
		}
		EvidenceKind::FullCompatibility => {
			let map = object(evidence, &["criteria_ref", "all_met"])?;
			reference(map, "criteria_ref")?;
			if !flag(map, "all_met")? {
				return Err("not every documented criterion is met".into());
			}
		}
		EvidenceKind::Unsupported => {
			let map = object(evidence, &["reason"])?;
			let reason = map
				.get("reason")
				.and_then(Value::as_str)
				.ok_or("the evidence needs reason as text")?;
			if reason.trim().is_empty() {
				return Err("the reason is empty".into());
			}
			check_text("the reason", reason)?;
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn check(kind: EvidenceKind, evidence: &Value, notes: Option<&str>) -> Result<(), String> {
		validate_content(kind, evidence, notes)
	}

	fn rejects(kind: EvidenceKind, evidence: &Value, notes: Option<&str>, part: &str) {
		let err = check(kind, evidence, notes).expect_err("must be rejected");
		assert!(err.contains(part), "{err:?} lacks {part:?}");
	}

	#[test]
	fn c4_needs_a_non_black_frame_and_no_abort() {
		let ok = json!({"frames_sampled": 120, "non_black_frames": 3, "aborted": false});
		assert!(check(EvidenceKind::FirstFrame, &ok, None).is_ok());
		let black = json!({"frames_sampled": 120, "non_black_frames": 0, "aborted": false});
		rejects(EvidenceKind::FirstFrame, &black, None, "black");
		let none = json!({"frames_sampled": 0, "non_black_frames": 0, "aborted": false});
		rejects(EvidenceKind::FirstFrame, &none, None, "no frame");
		let more = json!({"frames_sampled": 2, "non_black_frames": 3, "aborted": false});
		rejects(EvidenceKind::FirstFrame, &more, None, "more");
		let aborted = json!({"frames_sampled": 2, "non_black_frames": 1, "aborted": true});
		rejects(EvidenceKind::FirstFrame, &aborted, None, "aborted");
		let missing = json!({"frames_sampled": 2, "aborted": false});
		rejects(EvidenceKind::FirstFrame, &missing, None, "non_black_frames");
	}

	#[test]
	fn c5_and_c6_need_a_recording_or_tester_reference() {
		let menu = json!({"source": "input_recording", "reference": "rec-001", "frames_changed": true, "aborted": false});
		assert!(check(EvidenceKind::MenuNavigation, &menu, None).is_ok());
		let still = json!({"source": "input_recording", "reference": "rec-001", "frames_changed": false, "aborted": false});
		rejects(EvidenceKind::MenuNavigation, &still, None, "changing");

		let play = json!({"source": "tester_record", "reference": "form-7", "aborted": false});
		assert!(check(EvidenceKind::Gameplay, &play, None).is_ok());
		let no_ref = json!({"aborted": false});
		rejects(EvidenceKind::Gameplay, &no_ref, None, "source");
		let no_reference = json!({"source": "tester_record", "aborted": false});
		rejects(EvidenceKind::Gameplay, &no_reference, None, "reference");
		let guess = json!({"source": "my own word", "reference": "x", "aborted": false});
		rejects(EvidenceKind::Gameplay, &guess, None, "source");
		let path =
			json!({"source": "tester_record", "reference": "C:/Users/me/rec", "aborted": false});
		rejects(EvidenceKind::Gameplay, &path, None, "reference");
		let aborted = json!({"source": "tester_record", "reference": "form-7", "aborted": true});
		rejects(EvidenceKind::Gameplay, &aborted, None, "aborted");
	}

	fn c7(seconds: u64) -> Value {
		json!({
			"duration_seconds": seconds,
			"crashed": false,
			"frame_time": {"mean_ms": 16.6, "p95_ms": 20.0, "p99_ms": 25.0, "samples": 100_000},
		})
	}

	#[test]
	fn c7_needs_1800_seconds_without_a_crash_and_frame_times() {
		assert!(check(EvidenceKind::StableGameplay, &c7(1_800), None).is_ok());
		rejects(EvidenceKind::StableGameplay, &c7(1_799), None, "1800");
		let mut crashed = c7(2_000);
		crashed["crashed"] = json!(true);
		rejects(EvidenceKind::StableGameplay, &crashed, None, "crashed");
		let no_frames = json!({"duration_seconds": 2000, "crashed": false});
		rejects(EvidenceKind::StableGameplay, &no_frames, None, "frame_time");
		let mut partial = c7(2_000);
		partial["frame_time"] = json!({"mean_ms": 16.6, "p95_ms": 20.0, "samples": 5});
		rejects(EvidenceKind::StableGameplay, &partial, None, "p99_ms");
		let mut zero = c7(2_000);
		zero["frame_time"]["samples"] = json!(0);
		rejects(EvidenceKind::StableGameplay, &zero, None, "sampled");
	}

	#[test]
	fn c8_and_c9_need_their_documented_fields() {
		let done = json!({"storyline_completed": true});
		assert!(check(EvidenceKind::CampaignComplete, &done, Some("credits seen")).is_ok());
		rejects(EvidenceKind::CampaignComplete, &done, None, "notes");
		let not_done = json!({"storyline_completed": false});
		rejects(
			EvidenceKind::CampaignComplete,
			&not_done,
			Some("x"),
			"not completed",
		);

		let all = json!({"criteria_ref": "criteria-v1", "all_met": true});
		assert!(check(EvidenceKind::FullCompatibility, &all, None).is_ok());
		let some = json!({"criteria_ref": "criteria-v1", "all_met": false});
		rejects(EvidenceKind::FullCompatibility, &some, None, "criterion");
		let missing = json!({"all_met": true});
		rejects(
			EvidenceKind::FullCompatibility,
			&missing,
			None,
			"criteria_ref",
		);
	}

	#[test]
	fn unsupported_needs_a_plain_reason() {
		let ok = json!({"reason": "boot loops in the first frame"});
		assert!(check(EvidenceKind::Unsupported, &ok, None).is_ok());
		rejects(
			EvidenceKind::Unsupported,
			&json!({"reason": " "}),
			None,
			"empty",
		);
		rejects(EvidenceKind::Unsupported, &json!({}), None, "reason");
	}

	#[test]
	fn unknown_keys_and_non_objects_are_refused() {
		let extra =
			json!({"frames_sampled": 5, "non_black_frames": 1, "aborted": false, "log": "text"});
		rejects(EvidenceKind::FirstFrame, &extra, None, "not allowed");
		rejects(EvidenceKind::FirstFrame, &json!([1]), None, "object");
	}

	#[test]
	fn notes_are_single_line_short_and_free_of_paths_and_hashes() {
		let ok = json!({"reason": "fine"});
		for bad in [
			"line one\nline two",
			"C:\\Users\\someone\\game",
			"see /home/someone/x",
			"drive D:x",
			"../escape",
			"~/notes",
			&"a".repeat(1_025),
			"hash 0123456789abcdef0123456789abcdef0123456789abcdef",
		] {
			assert!(
				check(EvidenceKind::Unsupported, &ok, Some(bad)).is_err(),
				"{bad:?}"
			);
		}
		assert!(check(EvidenceKind::Unsupported, &ok, Some(&"x".repeat(1_024))).is_ok());
	}
}
