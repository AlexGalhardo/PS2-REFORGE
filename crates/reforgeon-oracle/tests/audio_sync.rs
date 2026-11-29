//! `audio_sync::measure` (epic 015 `TASK-275`, decision D-12): latency as the
//! median of the pair differences, drift as the least-squares slope of the
//! difference against reference time, and every refusal of the plan.
//! All series are made up in this file.

#![expect(
	clippy::expect_used,
	reason = "test helpers outside #[test] functions fail the test by panicking"
)]

use proptest::prelude::*;
use reforgeon_oracle::OracleError;
use reforgeon_oracle::audio_sync::{AudioSync, MAX_ONSETS, MIN_PAIRS, measure};

/// Onsets every 500 ms, `count` of them.
fn series(count: usize) -> Vec<f64> {
	(0..count)
		.map(|i| 500.0 * f64::from(u32::try_from(i).expect("small count")))
		.collect()
}

fn ok(reference: &[f64], project: &[f64]) -> AudioSync {
	measure(reference, project).expect("a valid measurement")
}

fn err(reference: &[f64], project: &[f64]) -> OracleError {
	measure(reference, project).expect_err("a refused measurement")
}

#[test]
fn a_constant_offset_of_12_ms_is_latency_12_and_no_drift() {
	let reference = series(40);
	let project: Vec<f64> = reference.iter().map(|t| t + 12.0).collect();
	let m = ok(&reference, &project);
	assert!((m.latency_ms - 12.0).abs() < 0.001, "{m:?}");
	assert!(m.drift_ms_per_minute.abs() < 0.001, "{m:?}");
	assert_eq!(m.pairs, 40);
}

#[test]
fn a_series_stretched_by_a_tenth_of_a_percent_drifts_60_ms_per_minute() {
	let reference = series(240);
	let project: Vec<f64> = reference.iter().map(|t| t * 1.001).collect();
	let m = ok(&reference, &project);
	assert!(
		(m.drift_ms_per_minute - 60.0).abs() < 60.0 * 0.005,
		"drift {} is not within 0.5 percent of 60",
		m.drift_ms_per_minute
	);
	assert_eq!(m.pairs, 240);
}

#[test]
fn latency_is_the_median_so_one_wild_pair_does_not_move_it() {
	let reference = series(41);
	let mut project: Vec<f64> = reference.iter().map(|t| t + 7.0).collect();
	if let Some(last) = project.last_mut() {
		*last += 400.0;
	}
	let m = ok(&reference, &project);
	assert!((m.latency_ms - 7.0).abs() < 0.001, "{m:?}");
}

#[test]
fn an_even_number_of_pairs_takes_the_mean_of_the_two_middle_differences() {
	let reference = series(20);
	let project: Vec<f64> = reference
		.iter()
		.enumerate()
		.map(|(i, t)| t + if i < 10 { 4.0 } else { 6.0 })
		.collect();
	let m = ok(&reference, &project);
	assert!((m.latency_ms - 5.0).abs() < 0.001, "{m:?}");
}

#[test]
fn the_edges_of_the_pair_count() {
	assert_eq!(MIN_PAIRS, 20);
	let nineteen = series(19);
	assert_eq!(err(&nineteen, &nineteen).kind(), "setup");
	let twenty = series(20);
	assert_eq!(ok(&twenty, &twenty).pairs, 20);
	assert_eq!(err(&[], &[]).kind(), "setup");
}

#[test]
fn an_unsorted_series_is_refused_on_either_side() {
	let good = series(30);
	let mut bad = good.clone();
	bad.swap(10, 11);
	assert_eq!(err(&bad, &good).kind(), "setup");
	assert_eq!(err(&good, &bad).kind(), "setup");
}

#[test]
fn a_repeated_onset_time_is_refused() {
	let good = series(30);
	let mut bad = good.clone();
	if let Some(t) = bad.get_mut(11) {
		*t = 500.0 * 10.0;
	}
	assert_eq!(err(&bad, &good).kind(), "setup");
}

#[test]
fn nan_and_infinity_are_refused_on_either_side() {
	for poison in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
		let good = series(30);
		for position in [0, 15, 29] {
			let mut bad = good.clone();
			if let Some(t) = bad.get_mut(position) {
				*t = poison;
			}
			assert_eq!(err(&bad, &good).kind(), "setup", "{poison} at {position}");
			assert_eq!(err(&good, &bad).kind(), "setup", "{poison} at {position}");
		}
	}
}

#[test]
fn extreme_finite_values_are_refused_without_overflow() {
	let good = series(30);
	for extreme in [
		f64::MAX,
		f64::MIN,
		1.0e300,
		-1.0e300,
		1.0e12,
		f64::MIN_POSITIVE,
	] {
		let mut huge: Vec<f64> = good.clone();
		if let Some(t) = huge.last_mut() {
			*t = extreme;
		}
		// Either refused, or measured with finite numbers: never a panic or a NaN.
		if let Ok(m) = measure(&huge, &good) {
			assert!(m.latency_ms.is_finite() && m.drift_ms_per_minute.is_finite());
		}
		if let Ok(m) = measure(&good, &huge) {
			assert!(m.latency_ms.is_finite() && m.drift_ms_per_minute.is_finite());
		}
	}
	let beyond: Vec<f64> = (0..30).map(|i| f64::MAX / 100.0 + f64::from(i)).collect();
	assert_eq!(err(&beyond, &beyond).kind(), "setup");
	let negative_beyond: Vec<f64> = (0..30).map(|i| -1.0e300 + f64::from(i)).collect();
	assert_eq!(err(&negative_beyond, &negative_beyond).kind(), "setup");
}

