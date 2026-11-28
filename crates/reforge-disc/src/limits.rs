//! Resource bounds applied to every image before any allocation.

/// Bounds on everything an image can make this crate read, walk or allocate.
///
/// Defaults follow SDD-010 section 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscLimits {
	/// Largest accepted logical image size in bytes.
	pub max_logical_bytes: u64,
	/// Deepest accepted directory nesting.
	pub max_dir_depth: u8,
	/// Largest accepted size of one directory extent in bytes.
	pub max_dir_extent_bytes: u32,
	/// Most records read from one directory.
	pub max_entries_per_dir: u32,
	/// Most records read over the lifetime of one open image.
	pub max_entries_visited: u32,
	/// Most volume descriptors scanned.
	pub max_volume_descriptors: u8,
	/// Largest accepted `SYSTEM.CNF` in bytes.
	pub max_system_cnf_bytes: u32,
	/// Largest file `read_file` may be asked to return.
	pub max_read_file_bytes: u64,
	/// Largest accepted CHD hunk in bytes.
	pub max_chd_hunk_bytes: u32,
	/// Upper bound of the decoded CHD hunk cache in bytes.
	pub chd_cache_bytes: u64,
}

impl Default for DiscLimits {
	fn default() -> Self {
		const MIB: u64 = 1024 * 1024;
		Self {
			max_logical_bytes: 16 * 1024 * MIB,
			max_dir_depth: 32,
			max_dir_extent_bytes: 4 * 1024 * 1024,
			max_entries_per_dir: 32_768,
			max_entries_visited: 250_000,
			max_volume_descriptors: 32,
			max_system_cnf_bytes: 16 * 1024,
			max_read_file_bytes: 128 * MIB,
			max_chd_hunk_bytes: 8 * 1024 * 1024,
			chd_cache_bytes: 64 * MIB,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn defaults_match_the_sdd() {
		let d = DiscLimits::default();
		assert_eq!(d.max_logical_bytes, 16 << 30);
		assert_eq!(d.max_dir_depth, 32);
		assert_eq!(d.max_entries_per_dir, 32_768);
		assert_eq!(d.max_volume_descriptors, 32);
		assert_eq!(d.max_chd_hunk_bytes, 8 << 20);
		assert_eq!(d.chd_cache_bytes, 64 << 20);
	}
}
