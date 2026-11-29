//! The device in use and the button prompts that follow it (EPIC-013 D-7, D-8, D-18).
//!
//! Prompts are plain text names: no manufacturer logo and no drawn button symbol, so no prompt
//! is a glyph alone and no trademark is reproduced. The "playstation" style uses the text
//! names of that family's buttons (Cross, Circle, Square, Triangle, L1, R1).

use super::action::Action;

/// A pad as the launcher tells controllers apart, in memory only.
pub type PadId = u32;

/// The device that produced the last input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
	Keyboard,
	Gamepad,
}

impl DeviceKind {
	/// What the status text says.
	#[must_use]
	pub fn name(self) -> &'static str {
		match self {
			Self::Keyboard => "Keyboard",
			Self::Gamepad => "Gamepad",
		}
	}
}

/// The value of the `ui.prompts` setting (EPIC-013 section 6.4, default `generic`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PromptStyle {
	#[default]
	Generic,
	Auto,
	Keyboard,
	Xbox,
	PlayStation,
}

impl PromptStyle {
	/// Parses the setting value.
	#[must_use]
	pub fn parse(value: &str) -> Option<Self> {
		Some(match value {
			"generic" => Self::Generic,
			"auto" => Self::Auto,
			"keyboard" => Self::Keyboard,
			"xbox" => Self::Xbox,
			"playstation" => Self::PlayStation,
			_ => return None,
		})
	}
}

/// A family of controllers whose button names differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadFamily {
	Generic,
	Xbox,
	PlayStation,
}

impl PadFamily {
	/// A guess from the name a controller reports. A wrong guess is cosmetic, and the result
	/// is shown only with the "guessed" note (`ui.prompts` = `auto`).
	#[must_use]
	pub fn guess(reported_name: &str) -> Self {
		let name = reported_name.to_ascii_lowercase();
		if name.contains("xbox") || name.contains("x-box") || name.contains("xinput") {
			Self::Xbox
		} else if name.contains("dualsense")
			|| name.contains("dualshock")
			|| name.contains("playstation")
			|| name.contains("wireless controller")
		{
			Self::PlayStation
		} else {
			Self::Generic
		}
	}
}

/// Which table of names the prompts use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelSet {
	Keyboard,
	Generic,
	Xbox,
	PlayStation,
}

/// The name of the control that triggers `action` in `set`.
#[must_use]
pub fn control_label(set: LabelSet, action: Action) -> Option<&'static str> {
	use Action as A;
	use LabelSet as S;
	Some(match (set, action) {
		(S::Keyboard, A::Up) => "Up",
		(S::Keyboard, A::Down) => "Down",
		(S::Keyboard, A::Left) => "Left",
		(S::Keyboard, A::Right) => "Right",
		(S::Keyboard, A::Accept) => "Enter",
		(S::Keyboard, A::Back) => "Esc",
		(S::Keyboard, A::SectionPrev) => "Ctrl+Shift+Tab",
		(S::Keyboard, A::SectionNext) => "Ctrl+Tab",
		(S::Keyboard, A::RegionNext) => "F6",
		(S::Keyboard, A::PageUp) => "PgUp",
		(S::Keyboard, A::PageDown) => "PgDn",
		(S::Keyboard, A::Search) => "/",
		(S::Keyboard, A::Build) => "F5",
		(S::Keyboard, A::ToggleView) => "G",
		(S::Keyboard, A::Run) => "Ctrl+Enter",
		(_, A::Up | A::Down | A::Left | A::Right) => "D-pad",
		(S::Generic | S::Xbox, A::Accept) => "A",
		(S::Generic | S::Xbox, A::Back) => "B",
		(S::Generic | S::Xbox, A::Build) => "X",
		(S::Generic | S::Xbox, A::Search) => "Y",
		(S::Generic | S::Xbox, A::SectionPrev) => "LB",
		(S::Generic | S::Xbox, A::SectionNext) => "RB",
		(S::Generic | S::Xbox, A::PageUp) => "LT",
		(S::Generic | S::Xbox, A::PageDown) => "RT",
		(S::Generic, A::ToggleView) => "Select",
		(S::Generic, A::Menu) => "Start",
		(S::Xbox, A::ToggleView) => "View",
		(S::Xbox, A::Menu) => "Menu",
		(S::PlayStation, A::Accept) => "Cross",
		(S::PlayStation, A::Back) => "Circle",
		(S::PlayStation, A::Build) => "Square",
		(S::PlayStation, A::Search) => "Triangle",
		(S::PlayStation, A::SectionPrev) => "L1",
		(S::PlayStation, A::SectionNext) => "R1",
		(S::PlayStation, A::PageUp) => "L2",
		(S::PlayStation, A::PageDown) => "R2",
		(S::PlayStation, A::ToggleView) => "Create",
		(S::PlayStation, A::Menu) => "Options",
		// A pad has no button for these: the regions follow the D-pad edges, and Run is Accept on Play.
		(S::Keyboard, A::Menu) | (_, A::RegionNext | A::Run) => return None,
	})
}

