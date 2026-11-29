//! Sends an action to the window as the key events a keyboard would produce (EPIC-013 D-1,
//! D-2). The only Slint-dependent part of the action layer.

use slint::SharedString;
use slint::platform::{Key as SlintKey, WindowEvent};

use super::action::{Action, Key, KeyStroke, synthetic_key};

fn text_of(key: Key, shift: bool) -> SharedString {
	let named = match key {
		Key::Up => SlintKey::UpArrow,
		Key::Down => SlintKey::DownArrow,
		Key::Left => SlintKey::LeftArrow,
		Key::Right => SlintKey::RightArrow,
		Key::Enter => SlintKey::Return,
		Key::Escape => SlintKey::Escape,
		// A keyboard reports Shift+Tab as its own key.
		Key::Tab if shift => SlintKey::Backtab,
		Key::Tab => SlintKey::Tab,
		Key::Backtab => SlintKey::Backtab,
		Key::PageUp => SlintKey::PageUp,
		Key::PageDown => SlintKey::PageDown,
		Key::F5 => SlintKey::F5,
		Key::F6 => SlintKey::F6,
		Key::Space => return SharedString::from(" "),
		Key::Char(c) => return SharedString::from(c.to_string()),
	};
	named.into()
}

/// Presses and releases `stroke`, holding its modifiers around it.
pub fn dispatch_stroke(window: &slint::Window, stroke: KeyStroke) {
	let press = |text: SharedString| window.dispatch_event(WindowEvent::KeyPressed { text });
	let release = |text: SharedString| window.dispatch_event(WindowEvent::KeyReleased { text });
	let control: SharedString = SlintKey::Control.into();
	let shift: SharedString = SlintKey::Shift.into();
	if stroke.ctrl {
		press(control.clone());
	}
	if stroke.shift {
		press(shift.clone());
	}
	let key = text_of(stroke.key, stroke.shift);
	press(key.clone());
	release(key);
	if stroke.shift {
		release(shift);
	}
	if stroke.ctrl {
		release(control);
	}
}

/// Sends the key of `action`; false when the action has no key (`Menu`).
pub fn dispatch_action(window: &slint::Window, action: Action) -> bool {
	synthetic_key(action).is_some_and(|stroke| {
		dispatch_stroke(window, stroke);
		true
	})
}
