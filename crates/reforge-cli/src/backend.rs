//! The seam between the command line and the application: everything a command needs from
//! `reforge-core` goes through [`Backend`], so handlers and renderers are tested with a fake.
//!
//! Delivery 1 ships only [`NotWiredBackend`]; a `CoreBackend` over `reforge_core::Core` replaces
//! it in delivery 2.

use reforge_core::GameId;
use serde_json::Value;

/// Why a backend call failed, as far as rendering is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
	/// The command exists but is not connected to the application yet (interim, EPIC-005 D-13).
	NotWired,
	Failed,
	/// The job was cancelled; this is not a failure of the program.
	Cancelled,
}

/// A failure reported by the backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendError {
	/// Registry code `RF-<AREA>-NNN` when the failure has one.
	pub code: Option<String>,
	pub message: String,
	pub hint: Option<String>,
	/// Exit code the core reports; converted through `ExitStatus::from_code` by the dispatcher.
	pub exit_code: i32,
	pub kind: ErrorKind,
}

impl BackendError {
	/// Marker error of the interim backend. `RF-CLI-001` is a development marker, not a registry
	/// code, and disappears in delivery 2 (EPIC-005 D-5).
	#[must_use]
	pub fn not_wired(command: &str) -> Self {
		Self {
			code: Some("RF-CLI-001".to_owned()),
			message: format!("command not implemented yet: {command}"),
			hint: None,
			exit_code: 1,
			kind: ErrorKind::NotWired,
		}
	}

	/// A usage error detected after parsing (for example a missing confirmation flag).
	#[must_use]
	pub fn usage(message: impl Into<String>, hint: Option<String>) -> Self {
		Self {
			code: Some("RF-CFG-004".to_owned()),
			message: message.into(),
			hint,
			exit_code: 2,
			kind: ErrorKind::Failed,
		}
	}
}

/// Receives the complete event objects of a running job, in order.
pub trait EventSink {
	fn event(&mut self, event: &Value);
}

/// One setting as shown by `config get` and `config list`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigEntryView {
	pub key: String,
	pub value: Value,
	/// `default`, `global`, `game`, `env` or `flag`.
	pub source: String,
	/// The engine does not honour this key yet.
	pub not_applied: bool,
}

/// Outcome of one `doctor` check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
	Ok,
	Warn,
	Fail,
}

impl CheckStatus {
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Ok => "ok",
			Self::Warn => "warn",
			Self::Fail => "fail",
		}
	}
}

/// One `doctor` check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorCheck {
	pub id: String,
	pub status: CheckStatus,
	pub message: Option<String>,
}

/// Result of `doctor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorView {
	pub checks: Vec<DoctorCheck>,
	pub failures: u32,
	pub warnings: u32,
}

/// Everything the commands need from the application.
///
/// One-document commands return the `data` value; job commands emit events into the sink and
/// end with exactly one terminal event. Methods a backend does not implement answer with
/// [`BackendError::not_wired`].
#[expect(
	clippy::missing_errors_doc,
	reason = "every method fails with the BackendError of the operation it names; one statement on the trait covers them"
)]
pub trait Backend {
	fn config_get(&self, key: &str, game: Option<&GameId>)
	-> Result<ConfigEntryView, BackendError>;
	fn config_set(
		&self,
		key: &str,
		value: &str,
		game: Option<&GameId>,
	) -> Result<ConfigEntryView, BackendError>;
	fn config_list(&self, game: Option<&GameId>) -> Result<Vec<ConfigEntryView>, BackendError>;
	fn doctor(&self) -> Result<DoctorView, BackendError>;

	fn library_list(&self) -> Result<Value, BackendError> {
		Err(BackendError::not_wired("library list"))
	}
	fn library_show(&self, _game: &str) -> Result<Value, BackendError> {
		Err(BackendError::not_wired("library show"))
	}
	fn library_remove(&self, _game: &str) -> Result<Value, BackendError> {
		Err(BackendError::not_wired("library remove"))
	}
	fn engine_status(&self) -> Result<Value, BackendError> {
		Err(BackendError::not_wired("engine status"))
	}

