//! An independent view of a folder tree for the tests: names, kinds, sizes and SHA-256 of every
//! file, from the tests' own walk. No check calls the code under test to decide what is there.

use std::fmt::Write;
use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

/// One entry: the path relative to the root with `/`, the kind and, for a file, size and hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	pub path: String,
	pub kind: &'static str,
	pub size: u64,
	pub sha256: String,
}

/// Every entry below `root` (not `root` itself), sorted by path. Links are listed as links and
/// never followed.
pub fn snapshot(root: &Path) -> Vec<Entry> {
	let mut out = Vec::new();
	walk(root, "", &mut out);
	out.sort_by(|a, b| a.path.cmp(&b.path));
	out
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<Entry>) {
	let entries = fs::read_dir(dir).expect("list a test folder");
	for entry in entries {
		let entry = entry.expect("test folder entry");
		let name = entry.file_name().to_string_lossy().into_owned();
		let path = format!("{prefix}{name}");
		let meta = fs::symlink_metadata(entry.path()).expect("metadata of a test entry");
		if meta.file_type().is_symlink() {
			out.push(Entry {
				path,
				kind: "link",
				size: 0,
				// The target as text, so that a link that now leads elsewhere is a change.
				sha256: fs::read_link(entry.path())
					.map_or_default(|target| target.to_string_lossy().into_owned()),
			});
		} else if meta.is_dir() {
			out.push(Entry {
				path: path.clone(),
				kind: "dir",
				size: 0,
				sha256: String::new(),
			});
			walk(&entry.path(), &format!("{path}/"), out);
		} else {
			let bytes = fs::read(entry.path()).expect("read a test file");
			let mut hex = String::new();
			for byte in Sha256::digest(&bytes) {
				write!(hex, "{byte:02x}").expect("write to a string");
			}
			out.push(Entry {
				path,
				kind: "file",
				size: meta.len(),
				sha256: hex,
			});
		}
	}
}
