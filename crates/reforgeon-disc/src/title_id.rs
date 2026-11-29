//! Console and title identity (SDD-000 section 2.4): which console a disc is for, and the pair
//! that names one title of that console.
//!
//! A PS2 identifier is a [`GameId`]. The text form of a [`TitleId`] (SDD-000 Q-1) and the
//! characters and length that other consoles may use (Q-2) are open. What is here is provisional
//! and can change, so nothing may store it, show it or build a path from it yet.

use std::fmt;
use std::str::FromStr;

use crate::ps2::GameId;

/// Longest input echoed back by an error, in characters.
const ECHO_CHARS: usize = 64;
/// Longest accepted console-specific identifier, in bytes.
const MAX_IDENTIFIER: usize = 32;

/// Every registered console, in registration order. A new console is added to SDD-000 first.
const REGISTERED: [ConsoleId; 1] = [ConsoleId::PS2];

fn echo(input: &str) -> String {
	input.chars().take(ECHO_CHARS).collect()
}

/// Error returned when a string is not a registered console.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleIdError {
	input: String,
}

impl ConsoleIdError {
	/// The rejected input, cut to a short length.
	#[must_use]
	pub fn input(&self) -> &str {
		&self.input
	}
}

impl fmt::Display for ConsoleIdError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "not a registered console: {:?}", self.input)
	}
}

impl std::error::Error for ConsoleIdError {}

/// Error returned when a string is not a valid title identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleIdError {
	input: String,
}

impl TitleIdError {
	/// The rejected input, cut to a short length.
	#[must_use]
	pub fn input(&self) -> &str {
		&self.input
	}
}

impl fmt::Display for TitleIdError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "invalid title identifier: {:?}", self.input)
	}
}

impl std::error::Error for TitleIdError {}

/// A registered console: a closed set, serialised as a short lower-case string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConsoleId(&'static str);

impl ConsoleId {
	/// The PS2.
	pub const PS2: Self = Self("ps2");

	/// A console that is not registered, for tests of code that must not depend on the console.
	#[cfg(any(test, feature = "test-support"))]
	pub(crate) const fn unregistered(name: &'static str) -> Self {
		Self(name)
	}

	/// Every registered console, in registration order.
	#[must_use]
	pub fn all() -> &'static [Self] {
		&REGISTERED
	}

	/// The stable string form, for example `ps2`.
	#[must_use]
	pub fn as_str(self) -> &'static str {
		self.0
	}
}

impl fmt::Display for ConsoleId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(self.0)
	}
}

impl FromStr for ConsoleId {
	type Err = ConsoleIdError;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		REGISTERED
			.iter()
			.find(|c| c.0 == s)
			.copied()
			.ok_or_else(|| ConsoleIdError { input: echo(s) })
	}
}

/// A title: a console and the identifier that console gives to the disc.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TitleId {
	console: ConsoleId,
	identifier: String,
}

impl TitleId {
	/// Validates an identifier for `console`.
	///
	/// # Errors
	///
	/// Returns [`TitleIdError`] when the identifier is not a [`GameId`] for the PS2, or not 1 to
	/// 32 characters of `A-Z`, `0-9`, `-` and `_` for another console (provisional, SDD-000 Q-2).
	pub fn new(console: ConsoleId, identifier: &str) -> Result<Self, TitleIdError> {
		let valid = if console == ConsoleId::PS2 {
			GameId::new(identifier).is_ok()
		} else {
			(1..=MAX_IDENTIFIER).contains(&identifier.len())
				&& identifier
					.bytes()
					.all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
		};
		if valid {
			Ok(Self {
				console,
				identifier: identifier.to_owned(),
			})
		} else {
			Err(TitleIdError {
				input: echo(identifier),
			})
		}
	}

	/// The title of a PS2 disc.
	#[must_use]
	pub fn ps2(id: &GameId) -> Self {
		Self {
			console: ConsoleId::PS2,
			identifier: id.as_str().to_owned(),
		}
	}

	/// The console.
	#[must_use]
	pub fn console(&self) -> ConsoleId {
		self.console
	}

	/// The console-specific identifier.
	#[must_use]
	pub fn identifier(&self) -> &str {
		&self.identifier
	}
}

impl fmt::Display for TitleId {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{}:{}", self.console, self.identifier)
	}
}

impl FromStr for TitleId {
	type Err = TitleIdError;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		let bad = || TitleIdError { input: echo(s) };
		let (console, identifier) = s.split_once(':').ok_or_else(bad)?;
		let console = console.parse::<ConsoleId>().map_err(|_| bad())?;
		Self::new(console, identifier).map_err(|_| bad())
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_support::FAKE_CONSOLE;

	fn id(text: &str) -> TitleId {
		text.parse().unwrap()
	}

