//! Sanitising, the log ring and elapsed time (EPIC-008 TASK-216, section 10).

#![allow(dead_code, reason = "shared helpers")]

mod common;

use reforgeon_app::view::text::{
	LogRing, MAX_LOG_LINE, MAX_LOG_LINES, MAX_TITLE, elapsed, monogram, sanitize,
};

#[test]
fn control_and_direction_characters_are_removed() {
	assert_eq!(sanitize("a\u{0}b\u{7}c", 50), "abc");
	assert_eq!(
		sanitize("line one\nline two\tend", 50),
		"line one line two end"
	);
	assert_eq!(sanitize("evil\u{202E}txt.exe", 50), "eviltxt.exe");
	assert_eq!(sanitize("\u{2066}x\u{2069}\u{200F}\u{FEFF}", 50), "x");
	assert_eq!(sanitize("<b>not markup</b>", 50), "<b>not markup</b>");
}

#[test]
fn long_text_is_cut_with_an_ellipsis() {
	let long = "x".repeat(MAX_TITLE + 40);
	let cut = sanitize(&long, MAX_TITLE);
	assert_eq!(cut.chars().count(), MAX_TITLE);
	assert!(cut.ends_with('\u{2026}'));
	assert_eq!(sanitize("short", MAX_TITLE), "short");
	assert_eq!(
		sanitize(&"y".repeat(MAX_TITLE), MAX_TITLE).chars().count(),
		MAX_TITLE
	);
}

#[test]
fn the_log_ring_keeps_the_last_500_lines_of_512_characters() {
	let mut ring = LogRing::default();
	for i in 0..(MAX_LOG_LINES + 25) {
		ring.push(0, &format!("line {i}"));
	}
	assert_eq!(ring.len(), MAX_LOG_LINES);
	assert_eq!(ring.dropped(), 25);
	assert_eq!(ring.iter().next().map(|l| l.1), Some("line 25"));
	ring.push(2, &"z".repeat(MAX_LOG_LINE * 2));
	let last = ring.iter().last().expect("last");
	assert_eq!(last.0, 2);
	assert_eq!(last.1.chars().count(), MAX_LOG_LINE);
	ring.push(0, "a\u{1b}[31mred");
	assert!(ring.to_text().ends_with("a[31mred\n"));
}

#[test]
fn elapsed_time_is_formatted_as_clock_text() {
	assert_eq!(elapsed(0), "0:00");
	assert_eq!(elapsed(7_400), "0:07");
	assert_eq!(elapsed(125_000), "2:05");
	assert_eq!(elapsed(3_725_000), "1:02:05");
}

#[test]
fn monograms_come_from_the_title_or_the_serial() {
	assert_eq!(monogram("Sample Game One", "SLUS-00000"), "SG");
	assert_eq!(monogram("single", "X"), "S");
	assert_eq!(monogram("", "SLUS-00000"), "SL");
	assert_eq!(monogram("\u{2026}", "AB-1"), "AB");
}