/// What the action does, in words.
#[must_use]
pub fn action_word(action: Action) -> &'static str {
	match action {
		Action::Up => "Up",
		Action::Down => "Down",
		Action::Left => "Left",
		Action::Right => "Right",
		Action::Accept => "Open",
		Action::Back => "Back",
		Action::SectionPrev => "Previous section",
		Action::SectionNext => "Next section",
		Action::RegionNext => "Next region",
		Action::PageUp => "Page up",
		Action::PageDown => "Page down",
		Action::Menu => "Menu",
		Action::Search => "Search",
		Action::Build => "Build",
		Action::ToggleView => "Grid or list",
		Action::Run => "Run",
	}
}

/// One prompt: the name of the control and what it does, both as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
	pub control: String,
	pub text: String,
}

/// The prompts of the bar at the bottom of the window, for `set`.
#[must_use]
pub fn bar_prompts(set: LabelSet) -> Vec<Prompt> {
	let one = |a: Action| {
		control_label(set, a).map(|c| Prompt {
			control: c.to_owned(),
			text: action_word(a).to_owned(),
		})
	};
	let sections = match (
		control_label(set, Action::SectionPrev),
		control_label(set, Action::SectionNext),
	) {
		(Some(p), Some(n)) if set == LabelSet::Keyboard => Some(Prompt {
			control: n.to_owned(),
			text: format!("Next section ({p} back)"),
		}),
		(Some(p), Some(n)) => Some(Prompt {
			control: format!("{p} / {n}"),
			text: "Section".to_owned(),
		}),
		_ => None,
	};
	[
		one(Action::Accept),
		one(Action::Back),
		one(Action::Search),
		one(Action::Build),
		sections,
	]
	.into_iter()
	.flatten()
	.collect()
}

/// The device last used, the controllers present and the style setting.
#[derive(Debug)]
pub struct DeviceState {
	last: DeviceKind,
	last_pad: Option<PadId>,
	pads: Vec<(PadId, PadFamily)>,
	style: PromptStyle,
}

impl Default for DeviceState {
	fn default() -> Self {
		Self {
			last: DeviceKind::Keyboard,
			last_pad: None,
			pads: Vec::new(),
			style: PromptStyle::default(),
		}
	}
}

impl DeviceState {
	#[must_use]
	pub fn new(style: PromptStyle) -> Self {
		Self {
			style,
			..Self::default()
		}
	}

	#[must_use]
	pub fn last(&self) -> DeviceKind {
		self.last
	}

	#[must_use]
	pub fn style(&self) -> PromptStyle {
		self.style
	}

	pub fn set_style(&mut self, style: PromptStyle) {
		self.style = style;
	}

	/// The controllers that are connected.
	#[must_use]
	pub fn pad_count(&self) -> usize {
		self.pads.len()
	}

	/// A key was used.
	pub fn key_used(&mut self) {
		self.last = DeviceKind::Keyboard;
	}

	/// A button or a stick of this controller was used.
	pub fn pad_used(&mut self, id: PadId) {
		if self.pads.iter().any(|(p, _)| *p == id) {
			self.last = DeviceKind::Gamepad;
			self.last_pad = Some(id);
		}
	}

	/// A controller appeared. Connecting never changes the device in use (D-7).
	pub fn connected(&mut self, id: PadId, reported_name: &str) {
		self.pads.retain(|(p, _)| *p != id);
		self.pads.push((id, PadFamily::guess(reported_name)));
	}

	/// A controller went away; if it was the one in use the prompts return to the keyboard.
	pub fn disconnected(&mut self, id: PadId) {
		self.pads.retain(|(p, _)| *p != id);
		if self.last_pad == Some(id) {
			self.last_pad = None;
			self.last = DeviceKind::Keyboard;
		}
	}

	/// Which table of names the prompts use now.
	#[must_use]
	pub fn label_set(&self) -> LabelSet {
		if self.last == DeviceKind::Keyboard || self.style == PromptStyle::Keyboard {
			return LabelSet::Keyboard;
		}
		match self.style {
			PromptStyle::Xbox => LabelSet::Xbox,
			PromptStyle::PlayStation => LabelSet::PlayStation,
			PromptStyle::Auto => {
				let family = self
					.last_pad
					.and_then(|id| self.pads.iter().find(|(p, _)| *p == id))
					.map_or(PadFamily::Generic, |(_, f)| *f);
				match family {
					PadFamily::Xbox => LabelSet::Xbox,
					PadFamily::PlayStation => LabelSet::PlayStation,
					PadFamily::Generic => LabelSet::Generic,
				}
			}
			PromptStyle::Generic | PromptStyle::Keyboard => LabelSet::Generic,
		}
	}

	/// The note shown with the prompts when the names are a guess.
	#[must_use]
	pub fn note(&self) -> &'static str {
		if self.style == PromptStyle::Auto && self.last == DeviceKind::Gamepad {
			"Button names are guessed from the controller name."
		} else {
			""
		}
	}

	#[must_use]
	pub fn prompts(&self) -> Vec<Prompt> {
		bar_prompts(self.label_set())
	}
}