	#[test]
	fn title_id_console_registry_is_closed_lower_case_and_unique() {
		let all = ConsoleId::all();
		assert!(all.contains(&ConsoleId::PS2));
		for (n, c) in all.iter().enumerate() {
			let s = c.as_str();
			assert!((2..=16).contains(&s.len()), "{s}");
			assert!(
				s.bytes()
					.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()),
				"{s}"
			);
			assert!(s.as_bytes()[0].is_ascii_lowercase(), "{s}");
			assert_eq!(all.iter().filter(|o| o.as_str() == s).count(), 1, "{s}");
			assert_eq!(s.parse::<ConsoleId>().unwrap(), *c, "{n}");
			assert_eq!(c.to_string(), s);
		}
		assert_eq!(ConsoleId::PS2.as_str(), "ps2");
	}

	#[test]
	fn title_id_console_rejects_everything_else() {
		for bad in [
			"",
			"PS2",
			"Ps2",
			" ps2",
			"ps2 ",
			"ps2\n",
			"ps2\0",
			"ps",
			"ps22",
			"psp",
			"ps2:",
			"p\u{455}2",
			"\u{ff50}s2",
			"ps2\u{200b}",
			&"a".repeat(10_000),
		] {
			let e = bad.parse::<ConsoleId>().unwrap_err();
			assert!(e.input().chars().count() <= ECHO_CHARS, "{bad:?}");
			assert!(e.to_string().len() < 400);
		}
	}

	#[test]
	fn title_id_accepts_and_round_trips_valid_titles() {
		for (console, ident) in [
			(ConsoleId::PS2, "TEST-00001"),
			(FAKE_CONSOLE, "A"),
			(FAKE_CONSOLE, "0"),
			(FAKE_CONSOLE, "A_B-9"),
			(FAKE_CONSOLE, &"X".repeat(32)),
		] {
			let t = TitleId::new(console, ident).unwrap();
			assert_eq!(t.console(), console);
			assert_eq!(t.identifier(), ident);
			let text = t.to_string();
			assert_eq!(text, format!("{}:{ident}", console.as_str()));
			assert_eq!(
				text.parse::<TitleId>().ok(),
				(console == ConsoleId::PS2).then_some(t)
			);
		}
		assert_eq!(id("ps2:TEST-00001").identifier(), "TEST-00001");
	}

	#[test]
	fn title_id_rejects_bad_identifiers() {
		for bad in [
			"",
			"test-00001",
			"TEST 00001",
			"TEST.00001",
			"TEST/00001",
			"TEST\\00001",
			"TEST:00001",
			"TEST\0",
			"TEST\n",
			"\u{c0}EST-00001",
			"TEST-\u{661}",
			" TEST-00001",
			"TEST-00001 ",
			"..",
			".",
			&"X".repeat(33),
			&"X".repeat(100_000),
		] {
			for console in [ConsoleId::PS2, FAKE_CONSOLE] {
				let e = TitleId::new(console, bad).unwrap_err();
				assert!(e.input().chars().count() <= ECHO_CHARS, "{bad:?}");
				assert!(e.to_string().len() < 400);
			}
		}
	}

	#[test]
	fn title_id_of_ps2_is_always_a_game_id() {
		for bad in [
			"A",
			"0",
			"A_B-9",
			"TEST_00001",
			"TEST-0001",
			"TEST-000001",
			"TES1-00001",
			"TEST-0000A",
			&"X".repeat(32),
		] {
			assert!(GameId::new(bad).is_err(), "{bad:?}");
			assert!(TitleId::new(FAKE_CONSOLE, bad).is_ok(), "{bad:?}");
			assert!(TitleId::new(ConsoleId::PS2, bad).is_err(), "{bad:?}");
			assert!(format!("ps2:{bad}").parse::<TitleId>().is_err(), "{bad:?}");
		}
	}

	#[test]
	fn title_id_rejects_bad_text_forms() {
		for bad in [
			"",
			":",
			"ps2",
			"ps2:",
			":TEST-00001",
			"ps2::TEST-00001",
			"ps2:TEST:00001",
			"PS2:TEST-00001",
			"psp:TEST-00001",
			"ps2 :TEST-00001",
			"ps2: TEST-00001",
			" ps2:TEST-00001",
			"ps2:TEST-00001\n",
			"ps2/TEST-00001",
			"TEST-00001",
		] {
			assert!(bad.parse::<TitleId>().is_err(), "{bad:?}");
		}
	}

	#[test]
	fn title_id_ps2_title_of_a_game_id() {
		for text in ["TEST-00001", "ABCD-12345", "ZZZZ-99999"] {
			let game: GameId = text.parse().unwrap();
			let t = TitleId::ps2(&game);
			assert_eq!(t.console(), ConsoleId::PS2);
			assert_eq!(t.identifier(), text);
			assert_eq!(t, TitleId::new(ConsoleId::PS2, text).unwrap());
			assert_eq!(t.to_string(), format!("ps2:{text}"));
		}
	}

	#[test]
	fn title_id_orders_by_console_then_identifier() {
		let a = TitleId::new(ConsoleId::PS2, "TEST-00001").unwrap();
		let b = TitleId::new(ConsoleId::PS2, "TEST-00002").unwrap();
		assert!(a < b);
		let set: std::collections::HashSet<_> = [a.clone(), b, a].into_iter().collect();
		assert_eq!(set.len(), 2);
	}
}
