//! UTC timestamps in RFC 3339 form, without a date-time dependency.

use std::time::{SystemTime, UNIX_EPOCH};

const SECS_PER_DAY: i64 = 86_400;

/// Converts days since 1970-01-01 to a proleptic Gregorian (year, month, day).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z.rem_euclid(146_097);
	let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let day = doy - (153 * mp + 2) / 5 + 1;
	let month = if mp < 10 { mp + 3 } else { mp - 9 };
	let year = yoe + era * 400 + i64::from(month <= 2);
	(year, month, day)
}

/// RFC 3339 UTC with a `Z` suffix and seconds precision for a Unix time.
#[must_use]
pub fn utc_from_unix(secs: i64) -> String {
	let days = secs.div_euclid(SECS_PER_DAY);
	let rem = secs.rem_euclid(SECS_PER_DAY);
	let (y, m, d) = civil_from_days(days);
	format!(
		"{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
		rem / 3_600,
		rem % 3_600 / 60,
		rem % 60
	)
}

/// RFC 3339 UTC with a `Z` suffix and millisecond precision for a Unix time in milliseconds.
#[must_use]
pub fn utc_from_unix_millis(millis: i64) -> String {
	let secs = millis.div_euclid(1_000);
	let base = utc_from_unix(secs);
	let fraction = millis.rem_euclid(1_000);
	format!("{}.{fraction:03}Z", base.trim_end_matches('Z'))
}

/// The current time with millisecond precision, as used by event envelopes.
#[must_use]
pub fn utc_now_millis() -> String {
	let millis = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
	utc_from_unix_millis(millis)
}

/// The current time as RFC 3339 UTC with seconds precision.
///
/// A clock set before 1970 yields the epoch rather than an error.
#[must_use]
pub fn utc_now() -> String {
	let secs = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
	utc_from_unix(secs)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn known_dates_format_correctly() {
		assert_eq!(utc_from_unix(0), "1970-01-01T00:00:00Z");
		assert_eq!(utc_from_unix(951_782_400), "2000-02-29T00:00:00Z");
		assert_eq!(utc_from_unix(2_147_483_647), "2038-01-19T03:14:07Z");
		assert_eq!(
			utc_from_unix(1_795_824_000 + 13 * 3_600 + 5 * 60 + 9),
			"2026-11-28T13:05:09Z"
		);
	}

	#[test]
	fn the_day_of_this_project_is_correct() {
		// 2026-11-28T00:00:00Z
		assert_eq!(utc_from_unix(1_795_824_000), "2026-11-28T00:00:00Z");
	}

	#[test]
	fn negative_times_do_not_panic() {
		assert_eq!(utc_from_unix(-1), "1969-12-31T23:59:59Z");
		let _ = utc_from_unix(i64::MIN / 2);
	}

	#[test]
	fn millisecond_timestamps_pad_and_handle_negatives() {
		assert_eq!(utc_from_unix_millis(0), "1970-01-01T00:00:00.000Z");
		assert_eq!(
			utc_from_unix_millis(1_795_824_000_042),
			"2026-11-28T00:00:00.042Z"
		);
		assert_eq!(utc_from_unix_millis(-1), "1969-12-31T23:59:59.999Z");
		assert_eq!(utc_now_millis().len(), 24);
	}

	#[test]
	fn now_has_the_rfc3339_shape() {
		let now = utc_now();
		assert_eq!(now.len(), 20);
		assert!(now.ends_with('Z'));
		assert_eq!(&now[4..5], "-");
		assert_eq!(&now[10..11], "T");
	}
}
