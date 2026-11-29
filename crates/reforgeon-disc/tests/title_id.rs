//! Properties of `ConsoleId` and `TitleId`: round trips, and no input panics or is accepted by
//! accident.

use proptest::prelude::*;
use reforgeon_disc::test_support::FAKE_CONSOLE;
use reforgeon_disc::{ConsoleId, GameId, TitleId};

fn model_is_valid_identifier(s: &str) -> bool {
	(1..=32).contains(&s.len())
		&& s.bytes()
			.all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(512))]

	#[test]
	fn title_id_general_identifiers_are_kept(ident in "[A-Z0-9_-]{1,32}") {
		let console = FAKE_CONSOLE;
		let t = TitleId::new(console, &ident).unwrap();
		prop_assert_eq!(t.console(), console);
		prop_assert_eq!(t.identifier(), ident.as_str());
		prop_assert_eq!(t.to_string().len(), console.as_str().len() + 1 + ident.len());
	}

	#[test]
	fn title_id_identifier_acceptance_matches_the_model(s in "\\PC{0,40}") {
		prop_assert_eq!(TitleId::new(FAKE_CONSOLE, &s).is_ok(), model_is_valid_identifier(&s));
	}

	#[test]
	fn title_id_of_ps2_accepts_exactly_the_game_ids(
		s in prop_oneof!["[A-Z]{4}-[0-9]{5}", "[A-Z]{3,5}[-_][0-9]{4,6}", "[A-Z0-9_-]{1,32}", "\\PC{0,40}"],
	) {
		let is_game_id = GameId::new(&s).is_ok();
		prop_assert_eq!(TitleId::new(ConsoleId::PS2, &s).is_ok(), is_game_id);
		prop_assert_eq!(format!("ps2:{s}").parse::<TitleId>().is_ok(), is_game_id);
	}

	#[test]
	fn title_id_arbitrary_text_never_panics_and_errors_stay_short(s in "\\PC{0,300}") {
		if let Err(e) = s.parse::<TitleId>() {
			prop_assert!(e.input().chars().count() <= 64);
			prop_assert!(e.to_string().len() < 400);
		}
		if let Err(e) = s.parse::<ConsoleId>() {
			prop_assert!(e.input().chars().count() <= 64);
		}
	}

	#[test]
	fn title_id_arbitrary_bytes_as_text_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
		let s = String::from_utf8_lossy(&bytes);
		let _ = s.parse::<TitleId>();
		let _ = s.parse::<ConsoleId>();
	}

	#[test]
	fn title_id_text_form_accepts_only_the_exact_shape(
		console in prop_oneof!["ps2", "[a-z0-9]{0,6}"],
		ident in prop_oneof!["[A-Z]{4}-[0-9]{5}", "\\PC{0,12}"],
	) {
		let text = format!("{console}:{ident}");
		let accepted = text.parse::<TitleId>().is_ok();
		let expected = console == "ps2" && GameId::new(&ident).is_ok();
		prop_assert_eq!(accepted, expected);
	}

	#[test]
	fn title_id_ps2_titles_of_valid_game_ids_parse_back(prefix in "[A-Z]{4}", digits in "[0-9]{5}") {
		let game: GameId = format!("{prefix}-{digits}").parse().unwrap();
		let t = TitleId::ps2(&game);
		prop_assert_eq!(t.to_string().parse::<TitleId>().unwrap(), t);
	}
}
