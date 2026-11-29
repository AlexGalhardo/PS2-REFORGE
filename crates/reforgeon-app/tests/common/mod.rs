//! Helpers shared by the Slint component tests. Items are used by different test files.
#![allow(dead_code, unused_imports, reason = "each test file uses a subset")]
#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

pub mod app;
pub mod fake_backend;
pub mod fake_browser;
pub mod fake_engine;
pub mod faulty_backend;
mod fixtures;
pub mod flow;
pub mod pad_rig;
pub use fixtures::entry;

use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};

/// Headless backend on the current thread, without an event loop.
pub fn init() {
	thread_local! {
		static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
	}
	if !DONE.with(std::cell::Cell::get) {
		i_slint_backend_testing::init_no_event_loop();
		DONE.with(|d| d.set(true));
	}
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

/// A scratch directory under the system temporary directory, removed on drop.
pub struct TempDir(pub std::path::PathBuf);

impl TempDir {
	pub fn new(tag: &str) -> Self {
		use std::sync::atomic::{AtomicUsize, Ordering};
		static N: AtomicUsize = AtomicUsize::new(0);
		let dir = std::env::temp_dir().join(format!(
			"reforgeon-app-test-{}-{}-{tag}",
			std::process::id(),
			N.fetch_add(1, Ordering::SeqCst)
		));
		std::fs::create_dir_all(&dir).expect("scratch dir");
		Self(dir)
	}

	pub fn path(&self) -> &std::path::Path {
		&self.0
	}
}

impl Drop for TempDir {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.0);
	}
}

/// Snapshot check: `UPDATE_SNAPSHOTS=1` writes the file, otherwise it must match.
pub fn snapshot(name: &str, value: &serde_json::Value) {
	let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("tests/snapshots")
		.join(format!("{name}.json"));
	let text = serde_json::to_string_pretty(value).expect("json") + "\n";
	if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
		std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
		std::fs::write(&path, &text).expect("write snapshot");
	}
	let want = std::fs::read_to_string(&path)
		.unwrap_or_default()
		.replace("\r\n", "\n");
	assert_eq!(
		text, want,
		"snapshot {name} differs (UPDATE_SNAPSHOTS=1 to rewrite)"
	);
}
