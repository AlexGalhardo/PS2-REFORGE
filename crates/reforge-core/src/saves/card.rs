//! The memory-card policy: which files may be used as a card (D-7).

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
