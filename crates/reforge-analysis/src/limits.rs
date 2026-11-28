/// Size and count limits enforced on every table the analysis reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisLimits {
	/// Largest accepted executable, in bytes.
	pub max_elf_bytes: u64,
	/// Largest accepted program header count.
	pub max_program_headers: u16,
	/// Largest accepted section header count.
	pub max_section_headers: u16,
	/// Longest recorded name, in bytes.
	pub max_name_len: usize,
	/// Most embedded IOP modules recorded.
	pub max_embedded_modules: u32,
	/// Largest accepted IOP module, in bytes.
	pub max_module_bytes: u64,
	/// Most vector-unit candidate regions reported.
	pub max_vu_candidates: u32,
	/// Most syscall stubs listed.
	pub max_syscall_stubs: u32,
	/// Most warnings recorded.
	pub max_warnings: u32,
}

impl Default for AnalysisLimits {
	fn default() -> Self {
		Self {
			max_elf_bytes: 64 * 1024 * 1024,
			max_program_headers: 256,
			max_section_headers: 4096,
			max_name_len: 64,
			max_embedded_modules: 256,
			max_module_bytes: 4 * 1024 * 1024,
			max_vu_candidates: 1024,
			max_syscall_stubs: 16_384,
			max_warnings: 256,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn defaults_follow_sdd_020() {
		let l = AnalysisLimits::default();
		assert_eq!(l.max_elf_bytes, 67_108_864);
		assert_eq!(l.max_program_headers, 256);
		assert_eq!(l.max_section_headers, 4096);
		assert_eq!(l.max_name_len, 64);
		assert_eq!(l.max_embedded_modules, 256);
		assert_eq!(l.max_module_bytes, 4_194_304);
		assert_eq!(l.max_vu_candidates, 1024);
		assert_eq!(l.max_syscall_stubs, 16_384);
		assert_eq!(l.max_warnings, 256);
	}
}
