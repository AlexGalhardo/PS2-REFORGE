//! The memory-card policy and the read-only card check (D-7).

use std::fs;
use std::io::ErrorKind;

use reforgeon_disc::GameId;
use serde::Serialize;

use super::CARD_FILE;
use super::ops::check_card_size;
use super::paths::open_regular;
use crate::core::Services;
use crate::error::{CoreError, ErrorCode, HasErrorCode};

/// What [`crate::SavesApi::check_card`] found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardCheck {
	/// A `card.ps2` entry exists.
	pub present: bool,
	/// Its size, when it is a regular file.
	pub size: Option<u64>,
	/// True when there is no card, or the card passes the policy.
	pub valid: bool,
	/// Why the card is not valid; a fixed sentence that names no path.
	pub reason: Option<String>,
}

/// The size rules for a memory-card file. Only structural checks run by default; the real
/// accepted sizes are not known (B-S1), so `accepted_sizes` is `None` until they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPolicy {
	/// Largest accepted card file, in bytes.
	pub max_bytes: u64,
	/// When set, the card size must be one of these.
	pub accepted_sizes: Option<Vec<u64>>,
}

impl Default for CardPolicy {
	fn default() -> Self {
		Self {
			max_bytes: 64 * 1024 * 1024,
			accepted_sizes: None,
		}
	}
}

/// Checks `card.ps2` of `game` without taking a lock and without writing: a regular file,
/// not a link, within the cap and, when the policy lists sizes, one of them (D-7, D-24). No
/// card is not an error.
///
/// # Errors
/// An `RF-IO-*` code when the file cannot be inspected for a reason other than a refusal.
pub(crate) fn check_card(svc: &Services, game: &GameId) -> Result<CardCheck, CoreError> {
	let path = svc.layout.saves_dir(game).join(CARD_FILE);
	let policy = &svc.card_policy;
	let size = match fs::symlink_metadata(&path) {
		Ok(meta) => meta.is_file().then_some(meta.len()),
		Err(e) if e.kind() == ErrorKind::NotFound => {
			return Ok(CardCheck {
				present: false,
				size: None,
				valid: true,
				reason: None,
			});
		}
		Err(e) => return Err(CoreError::from_io(&e, "inspect the card")),
	};
	let verdict = match open_regular(&path, policy.max_bytes) {
		Ok((_file, len)) => check_card_size(policy, len, false).map(|()| len),
		Err(e) => Err(e),
	};
	match verdict {
		Ok(len) => Ok(CardCheck {
			present: true,
			size: Some(len),
			valid: true,
			reason: None,
		}),
		Err(e) if e.code() == Some(ErrorCode::IO_VALIDATION.as_str()) => Ok(CardCheck {
			present: true,
			size,
			valid: false,
			reason: Some(
				e.detail()
					.unwrap_or("the card failed validation")
					.to_owned(),
			),
		}),
		Err(e) => Err(e),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_default_policy_has_a_cap_and_no_size_list() {
		let policy = CardPolicy::default();
		assert_eq!(policy.max_bytes, 64 * 1024 * 1024);
		assert_eq!(policy.accepted_sizes, None);
	}
}
