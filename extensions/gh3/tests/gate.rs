//! The gate and the error table (TASK-412).

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use reforgeon_core::{CompatLevel, GameId};
use reforgeon_gh3::gate::{MAX_REPORT_BYTES, check, gate, latest_level};
use reforgeon_gh3::{Gate, GhCode, LevelUnavailable};
use support::{
	entry, game, layout, link_made_or_skip, report_json, symlink_file, write_library, write_report,
};

const OLD: &str = "bld-20260101T000000Z-aaaaaaaa";
const LATEST: &str = "bld-20260102T000000Z-bbbbbbbb";
const NEWEST_FILE: &str = "bld-20260103T000000Z-cccccccc";

fn level(n: u8) -> CompatLevel {
	CompatLevel::new(n).expect("level")
}

#[test]
fn supported_game_is_blocked_below_c6_and_offered_from_c6() {
	for n in [0, 2, 3, 5] {
		assert_eq!(
			gate(&game(), Some(level(n))),
			Gate::Blocked {
				level: Some(level(n))
			},
			"C{n}"
		);
	}
	for n in [6, 7, 9] {
		assert_eq!(gate(&game(), Some(level(n))), Gate::Offered, "C{n}");
	}
	assert_eq!(gate(&game(), None), Gate::Blocked { level: None });
}

#[test]
fn other_serials_are_unsupported_at_any_level() {
	let other = GameId::new("SLUS-20000").expect("id");
	for n in 0..=9 {
		assert_eq!(gate(&other, Some(level(n))), Gate::Unsupported);
	}
	assert_eq!(gate(&other, None), Gate::Unsupported);
}

#[test]
fn only_the_report_of_the_latest_build_counts() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	write_library(&layout, vec![entry(support::GAME, Some(LATEST))]);
	write_report(
		&layout,
		&g,
		OLD,
		report_json(support::GAME, OLD, "C6").as_bytes(),
	);
	write_report(
		&layout,
		&g,
		LATEST,
		report_json(support::GAME, LATEST, "C3").as_bytes(),
	);
	write_report(
		&layout,
		&g,
		NEWEST_FILE,
		report_json(support::GAME, NEWEST_FILE, "C9").as_bytes(),
	);
	assert_eq!(
		latest_level(&layout, &g),
		Ok(CompatLevel::new(3).expect("level"))
	);
	let report = check(&layout, &g);
	assert_eq!(
		report.gate,
		Gate::Blocked {
			level: Some(level(3))
		}
	);
	assert!(report.describe().contains("C3"), "{}", report.describe());
	let err = report.require_offered().expect_err("blocked");
	assert_eq!(err.code, GhCode::Blocked);
}

#[test]
fn a_c6_report_of_the_latest_build_offers_the_extension() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	write_library(&layout, vec![entry(support::GAME, Some(LATEST))]);
	write_report(
		&layout,
		&g,
		LATEST,
		report_json(support::GAME, LATEST, "C6").as_bytes(),
	);
	let report = check(&layout, &g);
	assert_eq!(report.gate, Gate::Offered);
	assert!(report.require_offered().is_ok());
}

#[test]
fn unsupported_game_does_not_touch_the_data_directory() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let other = GameId::new("SLUS-20000").expect("id");
	let report = check(&layout, &other);
	assert_eq!(report.gate, Gate::Unsupported);
	assert_eq!(report.unavailable, None);
	let err = report.require_offered().expect_err("unsupported");
	assert_eq!(err.code, GhCode::UnsupportedGame);
}

fn blocked_with(layout: &reforgeon_core::DataDirLayout) -> LevelUnavailable {
	let report = check(layout, &game());
	assert_eq!(report.gate, Gate::Blocked { level: None });
	assert_eq!(
		report.require_offered().expect_err("blocked").code,
		GhCode::Blocked
	);
	report.unavailable.expect("a reason")
}

#[test]
fn game_absent_from_the_library_is_blocked() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	assert_eq!(blocked_with(&layout), LevelUnavailable::NoLibraryEntry);
	write_library(&layout, vec![entry("SLUS-20000", Some(LATEST))]);
	assert_eq!(blocked_with(&layout), LevelUnavailable::NoLibraryEntry);
}

#[test]
fn no_latest_build_and_no_report_are_blocked() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	write_library(&layout, vec![entry(support::GAME, None)]);
	assert_eq!(blocked_with(&layout), LevelUnavailable::NoLatestBuild);
	write_library(&layout, vec![entry(support::GAME, Some(LATEST))]);
	assert_eq!(blocked_with(&layout), LevelUnavailable::NoReport);
	// A report of another build never stands in.
	write_report(
		&layout,
		&game(),
		OLD,
		report_json(support::GAME, OLD, "C9").as_bytes(),
	);
	assert_eq!(blocked_with(&layout), LevelUnavailable::NoReport);
}

