//! Audio latency and drift from two series of onset times (epic 015 D-12).
//!
//! The inputs are two series of onset times in milliseconds: the reference
//! and this project, for the same sequence of audio events. They come from
//! `tools/audio_onsets.py` run on a recording the owner keeps locally. Only
//! numbers enter this module; it never sees audio.
//!
//! # Method
//!
//! 1. Both series are checked: at most [`MAX_ONSETS`] values each, every value
//!    finite and within [`MAX_ABS_MS`] of zero, strictly increasing.
//! 2. Onsets are paired by position, the first with the first and so on up to
//!    the shorter series. The unmatched part is the difference of the two
//!    lengths; more than 10 percent of the longer series is an error, and so
//!    are fewer than [`MIN_PAIRS`] pairs.
//! 3. Latency is the median of the pair differences (project minus
//!    reference); an even count takes the mean of the two middle ones.
//! 4. Drift is the least-squares slope of the difference against the
//!    reference time, in milliseconds of difference per minute of reference
//!    time (the slope per millisecond times 60000). The sums are centred on
//!    the means, so the result does not depend on where the series starts.
//!
//! A constant offset therefore gives latency equal to the offset and drift
//! zero, and a project series stretched by 0.1 percent gives drift 60.
//! Pairing by position cannot realign a series that lost an onset in the
//! middle; the 10 percent rule only rejects series whose lengths differ too
//! much. No pass threshold is set here.
//!
//! Errors carry counts and rules, never an input value.

use crate::OracleError;

/// Most onsets accepted in one series.
pub const MAX_ONSETS: usize = 100_000;
/// Fewest pairs a measurement needs.
pub const MIN_PAIRS: usize = 20;
/// Largest absolute onset time accepted, in milliseconds (about 11.6 days).
pub const MAX_ABS_MS: f64 = 1.0e9;

const MS_PER_MINUTE: f64 = 60_000.0;

/// Result of [`measure`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioSync {
	/// Median of the pair differences, project minus reference, milliseconds.
	pub latency_ms: f64,
	/// Least-squares slope of the difference against reference time,
	/// milliseconds per minute.
	pub drift_ms_per_minute: f64,
	/// Number of onset pairs the numbers come from.
	pub pairs: u32,
}

/// Measures latency and drift.
///
/// # Errors
///
/// [`OracleError::Limit`] for more than [`MAX_ONSETS`] values in a series,
/// checked before any work. [`OracleError::Setup`] for a non-finite or
/// out-of-range value, a series that is not strictly increasing, fewer than
/// [`MIN_PAIRS`] pairs or more than 10 percent unmatched onsets.
pub fn measure(reference_ms: &[f64], project_ms: &[f64]) -> Result<AudioSync, OracleError> {
	if reference_ms.len() > MAX_ONSETS || project_ms.len() > MAX_ONSETS {
		return Err(OracleError::Limit(
			"an onset series is longer than the cap".into(),
		));
	}
	check_series(reference_ms)?;
	check_series(project_ms)?;
	let longest = reference_ms.len().max(project_ms.len());
	let pairs = reference_ms.len().min(project_ms.len());
	if pairs < MIN_PAIRS {
		return Err(OracleError::Setup(
			"there are fewer onset pairs than the measurement needs".into(),
		));
	}
	if (longest - pairs) * 10 > longest {
		return Err(OracleError::Setup(
			"more than 10 percent of the onsets have no partner".into(),
		));
	}
	let times: Vec<f64> = reference_ms.iter().take(pairs).copied().collect();
	let diffs: Vec<f64> = project_ms
		.iter()
		.zip(&times)
		.map(|(project, reference)| project - reference)
		.collect();
	let count = f64::from(
		u32::try_from(pairs).map_err(|_| OracleError::Limit("too many onset pairs".into()))?,
	);
	let latency_ms = median(&diffs);
	let mean_time = times.iter().sum::<f64>() / count;
	let mean_diff = diffs.iter().sum::<f64>() / count;
	let (mut sxx, mut sxy) = (0.0_f64, 0.0_f64);
	for (time, diff) in times.iter().zip(&diffs) {
		let dx = time - mean_time;
		sxx += dx * dx;
		sxy += dx * (diff - mean_diff);
	}
	let drift_ms_per_minute = sxy / sxx * MS_PER_MINUTE;
	if !(sxx > 0.0 && latency_ms.is_finite() && drift_ms_per_minute.is_finite()) {
		return Err(OracleError::Setup(
			"the onsets do not give a finite measurement".into(),
		));
	}
	Ok(AudioSync {
		latency_ms,
		drift_ms_per_minute,
		pairs: u32::try_from(pairs)
			.map_err(|_| OracleError::Limit("too many onset pairs".into()))?,
	})
}

/// Finite, within range and strictly increasing.
fn check_series(series: &[f64]) -> Result<(), OracleError> {
	if !series
		.iter()
		.all(|t| t.is_finite() && t.abs() <= MAX_ABS_MS)
	{
		return Err(OracleError::Setup(
			"an onset time is not a finite number in range".into(),
		));
	}
	if !series.windows(2).all(|w| matches!(w, [a, b] if a < b)) {
		return Err(OracleError::Setup(
			"an onset series is not strictly increasing".into(),
		));
	}
	Ok(())
}

/// Median of finite numbers (the mean of the two middle ones for an even
/// count); the caller guarantees at least one value.
fn median(values: &[f64]) -> f64 {
	let mut sorted = values.to_vec();
	sorted.sort_by(f64::total_cmp);
	let n = sorted.len();
	let high = sorted.get(n / 2).copied().unwrap_or(0.0);
	let low = sorted.get(n.saturating_sub(1) / 2).copied().unwrap_or(0.0);
	f64::midpoint(low, high)
}