	fn identify(&self, _image: &str, _sink: &mut dyn EventSink) -> Result<(), BackendError> {
		Err(BackendError::not_wired("identify"))
	}
	fn analyze(&self, _target: &str, _sink: &mut dyn EventSink) -> Result<(), BackendError> {
		Err(BackendError::not_wired("analyze"))
	}
	fn library_add(&self, _image: &str, _sink: &mut dyn EventSink) -> Result<(), BackendError> {
		Err(BackendError::not_wired("library add"))
	}
	fn engine_prepare(&self, _sink: &mut dyn EventSink) -> Result<(), BackendError> {
		Err(BackendError::not_wired("engine prepare"))
	}
	fn engine_verify(&self, _sink: &mut dyn EventSink) -> Result<(), BackendError> {
		Err(BackendError::not_wired("engine verify"))
	}
	fn build(&self, _game: &str, _sink: &mut dyn EventSink) -> Result<(), BackendError> {
		Err(BackendError::not_wired("build"))
	}
	fn run(
		&self,
		_game: &str,
		_build: Option<&str>,
		_sink: &mut dyn EventSink,
	) -> Result<(), BackendError> {
		Err(BackendError::not_wired("run"))
	}
	fn report(&self, _game: &str, _sink: &mut dyn EventSink) -> Result<(), BackendError> {
		Err(BackendError::not_wired("report"))
	}
}

/// Backend of delivery 1: every command answers `RF-CLI-001`.
pub struct NotWiredBackend;

impl Backend for NotWiredBackend {
	fn config_get(
		&self,
		_key: &str,
		_game: Option<&GameId>,
	) -> Result<ConfigEntryView, BackendError> {
		Err(BackendError::not_wired("config get"))
	}
	fn config_set(
		&self,
		_key: &str,
		_value: &str,
		_game: Option<&GameId>,
	) -> Result<ConfigEntryView, BackendError> {
		Err(BackendError::not_wired("config set"))
	}
	fn config_list(&self, _game: Option<&GameId>) -> Result<Vec<ConfigEntryView>, BackendError> {
		Err(BackendError::not_wired("config list"))
	}
	fn doctor(&self) -> Result<DoctorView, BackendError> {
		Err(BackendError::not_wired("doctor"))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Nothing;
	impl EventSink for Nothing {
		fn event(&mut self, _: &Value) {}
	}

	#[test]
	fn the_interim_backend_answers_every_command_with_the_marker() {
		let b = NotWiredBackend;
		let all: Vec<BackendError> = vec![
			b.config_get("k", None).unwrap_err(),
			b.config_set("k", "v", None).unwrap_err(),
			b.config_list(None).unwrap_err(),
			b.doctor().unwrap_err(),
			b.library_list().unwrap_err(),
			b.library_show("x").unwrap_err(),
			b.library_remove("x").unwrap_err(),
			b.engine_status().unwrap_err(),
			b.identify("i", &mut Nothing).unwrap_err(),
			b.analyze("i", &mut Nothing).unwrap_err(),
			b.library_add("i", &mut Nothing).unwrap_err(),
			b.engine_prepare(&mut Nothing).unwrap_err(),
			b.engine_verify(&mut Nothing).unwrap_err(),
			b.build("g", &mut Nothing).unwrap_err(),
			b.run("g", None, &mut Nothing).unwrap_err(),
			b.report("g", &mut Nothing).unwrap_err(),
		];
		assert_eq!(all.len(), 16);
		for e in all {
			assert_eq!(e.kind, ErrorKind::NotWired);
			assert_eq!(e.code.as_deref(), Some("RF-CLI-001"));
			assert_eq!(e.exit_code, 1);
			assert!(e.message.starts_with("command not implemented yet: "));
		}
	}

	#[test]
	fn the_marker_names_the_command() {
		assert_eq!(
			BackendError::not_wired("library add").message,
			"command not implemented yet: library add"
		);
	}

	#[test]
	fn usage_errors_carry_the_registry_code_and_exit_2() {
		let e = BackendError::usage("m", Some("h".to_owned()));
		assert_eq!(e.code.as_deref(), Some("RF-CFG-004"));
		assert_eq!(e.exit_code, 2);
		assert_eq!(e.kind, ErrorKind::Failed);
	}
}
