//! Golden test: the serialised analysis of the synthetic rich executable is
//! compared with a checked-in synthetic file.

use std::sync::atomic::AtomicBool;

use reforgeon_analysis::test_support::rich_fixture;
use reforgeon_analysis::{
	AnalysisInput, AnalysisLimits, ElfError, ModuleFile, analyze_boot_executable,
};

fn rich_json() -> Result<String, ElfError> {
	let f = rich_fixture();
	let module = [ModuleFile {
		name: f.module_name,
		bytes: &f.module,
	}];
	let analysis = analyze_boot_executable(
		&AnalysisInput {
			boot_name: "BOOT.ELF",
			executable: &f.executable,
			modules: &module,
		},
		&AnalysisLimits::default(),
		&AtomicBool::new(false),
	)?;
	Ok(analysis.to_json_pretty())
}

#[test]
fn rich_executable_matches_the_golden_file() {
	// A Windows checkout may convert line endings of the golden file.
	let golden = include_str!("golden/rich.json").replace("\r\n", "\n");
	assert_eq!(rich_json().unwrap(), golden.trim_end_matches('\n'));
}

#[test]
fn golden_file_has_no_instruction_words_or_byte_excerpts() {
	let golden = include_str!("golden/rich.json");
	// Only hashes may be long hex runs; addresses are 8 digits.
	for token in golden.split(|c: char| !c.is_ascii_alphanumeric()) {
		if token.len() >= 8 && token.chars().all(|c| c.is_ascii_hexdigit()) {
			assert!(
				token.len() == 8 || token.len() == 64,
				"unexpected hex run {token}"
			);
		}
	}
	assert!(golden.contains("\"instruction_stats\""));
}

#[test]
fn key_order_and_hex_formatting_are_asserted() {
	let text = rich_json().unwrap();
	assert!(text.starts_with("{\n  \"input\": {"));
	assert!(text.contains("\"entry\": \"0x00100000\""));
	assert!(text.contains("\"vaddr\": \"0x00100000\""));
	let i = text.find("\"words_swept\"").unwrap();
	let j = text.find("\"by_class\"").unwrap();
	let k = text.find("\"unknown_share\"").unwrap();
	assert!(i < j && j < k);
}
