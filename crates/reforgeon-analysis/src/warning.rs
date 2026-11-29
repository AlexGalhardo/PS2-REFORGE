/// Entry point lies outside every executable segment.
pub const W01_ENTRY_OUTSIDE_EXECUTABLE: &str = "RF-ELF-W01";
/// A loadable segment lies outside the 32 MiB main-memory window.
pub const W02_SEGMENT_OUTSIDE_MEMORY: &str = "RF-ELF-W02";
/// Extended section count form present and not followed.
pub const W03_EXTENDED_SECTION_COUNT: &str = "RF-ELF-W03";
/// An IOP module is truncated or malformed.
pub const W04_IOP_MODULE_MALFORMED: &str = "RF-ELF-W04";
/// Data appears mixed into executable segments.
pub const W05_DATA_IN_CODE: &str = "RF-ELF-W05";
/// The ELF type is not Executable, so the file is not a boot program.
pub const W06_NOT_EXECUTABLE_TYPE: &str = "RF-ELF-W06";

/// A non-fatal finding. Messages are fixed text; `context` is a short label
/// such as `segment 3`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisWarning {
	/// Warning code, `RF-ELF-Wnn`.
	pub code: &'static str,
	/// Fixed human-readable text.
	pub message: &'static str,
	/// Short label naming where the finding applies.
	pub context: String,
}

/// Collects warnings up to a cap and remembers whether any were dropped.
#[derive(Debug, Clone, Default)]
pub(crate) struct WarningSink {
	pub(crate) items: Vec<AnalysisWarning>,
	cap: usize,
	pub(crate) dropped: bool,
}

impl WarningSink {
	pub(crate) fn new(cap: u32) -> Self {
		Self {
			items: Vec::new(),
			cap: usize::try_from(cap).unwrap_or(usize::MAX),
			dropped: false,
		}
	}

	pub(crate) fn push(&mut self, code: &'static str, message: &'static str, context: String) {
		if self.items.len() >= self.cap {
			self.dropped = true;
		} else {
			self.items.push(AnalysisWarning {
				code,
				message,
				context,
			});
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn sink_caps_and_reports_dropped() {
		let mut s = WarningSink::new(2);
		for i in 0..3 {
			s.push(W01_ENTRY_OUTSIDE_EXECUTABLE, "m", format!("c{i}"));
		}
		assert_eq!(s.items.len(), 2);
		assert!(s.dropped);
	}

	#[test]
	fn zero_cap_drops_everything() {
		let mut s = WarningSink::new(0);
		s.push(W02_SEGMENT_OUTSIDE_MEMORY, "m", String::new());
		assert!(s.items.is_empty() && s.dropped);
	}
}
