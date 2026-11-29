//! The registry of layers (dialogs) and the focus report (EPIC-013 section 6.3).
//!
//! Every dialog or layer of the window registers an identifier, how to open it, where its
//! initial focus is and where the focus goes back to. The no-trap test enumerates the
//! registry, and a test compares it with the layers `ui/app.slint` instantiates, so a new
//! dialog without a registration fails.

use slint::ComponentHandle;

use crate::ui::{AppWindow, Focus, Route, Ui};

/// A dialog or layer. It closes with the Back action (Escape or the pad back input).
#[derive(Clone, Copy)]
pub struct LayerSpec {
	/// The `in-out` property of the `Ui` global that shows the layer: `import-open`.
	pub id: &'static str,
	/// The screen the layer opens from.
	pub route: Route,
	pub is_open: fn(&Ui<'_>) -> bool,
	/// Opens the layer the way the user does.
	pub open: fn(&Ui<'_>),
	/// The accessible name of the element that has the focus when the layer opens.
	pub initial_focus: &'static str,
	/// The accessible name of the element that has the focus once the layer is closed.
	pub returns_focus_to: &'static str,
	/// The layer this one opens above: it stays open when this one closes (and Back closes it
	/// next).
	pub below: Option<&'static str>,
}

/// Every layer of the launcher window.
pub const LAYERS: [LayerSpec; 4] = [
	// The file browser is above the import dialog, so Back reaches it first.
	LayerSpec {
		id: "browser-open",
		route: Route::Library,
		is_open: |ui| ui.get_browser_open(),
		open: |ui| {
			ui.invoke_add_disc();
			ui.invoke_choose_disc();
		},
		initial_focus: "Files and folders",
		returns_focus_to: "Choose a disc",
		below: Some("import-open"),
	},
	LayerSpec {
		id: "import-open",
		route: Route::Library,
		is_open: |ui| ui.get_import_open(),
		open: |ui| ui.invoke_add_disc(),
		initial_focus: "Path to the disc image",
		returns_focus_to: "Add disc",
		below: None,
	},
	LayerSpec {
		id: "remove-open",
		route: Route::Detail,
		is_open: |ui| ui.get_remove_open(),
		open: |ui| ui.invoke_remove_requested(),
		initial_focus: "Cancel",
		returns_focus_to: "Remove",
		below: None,
	},
	LayerSpec {
		id: "close-open",
		route: Route::Library,
		is_open: |ui| ui.get_close_open(),
		open: |ui| ui.set_close_open(true),
		initial_focus: "Stay open",
		returns_focus_to: "Game library",
		below: None,
	},
];

/// The first layer that is open, if any: the one the Back action closes.
#[must_use]
pub fn open_layer(ui: &Ui<'_>) -> Option<&'static LayerSpec> {
	LAYERS.iter().find(|l| (l.is_open)(ui))
}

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
