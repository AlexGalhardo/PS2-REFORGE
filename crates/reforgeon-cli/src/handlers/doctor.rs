//! `reforgeon doctor` (SDD-050 section 6.9): the check list, a summary and the exit status.
//!
//! The diagnostic bundle (`--bundle`) is a Proposed flag that SDD-000 does not register, so it is
//! not parsed or rendered here.

use serde_json::{Map, Value, json};

use super::Rendered;
use crate::backend::{Backend, BackendError, CheckStatus, DoctorView};
use crate::render::human::{self, Style, Tone};

fn plural(n: u32, one: &str, many: &str) -> String {
	format!("{n} {}", if n == 1 { one } else { many })
}

/// The counters shown are never lower than what the checks themselves say.
fn counts(view: &DoctorView) -> (u32, u32) {
	let count = |wanted: CheckStatus| {
		u32::try_from(view.checks.iter().filter(|c| c.status == wanted).count()).unwrap_or(u32::MAX)
	};
	(
		view.failures.max(count(CheckStatus::Fail)),
		view.warnings.max(count(CheckStatus::Warn)),
	)
}

/// Runs `doctor` and renders it. Exit 1 when any check fails; warnings alone exit 0.
///
/// # Errors
/// The backend's error when the checks cannot be run.
pub fn run(backend: &dyn Backend, style: Style) -> Result<Rendered, BackendError> {
	let view = backend.doctor()?;
	let (failures, warnings) = counts(&view);

	let mut lines: Vec<String> = view
		.checks
		.iter()
		.map(|check| {
			let (tone, word) = match check.status {
				CheckStatus::Ok => (Tone::Ok, "ok"),
				CheckStatus::Warn => (Tone::Warn, "warn"),
				CheckStatus::Fail => (Tone::Fail, "fail"),
			};
			let line = check.message.as_deref().unwrap_or(&check.id);
			format!(
				"{}  {}",
				style.paint(tone, &format!("{word:<4}")),
				human::sanitize(line)
			)
		})
		.collect();
	lines.push(format!(
		"{}, {}",
		plural(warnings, "warning", "warnings"),
		plural(failures, "failure", "failures")
	));
	let text = lines.join("\n") + "\n";

	let checks: Vec<Value> = view
		.checks
		.iter()
		.map(|c| {
			let mut entry = Map::new();
			entry.insert("id".to_owned(), json!(c.id));
			entry.insert("status".to_owned(), json!(c.status.as_str()));
			if let Some(message) = &c.message {
				entry.insert("message".to_owned(), json!(message));
			}
			Value::Object(entry)
		})
		.collect();

	Ok(Rendered {
		data: json!({ "checks": checks, "failures": failures, "warnings": warnings }),
		text,
		exit_code: u8::from(failures > 0),
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::backend::{ConfigEntryView, DoctorCheck};
	use reforgeon_core::GameId;

	struct Fake(Result<DoctorView, BackendError>);

	impl Backend for Fake {
		fn config_get(&self, _: &str, _: Option<&GameId>) -> Result<ConfigEntryView, BackendError> {
			Err(BackendError::usage("unused: config", None))
		}
		fn config_set(
			&self,
			_: &str,
			_: &str,
			_: Option<&GameId>,
		) -> Result<ConfigEntryView, BackendError> {
			Err(BackendError::usage("unused: config", None))
		}
		fn config_unset(
			&self,
			_: &str,
			_: Option<&GameId>,
		) -> Result<ConfigEntryView, BackendError> {
			Err(BackendError::usage("unused: config", None))
		}
		fn config_list(&self, _: Option<&GameId>) -> Result<Vec<ConfigEntryView>, BackendError> {
			Err(BackendError::usage("unused: config", None))
		}
		fn doctor(&self) -> Result<DoctorView, BackendError> {
			self.0.clone()
		}
		crate::backend::unused_documents!();
		crate::backend::unused_saves!();
		crate::backend::unused_jobs!();
	}

	fn check(id: &str, status: CheckStatus, message: Option<&str>) -> DoctorCheck {
		DoctorCheck {
			id: id.to_owned(),
			status,
			message: message.map(str::to_owned),
		}
	}

	fn view(checks: Vec<DoctorCheck>, failures: u32, warnings: u32) -> DoctorView {
		DoctorView {
			checks,
			failures,
			warnings,
		}
	}

	fn render(v: DoctorView, color: bool) -> Rendered {
		run(&Fake(Ok(v)), Style::new(color)).unwrap()
	}

	#[test]
	fn warnings_alone_exit_0() {
		let r = render(
			view(
				vec![
					check("data-dir", CheckStatus::Ok, Some("data directory writable")),
					check(
						"image-present:SLUS-21304",
						CheckStatus::Warn,
						Some("image missing"),
					),
				],
				0,
				1,
			),
			false,
		);
		assert_eq!(r.exit_code, 0);
		assert_eq!(
			r.text,
			"ok    data directory writable\nwarn  image missing\n1 warning, 0 failures\n"
		);
	}

	#[test]
	fn one_failure_exits_1() {
		let r = render(
			view(
				vec![
					check("a", CheckStatus::Ok, None),
					check("b", CheckStatus::Fail, Some("data directory not writable")),
				],
				1,
				0,
			),
			false,
		);
		assert_eq!(r.exit_code, 1);
		assert_eq!(
			r.text,
			"ok    a\nfail  data directory not writable\n0 warnings, 1 failure\n"
		);
	}

	#[test]
	fn json_shape_matches_sdd_050_section_6_9() {
		let r = render(
			view(
				vec![
					check("data-dir", CheckStatus::Ok, None),
					check(
						"image-present:SLUS-21304",
						CheckStatus::Warn,
						Some("image missing"),
					),
				],
				0,
				1,
			),
			false,
		);
		assert_eq!(
			r.data,
			json!({
				"checks": [
					{ "id": "data-dir", "status": "ok" },
					{ "id": "image-present:SLUS-21304", "status": "warn", "message": "image missing" },
				],
				"failures": 0,
				"warnings": 1,
			})
		);
	}

	#[test]
	fn counters_never_undercount_the_checks() {
		let r = render(
			view(
				vec![
					check("a", CheckStatus::Fail, None),
					check("b", CheckStatus::Warn, None),
					check("c", CheckStatus::Warn, None),
				],
				0,
				0,
			),
			false,
		);
		assert_eq!(r.data["failures"], 1);
		assert_eq!(r.data["warnings"], 2);
		assert_eq!(r.exit_code, 1);
		assert!(r.text.ends_with("2 warnings, 1 failure\n"));
	}

	#[test]
	fn an_empty_check_list_is_a_clean_run() {
		let r = render(view(Vec::new(), 0, 0), false);
		assert_eq!(r.exit_code, 0);
		assert_eq!(r.text, "0 warnings, 0 failures\n");
		assert_eq!(r.data["checks"], json!([]));
	}

	#[test]
	fn colour_paints_only_the_status_word() {
		let r = render(
			view(vec![check("a", CheckStatus::Fail, Some("m"))], 1, 0),
			true,
		);
		assert!(
			r.text.starts_with("\u{1b}[31mfail\u{1b}[0m  m\n"),
			"{:?}",
			r.text
		);
		let r = render(
			view(vec![check("a", CheckStatus::Fail, Some("m"))], 1, 0),
			false,
		);
		assert!(!r.text.contains('\u{1b}'));
	}

	#[test]
	fn hostile_messages_are_escaped_in_text_and_intact_in_json() {
		let r = render(
			view(
				vec![check("a", CheckStatus::Warn, Some("x\u{1b}[2J\ny"))],
				0,
				1,
			),
			false,
		);
		assert_eq!(r.text.lines().count(), 2);
		assert!(!r.text.contains('\u{1b}'));
		assert_eq!(r.data["checks"][0]["message"], "x\u{1b}[2J\ny");
	}

	#[test]
	fn backend_errors_pass_through() {
		let e = BackendError::usage("unused: doctor", None);
		let got = run(&Fake(Err(e.clone())), Style::new(false)).unwrap_err();
		assert_eq!(got, e);
	}
}
