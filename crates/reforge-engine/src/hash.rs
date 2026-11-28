//! SHA-256 helpers.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
	let mut out = String::with_capacity(bytes.len() * 2);
	for b in bytes {
		// Writing to a String cannot fail.
		let _ = write!(out, "{b:02x}");
	}
	out
}

/// SHA-256 of `bytes` as 64 lowercase hex digits.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
	hex(&Sha256::digest(bytes))
}

/// SHA-256 of a file, streamed with a bounded buffer.
#[cfg_attr(
	not(test),
	expect(dead_code, reason = "first used by the disc and prepare code")
)]
pub(crate) fn sha256_file(path: &Path) -> io::Result<String> {
	let mut file = File::open(path)?;
	let mut hasher = Sha256::new();
	let mut buf = vec![0_u8; 64 * 1024];
	loop {
		let n = file.read(&mut buf)?;
		if n == 0 {
			break;
		}
		if let Some(chunk) = buf.get(..n) {
			hasher.update(chunk);
		}
	}
	Ok(hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn known_vectors() {
		assert_eq!(
			sha256_hex(b""),
			"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
		);
		assert_eq!(
			sha256_hex(b"abc"),
			"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
		);
	}

	#[test]
	fn file_hash_matches_buffer_hash() {
		let path = std::env::temp_dir().join(format!("reforge-hash-{}.bin", std::process::id()));
		std::fs::write(&path, b"abc").unwrap();
		let h = sha256_file(&path).unwrap();
		std::fs::remove_file(&path).unwrap();
		assert_eq!(h, sha256_hex(b"abc"));
	}
}
