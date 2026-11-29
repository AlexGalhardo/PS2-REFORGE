//! Schema privacy test: the serialised analysis may contain only approved keys,
//! no arrays of numbers, and only short printable ASCII strings.

use std::sync::atomic::AtomicBool;

use reforgeon_analysis::test_support::{
	ElfBuilder, IopModuleBuilder, PF_R, SHT_PROGBITS, asm, rich_fixture,
};
use reforgeon_analysis::{
	AnalysisInput, AnalysisLimits, ElfError, ModuleFile, analyze_boot_executable,
};
use serde_json::Value;

/// Every key the output may contain.
const APPROVED_KEYS: &[&str] = &[
	"input",
	"boot_name",
	"size_bytes",
	"elf",
	"class",
	"endian",
	"type",
	"machine",
	"flags",
	"entry",
	"segments",
	"index",
	"vaddr",
	"file_offset",
	"file_size",
	"mem_size",
	"sections",
	"name",
	"addr",
	"size",
	"instruction_stats",
	"words_swept",
	"by_class",
	"unknown_share",
	"jump_link_words",
	"distinct_call_targets",
	"return_jumps",
	"other_register_jumps",
	"register_link_jumps",
	"syscall_words",
	"syscall_stubs",
	"count",
	"items",
	"address",
	"number",
	"histogram",
	"unmatched_syscall_words",
	"iop_modules",
	"source",
	"offset",
	"file",
	"version",
	"sha256",
	"vu_candidates",
	"length_bytes",
	"confidence",
	"score",
	"warnings",
	"code",
	"message",
	"context",
	"limits_hit",
	"evidence",
	"level",
	"criteria",
	"elf_parsed",
	"has_executable_segment",
	"entry_in_executable_segment",
	"executable_type",
	"statistics_computed",
	"satisfied",
];

/// Class names allowed as keys of `by_class`.
const CLASS_KEYS: &[&str] = &[
	"nop",
	"alu_immediate",
	"alu_register",
	"shift",
	"multiply_divide",
	"load",
	"store",
	"load128",
	"store128",
	"branch",
	"branch_likely",
	"jump",
	"jump_link",
	"jump_register",
	"syscall",
	"break",
	"cop0",
	"cop1_fpu",
	"cop2_vu0_macro",
	"mmi",
	"cache_sync_prefetch",
	"unknown",
];

/// Longest string value: names are capped at 64; fixed messages are shorter
/// than this.
const MAX_STRING: usize = 80;

fn check(path: &str, v: &Value, problems: &mut Vec<String>) {
	match v {
		Value::Object(map) => {
			for (k, child) in map {
				let allowed = APPROVED_KEYS.contains(&k.as_str())
					|| (path.ends_with("by_class") && CLASS_KEYS.contains(&k.as_str()));
				if !allowed {
					problems.push(format!("unapproved key {path}.{k}"));
				}
				check(&format!("{path}.{k}"), child, problems);
			}
		}
		Value::Array(items) => {
			if items.iter().any(Value::is_number) {
				problems.push(format!("array of numbers at {path}"));
			}
			for (i, child) in items.iter().enumerate() {
				check(&format!("{path}[{i}]"), child, problems);
			}
		}
		Value::String(s) => {
			if s.len() > MAX_STRING {
				problems.push(format!("long string at {path}"));
			}
			if !s.bytes().all(|b| (0x20..0x7f).contains(&b)) {
				problems.push(format!("non-printable string at {path}"));
			}
		}
		_ => {}
	}
}

fn analyse(exe: &[u8], name: &str, modules: &[ModuleFile<'_>]) -> Result<Value, ElfError> {
	let a = analyze_boot_executable(
		&AnalysisInput {
			boot_name: name,
			executable: exe,
			modules,
		},
		&AnalysisLimits::default(),
		&AtomicBool::new(false),
	)?;
	Ok(a.to_json_value())
}

fn problems_of(v: &Value) -> Vec<String> {
	let mut problems = Vec::new();
	check("$", v, &mut problems);
	problems
}

#[test]
fn rich_fixture_output_uses_only_approved_keys_and_values() {
	let f = rich_fixture();
	let module = [ModuleFile {
		name: f.module_name,
		bytes: &f.module,
	}];
	let v = analyse(&f.executable, "BOOT.ELF", &module).unwrap();
	assert_eq!(problems_of(&v), Vec::<String>::new());
	// The test sees every block, not an empty shell.
	for block in ["syscall_stubs", "iop_modules", "vu_candidates", "sections"] {
		assert!(v[block].is_array() || v[block].is_object(), "{block}");
	}
	assert_eq!(v["iop_modules"].as_array().unwrap().len(), 2);
}

#[test]
fn hostile_names_are_sanitised_in_every_string() {
	let long = "n".repeat(500);
	let module = IopModuleBuilder::new("m\u{1}\u{7f}\u{ff}x", 1).build();
	let exe = ElfBuilder::new()
		.exec_segment(0x0010_0000, &[asm::nop(); 4])
		.segment(0x0300_0000, vec![0; 4], 0, PF_R)
		.section("s\u{1}\n\u{7f}", SHT_PROGBITS, 0, 0, &[0; 4])
		.section(&long, SHT_PROGBITS, 0, 0, &[0; 4])
		.blob(&module)
		.build();
	let files = [
		ModuleFile {
			name: "bad\u{0}name\u{85}.irx",
			bytes: &module,
		},
		ModuleFile {
			name: &long,
			bytes: b"junk",
		},
	];
	let v = analyse(&exe, &format!("B\u{1}{long}"), &files).unwrap();
	assert_eq!(problems_of(&v), Vec::<String>::new());
	assert!(v["warnings"].as_array().unwrap().len() >= 2);
}

#[test]
fn checker_rejects_unapproved_keys_number_arrays_and_binary_strings() {
	let bad = serde_json::json!({
		"input": {"boot_name": "ok", "bytes": "AAAA"},
		"segments": [1, 2, 3],
		"sections": [{"name": "caf\u{e9}"}],
	});
	let p = problems_of(&bad);
	assert!(p.iter().any(|m| m.contains("unapproved key $.input.bytes")));
	assert!(
		p.iter()
			.any(|m| m.contains("array of numbers at $.segments"))
	);
	assert!(p.iter().any(|m| m.contains("non-printable string")));
	let long = serde_json::json!({"input": {"boot_name": "x".repeat(81)}});
	assert!(problems_of(&long).iter().any(|m| m.contains("long string")));
}
