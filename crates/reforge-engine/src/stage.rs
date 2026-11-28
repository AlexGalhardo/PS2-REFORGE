/// One `== [n/total] name` progress line printed by the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageLine {
	/// Stage number, starting at 1.
	pub index: u32,
	/// Total number of stages.
	pub total: u32,
	/// Stage name.
	pub name: String,
}

impl StageLine {
	/// Parses a stage line; returns `None` for any other output line.
	#[must_use]
	pub fn parse(line: &str) -> Option<Self> {
		let rest = line.trim().strip_prefix("==")?.trim_start();
		let rest = rest.strip_prefix('[')?;
		let (counter, name) = rest.split_once(']')?;
		let (index, total) = counter.split_once('/')?;
		let index: u32 = index.trim().parse().ok()?;
		let total: u32 = total.trim().parse().ok()?;
		let name = name.trim();
		if index == 0 || index > total || name.is_empty() {
			return None;
		}
		Some(Self {
			index,
			total,
			name: name.to_owned(),
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_stage_lines() {
		let s = StageLine::parse("== [3/6] machine code to C++").unwrap();
		assert_eq!(
			(s.index, s.total, s.name.as_str()),
			(3, 6, "machine code to C++")
		);
		let s = StageLine::parse("  ==[1/6]   disc \r").unwrap();
		assert_eq!((s.index, s.total, s.name.as_str()), (1, 6, "disc"));
	}

	#[test]
	fn ignores_other_lines() {
		for l in [
			"",
			"plain log line",
			"== [0/6] x",
			"== [7/6] x",
			"== [a/6] x",
			"== [3/6]",
			"== [3-6] x",
			"== 3/6 x",
			"[3/6] x",
			"== [-1/6] x",
			"== [99999999999/6] x",
		] {
			assert_eq!(StageLine::parse(l), None, "{l:?}");
		}
	}
}
