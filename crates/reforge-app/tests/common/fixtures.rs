//! Synthetic library data: made-up serials and titles only.

#![allow(clippy::expect_used, reason = "test helpers fail loudly by design")]

/// A library entry with synthetic values.
pub fn entry(
	serial: &str,
	title: Option<&str>,
	state: &str,
	level: u8,
) -> reforgeon_core::LibraryEntry {
	reforgeon_core::LibraryEntry {
		game_id: serial.to_owned(),
		title: title.map(str::to_owned),
		image_path: format!("/home/u/games/{serial}.iso"),
		image_sha256: "0".repeat(64),
		image_format: "iso".to_owned(),
		added_at: "2026-11-01T10:00:00Z".to_owned(),
		state: state.parse().expect("state"),
		base_state: None,
		last_error: None,
		latest_build_id: None,
		compat_level: reforgeon_core::CompatLevel::new(level).expect("level"),
		last_played_at: None,
		extra: reforgeon_core::Extra::new(),
	}
}