#[test]
fn a_build_id_that_is_not_a_build_id_is_blocked() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	for bad in ["../../x", "01JXXXXXXXXXXXXXXXXXXXXXXX", "bld-nope"] {
		write_library(&layout, vec![entry(support::GAME, Some(bad))]);
		assert_eq!(blocked_with(&layout), LevelUnavailable::BadBuildId, "{bad}");
	}
}

#[test]
fn oversized_malformed_and_mismatched_reports_are_blocked() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	write_library(&layout, vec![entry(support::GAME, Some(LATEST))]);

	let mut big = report_json(support::GAME, LATEST, "C9").into_bytes();
	big.resize(usize::try_from(MAX_REPORT_BYTES).expect("cap") + 1, b' ');
	write_report(&layout, &g, LATEST, &big);
	assert_eq!(blocked_with(&layout), LevelUnavailable::ReportTooLarge);

	// Exactly at the cap is read.
	big.truncate(usize::try_from(MAX_REPORT_BYTES).expect("cap"));
	write_report(&layout, &g, LATEST, &big);
	assert_eq!(check(&layout, &g).gate, Gate::Offered);

	for (body, why) in [
		(&b"not json"[..], LevelUnavailable::ReportMalformed),
		(&b"{}"[..], LevelUnavailable::ReportMalformed),
		(
			report_json(support::GAME, LATEST, "C10").as_bytes(),
			LevelUnavailable::ReportMalformed,
		),
		(
			report_json(support::GAME, LATEST, "6").as_bytes(),
			LevelUnavailable::ReportMalformed,
		),
		(
			report_json(support::GAME, OLD, "C9").as_bytes(),
			LevelUnavailable::ReportMismatch,
		),
		(
			report_json("SLUS-20000", LATEST, "C9").as_bytes(),
			LevelUnavailable::ReportMismatch,
		),
	] {
		write_report(&layout, &g, LATEST, body);
		assert_eq!(blocked_with(&layout), why);
	}
}

#[test]
fn a_report_that_is_a_link_or_a_directory_is_blocked() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	write_library(&layout, vec![entry(support::GAME, Some(LATEST))]);
	let reports = layout.reports_dir(&g);
	fs::create_dir_all(&reports).expect("dir");

	let real = reports.join(format!("{OLD}.json"));
	fs::write(&real, report_json(support::GAME, LATEST, "C9")).expect("write");
	let link: PathBuf = reports.join(format!("{LATEST}.json"));
	if link_made_or_skip(symlink_file(&real, &link)) {
		assert_eq!(blocked_with(&layout), LevelUnavailable::ReportIsLink);
		fs::remove_file(&link).expect("remove link");
	}

	fs::create_dir(&link).expect("dir in place of report");
	assert_eq!(blocked_with(&layout), LevelUnavailable::ReportNotRegular);
}

fn symlink_dir(target: &Path, link: &Path) -> Result<(), String> {
	#[cfg(windows)]
	let result = std::os::windows::fs::symlink_dir(target, link);
	#[cfg(unix)]
	let result = std::os::unix::fs::symlink(target, link);
	result.map_err(|e| e.to_string())
}

#[test]
fn a_reports_directory_that_is_a_link_is_blocked() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	write_library(&layout, vec![entry(support::GAME, Some(LATEST))]);
	let outside = tempfile::tempdir().expect("outside");
	fs::write(
		outside.path().join(format!("{LATEST}.json")),
		report_json(support::GAME, LATEST, "C9"),
	)
	.expect("write");

	let reports = layout.reports_dir(&game());
	fs::create_dir_all(reports.parent().expect("parent")).expect("dir");
	if link_made_or_skip(symlink_dir(outside.path(), &reports)) {
		assert_eq!(blocked_with(&layout), LevelUnavailable::UnsafeReportPath);
	}
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(64))]

	#[test]
	fn arbitrary_report_bytes_never_panic(body in proptest::collection::vec(any::<u8>(), 0..2048)) {
		let dir = tempfile::tempdir().expect("tempdir");
		let layout = layout(dir.path());
		write_library(&layout, vec![entry(support::GAME, Some(LATEST))]);
		write_report(&layout, &game(), LATEST, &body);
		let _ = check(&layout, &game());
	}
}