#[test]
fn the_time_bound_is_one_billion_ms_on_both_sides_of_zero() {
	let mut at_edge = series(30);
	*at_edge.last_mut().expect("not empty") = 1.0e9;
	ok(&at_edge, &at_edge);
	let mut over = series(30);
	*over.last_mut().expect("not empty") = 1.0e9 + 1.0;
	assert_eq!(err(&over, &over).kind(), "setup");
	assert_eq!(err(&over, &series(30)).kind(), "setup");
	assert_eq!(err(&series(30), &over).kind(), "setup");
	let below: Vec<f64> = (0..30).map(|i| -1.0e9 - 1.0 + f64::from(i)).collect();
	assert_eq!(err(&below, &below).kind(), "setup");
	let edge: Vec<f64> = (0..30).map(|i| -1.0e9 + f64::from(i)).collect();
	ok(&edge, &edge);
}

#[test]
fn thirty_percent_unmatched_is_refused_and_ten_percent_is_not() {
	let reference = series(100);
	assert_eq!(err(&reference, &series(70)).kind(), "setup");
	assert_eq!(err(&series(70), &reference).kind(), "setup");
	assert_eq!(err(&reference, &series(89)).kind(), "setup");
	let m = ok(&reference, &series(90));
	assert_eq!(m.pairs, 90);
	let m = ok(&series(90), &reference);
	assert_eq!(m.pairs, 90);
}

#[test]
fn more_onsets_than_the_cap_is_a_limit_error_before_any_work() {
	assert_eq!(MAX_ONSETS, 100_000);
	let at_cap = series(MAX_ONSETS);
	assert_eq!(ok(&at_cap, &at_cap).pairs, 100_000);
	let over = series(MAX_ONSETS + 1);
	assert_eq!(err(&over, &at_cap).kind(), "limit");
	assert_eq!(err(&at_cap, &over).kind(), "limit");
}

#[test]
fn messages_name_no_input_value() {
	let secret = [123_456.789_f64, 111_222.333, 99_887.766];
	let mut reference: Vec<f64> = series(30);
	reference.extend_from_slice(&secret);
	let project = series(30);
	let mut bad = project.clone();
	bad.swap(3, 4);
	for e in [
		err(&reference, &project),
		err(&bad, &project),
		err(&[f64::NAN; 30], &project),
	] {
		let text = e.to_string();
		for digits in ["123456", "111222", "99887", "NaN", "nan"] {
			assert!(!text.contains(digits), "message leaks input: {text}");
		}
	}
}

#[test]
fn the_result_prints_only_three_numbers() {
	let reference = series(30);
	let project: Vec<f64> = reference.iter().map(|t| t + 1.5).collect();
	let m = ok(&reference, &project);
	let text = format!("{m:?}");
	assert!(text.starts_with("AudioSync"), "{text}");
	assert!(text.len() < 120, "{text}");
}

/// A strictly increasing series from positive steps.
fn increasing(steps: &[u32], start: f64) -> Vec<f64> {
	let mut at = start;
	steps
		.iter()
		.map(|s| {
			at += f64::from(*s) + 1.0;
			at
		})
		.collect()
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(64))]

	#[test]
	fn never_panics_on_random_input(
		a in proptest::collection::vec(proptest::num::f64::ANY, 0..80),
		b in proptest::collection::vec(proptest::num::f64::ANY, 0..80),
	) {
		if let Ok(m) = measure(&a, &b) {
			prop_assert!(m.latency_ms.is_finite() && m.drift_ms_per_minute.is_finite());
			prop_assert!(m.pairs >= 20);
		}
	}

	#[test]
	fn never_panics_on_random_finite_series(
		a in proptest::collection::vec(-1.0e12_f64..1.0e12, 0..80),
		b in proptest::collection::vec(-1.0e12_f64..1.0e12, 0..80),
	) {
		if let Ok(m) = measure(&a, &b) {
			prop_assert!(m.latency_ms.is_finite() && m.drift_ms_per_minute.is_finite());
		}
	}

	#[test]
	fn swapping_the_series_flips_the_sign_of_the_latency(
		steps_a in proptest::collection::vec(1_u32..2000, 20..60),
		jitter in proptest::collection::vec(0_u32..30, 20..60),
	) {
		let reference = increasing(&steps_a, 100.0);
		let project: Vec<f64> = reference
			.iter()
			.zip(jitter.iter().cycle())
			.map(|(t, j)| t + f64::from(*j) * 0.01)
			.collect();
		if let (Ok(forward), Ok(back)) = (measure(&reference, &project), measure(&project, &reference)) {
			prop_assert!((forward.latency_ms + back.latency_ms).abs() < 1.0e-9);
			prop_assert_eq!(forward.pairs, back.pairs);
		}
	}

	#[test]
	fn a_shift_of_the_project_series_moves_latency_and_not_drift(
		steps in proptest::collection::vec(1_u32..2000, 20..60),
		stretch in 0_u32..40,
		shift in -5000_i32..5000,
	) {
		let reference = increasing(&steps, 100.0);
		let factor = 1.0 + f64::from(stretch) * 1.0e-5;
		let project: Vec<f64> = reference.iter().map(|t| t * factor).collect();
		let shifted: Vec<f64> = project.iter().map(|t| t + f64::from(shift)).collect();
		let base = measure(&reference, &project);
		let moved = measure(&reference, &shifted);
		if let (Ok(base), Ok(moved)) = (base, moved) {
			prop_assert!((moved.drift_ms_per_minute - base.drift_ms_per_minute).abs() < 1.0e-3);
			prop_assert!((moved.latency_ms - base.latency_ms - f64::from(shift)).abs() < 1.0e-6);
		}
	}
}
