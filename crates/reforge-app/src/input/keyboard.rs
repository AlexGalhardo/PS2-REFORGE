//! The keyboard map (EPIC-013 D-1, section 6.2): the shortcuts of EPIC-008 and its closed
//! decisions Q-9 and D-18 (F6 cycles regions, Ctrl+Enter runs), as one table.

use super::action::{Action, Key, KeyStroke};

/// Every keyboard shortcut that is an [`Action`], with the stroke that triggers it. A second
/// entry for an action is an alternative (Space for Accept, Ctrl+F for Search).
pub const KEY_MAP: [(KeyStroke, Action); 18] = [
	(KeyStroke::plain(Key::Up), Action::Up),
	(KeyStroke::plain(Key::Down), Action::Down),
	(KeyStroke::plain(Key::Left), Action::Left),
	(KeyStroke::plain(Key::Right), Action::Right),
	(KeyStroke::plain(Key::Enter), Action::Accept),
	(KeyStroke::plain(Key::Space), Action::Accept),
	(KeyStroke::ctrl(Key::Enter), Action::Run),
	(KeyStroke::plain(Key::Escape), Action::Back),
	(KeyStroke::ctrl(Key::Tab), Action::SectionNext),
	(KeyStroke::ctrl_shift(Key::Tab), Action::SectionPrev),
	(KeyStroke::ctrl(Key::Backtab), Action::SectionPrev),
	(KeyStroke::plain(Key::F6), Action::RegionNext),
	(KeyStroke::plain(Key::PageUp), Action::PageUp),
	(KeyStroke::plain(Key::PageDown), Action::PageDown),
	(KeyStroke::plain(Key::Char('/')), Action::Search),
	(KeyStroke::ctrl(Key::Char('f')), Action::Search),
	(KeyStroke::plain(Key::Char('g')), Action::ToggleView),
	(KeyStroke::plain(Key::F5), Action::Build),
];

/// The action a key stroke produces, or `None` for a key the launcher does not use.
#[must_use]
pub fn action_for_key(stroke: KeyStroke) -> Option<Action> {
	KEY_MAP.iter().find(|(s, _)| *s == stroke).map(|(_, a)| *a)
}

/// Ctrl+1 to Ctrl+4 jump to a section (0 Library, 1 Jobs, 2 Engine, 3 Settings).
#[must_use]
pub fn section_for_key(stroke: KeyStroke) -> Option<usize> {
	match stroke {
		KeyStroke {
			key: Key::Char(c @ '1'..='4'),
			ctrl: true,
			shift: false,
		} => usize::try_from(u32::from(c) - u32::from('1')).ok(),
		_ => None,
	}
}
