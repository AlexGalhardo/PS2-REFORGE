//! From an evaluated level to the game-state event of SDD-000 section 3.2.
//!
//! The transitions themselves stay in [`crate::next_state`]; this module only chooses the
//! event, and validates it with that table so that an impossible change is refused with
//! `RF-LIB-006` instead of being invented.

#![cfg_attr(
	not(test),
	expect(dead_code, reason = "used by Core::report in TASK-098")
)]

use crate::compat::CompatLevel;
use crate::error::CoreError;
use crate::state::{GameEvent, GameState, next_state};

/// The state a level maps to: C3 to `built`, C4 and C5 to `experimental`, C6 and above to
/// `playable`. Lower levels say nothing about the state.
#[must_use]
pub(crate) fn state_for_level(level: CompatLevel) -> Option<GameState> {
	match level.number() {
		..=2 => None,
		3 => Some(GameState::Built),
		4 | 5 => Some(GameState::Experimental),
		_ => Some(GameState::Playable),
	}
}

/// The event a report applies to a game stored as `current`, or `None` when the state stays.
///
/// `unsupported` comes only from an explicit evidence record; a failed build never gives it
/// (SDD-000 section 3.2, rule 4).
///
/// # Errors
/// `RF-LIB-006` when the change the report implies is not in the transition table.
pub(crate) fn plan_transition(
	current: GameState,
	level: CompatLevel,
	unsupported: bool,
) -> Result<Option<GameEvent>, CoreError> {
	if unsupported {
		if current == GameState::Unsupported {
			return Ok(None);
		}
		next_state(current, GameEvent::ReportUnsupported)?;
		return Ok(Some(GameEvent::ReportUnsupported));
	}
	let target = state_for_level(level);
	if target == Some(current) {
		return Ok(None);
	}
	// A game only drops out of `playable` through a report; every other state keeps what it
	// has when the level says nothing more than "built".
	let stays = match current {
		GameState::Playable => false,
		GameState::Experimental => matches!(target, None | Some(GameState::Built)),
		_ => target.is_none(),
	};
	if stays {
		return Ok(None);
	}
	let event = GameEvent::ReportLevel(level);
	next_state(current, event)?;
	Ok(Some(event))
}

#[cfg(test)]
mod tests {
	use super::super::cumulative::level;
	use super::*;
	use crate::error::HasErrorCode;

	#[test]
	fn levels_map_to_states() {
		assert_eq!(state_for_level(level(2)), None);
		assert_eq!(state_for_level(level(3)), Some(GameState::Built));
		assert_eq!(state_for_level(level(4)), Some(GameState::Experimental));
		assert_eq!(state_for_level(level(5)), Some(GameState::Experimental));
		for n in 6..=9 {
			assert_eq!(state_for_level(level(n)), Some(GameState::Playable));
		}
	}

	fn applied(from: GameState, n: u8) -> GameState {
		match plan_transition(from, level(n), false).expect("plan") {
			Some(event) => next_state(from, event).expect("valid event"),
			None => from,
		}
	}

	#[test]
	fn a_built_game_moves_with_its_level() {
		assert_eq!(applied(GameState::Built, 3), GameState::Built);
		assert_eq!(applied(GameState::Built, 4), GameState::Experimental);
		assert_eq!(applied(GameState::Built, 5), GameState::Experimental);
		assert_eq!(applied(GameState::Built, 6), GameState::Playable);
	}

	#[test]
	fn a_drop_below_c6_gives_experimental() {
		for n in [3, 4, 5] {
			assert_eq!(applied(GameState::Playable, n), GameState::Experimental);
		}
		assert_eq!(applied(GameState::Playable, 7), GameState::Playable);
		assert_eq!(applied(GameState::Experimental, 4), GameState::Experimental);
		assert_eq!(applied(GameState::Experimental, 3), GameState::Experimental);
	}

	#[test]
	fn a_failed_build_alone_never_gives_unsupported() {
		for n in 0..=2 {
			let event = plan_transition(GameState::BuildFailed, level(n), false).expect("plan");
			assert_eq!(event, None);
		}
		assert_eq!(applied(GameState::Imported, 2), GameState::Imported);
	}

	#[test]
	fn unsupported_comes_only_from_the_explicit_flag() {
		assert_eq!(
			plan_transition(GameState::Built, level(3), true).expect("plan"),
			Some(GameEvent::ReportUnsupported)
		);
		assert_eq!(
			plan_transition(GameState::Experimental, level(4), true).expect("plan"),
			Some(GameEvent::ReportUnsupported)
		);
		assert_eq!(
			plan_transition(GameState::Unsupported, level(3), true).expect("plan"),
			None
		);
		for from in [
			GameState::Playable,
			GameState::BuildFailed,
			GameState::Imported,
		] {
			let err = plan_transition(from, level(3), true).expect_err("not in the table");
			assert_eq!(err.code(), Some("RF-LIB-006"));
		}
	}

	#[test]
	fn changes_outside_the_table_are_rejected_with_rf_lib_006() {
		for (from, n) in [
			(GameState::Experimental, 6),
			(GameState::Imported, 4),
			(GameState::BuildFailed, 6),
			(GameState::Unsupported, 4),
		] {
			let err = plan_transition(from, level(n), false).expect_err("rejected");
			assert_eq!(err.code(), Some("RF-LIB-006"), "{from} C{n}");
		}
	}
}
