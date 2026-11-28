//! The focus report of the flow tests (EPIC-013 section 6.3).

use slint::ComponentHandle;

use crate::ui::{AppWindow, Focus};

/// The accessible name of the element that has the focus ("" before anything took it).
#[must_use]
pub fn focus_name(window: &AppWindow) -> String {
	window.global::<Focus>().get_current().to_string()
}

/// The names of the focused elements after each step of a flow.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FocusReport {
	steps: Vec<String>,
}

impl FocusReport {
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// Records the focus now.
	pub fn record(&mut self, window: &AppWindow) {
		self.steps.push(focus_name(window));
	}

	#[must_use]
	pub fn steps(&self) -> &[String] {
		&self.steps
	}
}
