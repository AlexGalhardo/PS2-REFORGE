use std::fmt;
use std::str::FromStr;

/// Compatibility level C0 (not tested) to C9 (full compatibility).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CompatLevel(u8);

/// Error returned for values outside C0 to C9.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatLevelError(String);

impl fmt::Display for CompatLevelError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(
			f,
			"invalid compatibility level: {:?} (expected C0 to C9)",
			self.0
		)
	}
}

impl std::error::Error for CompatLevelError {}

impl CompatLevel {
	/// Highest level number.
	pub const MAX: u8 = 9;

	/// Creates a level from its number.
	///
	/// # Errors
	///
	/// Returns [`CompatLevelError`] if `n` is greater than 9.
	pub fn new(n: u8) -> Result<Self, CompatLevelError> {
		if n <= Self::MAX {
			Ok(Self(n))
		} else {
			Err(CompatLevelError(n.to_string()))
		}
	}

	/// The level number, 0 to 9.
	#[must_use]
	pub fn number(self) -> u8 {
		self.0
	}
}

impl fmt::Display for CompatLevel {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "C{}", self.0)
	}
}

impl FromStr for CompatLevel {
	type Err = CompatLevelError;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		let err = || CompatLevelError(s.to_owned());
		let digits = s
			.strip_prefix('C')
			.or_else(|| s.strip_prefix('c'))
			.ok_or_else(err)?;
		if digits.len() != 1 {
			return Err(err());
		}
		digits
			.parse::<u8>()
			.map_err(|_| err())
			.and_then(|n| Self::new(n).map_err(|_| err()))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn roundtrip_all_levels() {
		for n in 0..=9 {
			let level = CompatLevel::new(n).unwrap();
			assert_eq!(level.to_string(), format!("C{n}"));
			assert_eq!(level.to_string().parse::<CompatLevel>().unwrap(), level);
			assert_eq!(level.number(), n);
		}
	}

	#[test]
	fn rejects_invalid() {
		assert!(CompatLevel::new(10).is_err());
		for s in ["", "C", "C10", "C-1", "C+1", "X1", "6", "C 6", "C06"] {
			assert!(s.parse::<CompatLevel>().is_err(), "{s:?}");
		}
		assert_eq!("c6".parse::<CompatLevel>().unwrap().number(), 6);
	}

	#[test]
	fn levels_are_ordered() {
		assert!(CompatLevel::new(6).unwrap() > CompatLevel::new(4).unwrap());
	}
}