#[test]
fn codes_and_exit_codes_follow_the_registry() {
	let texts: Vec<&str> = GhCode::ALL.iter().map(|c| c.as_str()).collect();
	assert_eq!(
		texts,
		[
			"RF-GH-001",
			"RF-GH-002",
			"RF-GH-003",
			"RF-GH-004",
			"RF-GH-005",
			"RF-GH-006",
			"RF-GH-007"
		]
	);
	for code in GhCode::ALL {
		let expected = if code == GhCode::InvalidValue { 2 } else { 1 };
		assert_eq!(code.exit_code(), expected, "{code}");
		assert!(!code.message().is_empty() && !code.hint().is_empty());
	}
}

fn repo_file(relative: &str) -> String {
	let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("..")
		.join("..")
		.join(relative);
	fs::read_to_string(path).expect("read document")
}

fn gh_codes_in(text: &str) -> Vec<String> {
	let mut codes = Vec::new();
	let mut rest = text;
	while let Some(at) = rest.find("RF-GH-") {
		let tail = &rest[at..];
		let code: String = tail.chars().take(9).collect();
		if code.len() == 9
			&& code[6..].chars().all(|c| c.is_ascii_digit())
			&& !codes.contains(&code)
		{
			codes.push(code);
		}
		rest = &tail[6..];
	}
	codes
}

#[test]
fn codes_match_the_plan_registry_line() {
	let plan = repo_file("docs/plans/020-gh3-extension.md");
	let line = plan
		.lines()
		.find(|l| l.starts_with("A song id is"))
		.expect("the registry line of section 6.4");
	let mut documented = gh_codes_in(line);
	documented.sort();
	let ours: Vec<String> = GhCode::ALL.iter().map(|c| c.as_str().to_owned()).collect();
	assert_eq!(documented, ours);
}

/// The plan still announces SDD-000 section 8.4 as the home of the codes.
fn plan_announces_section_8_4() -> bool {
	repo_file("docs/plans/020-gh3-extension.md").contains("a new section 8.4")
}

#[test]
fn codes_match_sdd_section_8_4_or_the_plan_registry_until_it_lands() {
	let sdd = repo_file("docs/sdds/000-shared-definitions.md");
	let ours: Vec<String> = GhCode::ALL.iter().map(|c| c.as_str().to_owned()).collect();
	let Some(start) = sdd.find("### 8.4") else {
		// Section 8.4 is an orchestrator addition (plan 6.6). Until it exists the plan's
		// registry line is the only source, so the comparison must not pass by omission:
		// the plan has to still announce 8.4, and its line has to match the code table.
		assert!(
			plan_announces_section_8_4(),
			"SDD-000 has no section 8.4 and the plan no longer announces it: the codes have no registry"
		);
		let plan = repo_file("docs/plans/020-gh3-extension.md");
		let line = plan
			.lines()
			.find(|l| l.starts_with("A song id is"))
			.expect("the registry line of section 6.4");
		let mut documented = gh_codes_in(line);
		documented.sort();
		assert_eq!(documented, ours);
		return;
	};
	let section: String = sdd[start..]
		.lines()
		.enumerate()
		.take_while(|(i, l)| *i == 0 || (!l.starts_with("## ") && !l.starts_with("### ")))
		.map(|(_, l)| l)
		.collect::<Vec<_>>()
		.join("\n");
	let mut documented = gh_codes_in(&section);
	documented.sort();
	assert_eq!(
		documented, ours,
		"SDD-000 section 8.4 and the code table differ"
	);
}

#[test]
fn levels_that_are_not_exactly_a_level_name_never_offer_the_extension() {
	let dir = tempfile::tempdir().expect("tempdir");
	let layout = layout(dir.path());
	let g = game();
	write_library(&layout, vec![entry(support::GAME, Some(LATEST))]);
	for bad in [
		" C6", "C6 ", "C6\n", "C 6", "C06", "C+6", "", "C", "C6C7", "C\u{661}", "C16", "C-6",
	] {
		write_report(
			&layout,
			&g,
			LATEST,
			report_json(support::GAME, LATEST, bad).as_bytes(),
		);
		let report = check(&layout, &g);
		assert!(
			matches!(report.gate, Gate::Blocked { .. }),
			"{bad:?} gave {:?}",
			report.gate
		);
	}
	for body in [
		r#"{"game_id":"SLUS-21672","build_id":"bld-20260102T000000Z-bbbbbbbb","level":6}"#,
		r#"{"game_id":"SLUS-21672","build_id":"bld-20260102T000000Z-bbbbbbbb","level":null}"#,
		r#"{"game_id":"SLUS-21672","build_id":"bld-20260102T000000Z-bbbbbbbb","level":{"C":6}}"#,
		r#"[{"game_id":"SLUS-21672"}]"#,
	] {
		write_report(&layout, &g, LATEST, body.as_bytes());
		assert_eq!(
			blocked_with(&layout),
			LevelUnavailable::ReportMalformed,
			"{body}"
		);
	}
}
