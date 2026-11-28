//! The device-neutral actions and the table of pad buttons (EPIC-013 D-1, D-4).
//! A pad action is turned into the key event that the same action produces on a keyboard, so
//! a flow that works with keys works with the pad by construction.

/// What a key or a pad button asks the launcher to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
	Up,
	Down,
	Left,
	Right,
	Accept,
	Back,
	SectionPrev,
	SectionNext,
	RegionNext,
	PageUp,
	PageDown,
	Menu,
	Search,
	Build,
	ToggleView,
	Run,
}

impl Action {
	/// Every action, in the order of EPIC-013 D-1.
	pub const ALL: [Self; 16] = [
		Self::Up,
		Self::Down,
		Self::Left,
		Self::Right,
		Self::Accept,
		Self::Back,
		Self::SectionPrev,
		Self::SectionNext,
		Self::RegionNext,
		Self::PageUp,
		Self::PageDown,
		Self::Menu,
		Self::Search,
		Self::Build,
		Self::ToggleView,
		Self::Run,
	];

	/// A direction that repeats while it is held.
	#[must_use]
	pub fn is_direction(self) -> bool {
		matches!(self, Self::Up | Self::Down | Self::Left | Self::Right)
	}

	/// A name for logs and tests; never shown to the user.
	#[must_use]
	pub fn name(self) -> &'static str {
		match self {
			Self::Up => "up",
			Self::Down => "down",
			Self::Left => "left",
			Self::Right => "right",
			Self::Accept => "accept",
			Self::Back => "back",
			Self::SectionPrev => "section-prev",
			Self::SectionNext => "section-next",
			Self::RegionNext => "region-next",
			Self::PageUp => "page-up",
			Self::PageDown => "page-down",
			Self::Menu => "menu",
			Self::Search => "search",
			Self::Build => "build",
			Self::ToggleView => "toggle-view",
			Self::Run => "run",
		}
	}
}

/// A key of the logical key set the launcher uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
	Up,
	Down,
	Left,
	Right,
	Enter,
	Space,
	Escape,
	Tab,
	/// What a keyboard reports for Shift+Tab.
	Backtab,
	PageUp,
	PageDown,
	F5,
	F6,
	Char(char),
}

/// A key with the modifiers held while it is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyStroke {
	pub key: Key,
	pub ctrl: bool,
	pub shift: bool,
}

impl KeyStroke {
	#[must_use]
	pub const fn plain(key: Key) -> Self {
		Self {
			key,
			ctrl: false,
			shift: false,
		}
	}

	#[must_use]
	pub const fn ctrl(key: Key) -> Self {
		Self {
			key,
			ctrl: true,
			shift: false,
		}
	}

	#[must_use]
	pub const fn ctrl_shift(key: Key) -> Self {
		Self {
			key,
			ctrl: true,
			shift: true,
		}
	}
}

/// A pad button by position, not by the name a manufacturer gives it (EPIC-013 section 12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadButton {
	South,
	East,
	West,
	North,
	DpadUp,
	DpadDown,
	DpadLeft,
	DpadRight,
	LeftShoulder,
	RightShoulder,
	LeftTrigger,
	RightTrigger,
	Select,
	Start,
	LeftThumb,
	RightThumb,
	Guide,
}

impl PadButton {
	pub const ALL: [Self; 17] = [
		Self::South,
		Self::East,
		Self::West,
		Self::North,
		Self::DpadUp,
		Self::DpadDown,
		Self::DpadLeft,
		Self::DpadRight,
		Self::LeftShoulder,
		Self::RightShoulder,
		Self::LeftTrigger,
		Self::RightTrigger,
		Self::Select,
		Self::Start,
		Self::LeftThumb,
		Self::RightThumb,
		Self::Guide,
	];
}

/// The launcher's pad map (D-4), from the common input mapping of
/// `docs/design/launcher-models.md`. It is not remappable in this epic.
pub const PAD_MAP: [(PadButton, Action); 14] = [
	(PadButton::DpadUp, Action::Up),
	(PadButton::DpadDown, Action::Down),
	(PadButton::DpadLeft, Action::Left),
	(PadButton::DpadRight, Action::Right),
	(PadButton::South, Action::Accept),
	(PadButton::East, Action::Back),
	(PadButton::West, Action::Build),
	(PadButton::North, Action::Search),
	(PadButton::LeftShoulder, Action::SectionPrev),
	(PadButton::RightShoulder, Action::SectionNext),
	(PadButton::LeftTrigger, Action::PageUp),
	(PadButton::RightTrigger, Action::PageDown),
	(PadButton::Select, Action::ToggleView),
	(PadButton::Start, Action::Menu),
];

/// The action of a pad button; the thumb clicks and the Guide button have none.
#[must_use]
pub fn action_for_button(button: PadButton) -> Option<Action> {
	PAD_MAP.iter().find(|(b, _)| *b == button).map(|(_, a)| *a)
}

/// The key a keyboard user would press for `action` (D-1). `Menu` has no key in the desktop
/// layout: it opens the menu of the full-screen mode of EPIC-008 delivery 2.
#[must_use]
pub fn synthetic_key(action: Action) -> Option<KeyStroke> {
	Some(match action {
		Action::Up => KeyStroke::plain(Key::Up),
		Action::Down => KeyStroke::plain(Key::Down),
		Action::Left => KeyStroke::plain(Key::Left),
		Action::Right => KeyStroke::plain(Key::Right),
		Action::Accept => KeyStroke::plain(Key::Enter),
		Action::Back => KeyStroke::plain(Key::Escape),
		Action::SectionPrev => KeyStroke::ctrl_shift(Key::Tab),
		Action::SectionNext => KeyStroke::ctrl(Key::Tab),
		Action::RegionNext => KeyStroke::plain(Key::F6),
		Action::PageUp => KeyStroke::plain(Key::PageUp),
		Action::PageDown => KeyStroke::plain(Key::PageDown),
		Action::Search => KeyStroke::plain(Key::Char('/')),
		Action::Build => KeyStroke::plain(Key::F5),
		Action::ToggleView => KeyStroke::plain(Key::Char('g')),
		Action::Run => KeyStroke::ctrl(Key::Enter),
		Action::Menu => return None,
	})
}
