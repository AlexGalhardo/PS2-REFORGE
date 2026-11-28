//! Helpers shared by the Slint component tests. Items are used by different test files.
#![allow(dead_code, reason = "each test file uses a subset")]
#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};

/// Headless backend on the current thread, without an event loop.
pub fn init() {
	i_slint_backend_testing::init_no_event_loop();
}

/// Lets pending property-change handlers and timers run (no event loop in the testing backend).
pub fn settle() {
	i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(50));
	slint::platform::update_timers_and_animations();
}

pub fn press(window: &slint::Window, key: Key) {
	let text: SharedString = key.into();
	window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
	window.dispatch_event(WindowEvent::KeyReleased { text });
}

pub fn press_text(window: &slint::Window, text: &str) {
	let s = SharedString::from(text);
	window.dispatch_event(WindowEvent::KeyPressed { text: s.clone() });
	window.dispatch_event(WindowEvent::KeyReleased { text: s });
}

pub fn type_text(window: &slint::Window, text: &str) {
	for ch in text.chars() {
		press_text(window, &ch.to_string());
	}
}

pub fn find(component: &impl ComponentHandle, label: &str) -> Vec<ElementHandle> {
	ElementHandle::find_by_accessible_label(component, label).collect()
}

/// The single element with this accessible label and role.
pub fn one(component: &impl ComponentHandle, label: &str, role: AccessibleRole) -> ElementHandle {
	let found: Vec<_> = find(component, label)
		.into_iter()
		.filter(|e| e.accessible_role() == Some(role))
		.collect();
	assert_eq!(
		found.len(),
		1,
		"expected one {role:?} labelled {label:?}, found {}",
		found.len()
	);
	found.into_iter().next().expect("one element")
}
