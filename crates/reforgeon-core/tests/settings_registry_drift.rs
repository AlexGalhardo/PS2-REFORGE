//! The 29 keys of EPIC-021 (10 `overlay.*`, 15 `video.*`, 4 `audio.*`) are in the registry and in
//! SDD-000 section 9.1, on both sides, by name and count. The full field-by-field comparison
//! stays in `settings_registry.rs`; this test pins the new group so that removing a key from
//! either side, or adding one without the other, fails here with a message about the group.

use std::fs;
use std::path::Path;

use reforgeon_core::registry;

const DOC: &str = "docs/sdds/000-shared-definitions.md";
const GROUPS: [(&str, usize); 3] = [("overlay.", 10), ("video.", 15), ("audio.", 4)];

fn doc_keys(doc: &str) -> Result<Vec<String>, String> {
	let start = doc
		.find("### 9.1 Keys")
		.ok_or("section 9.1 not found in the shared definitions")?;
	let mut keys = Vec::new();
	let mut in_table = false;
	for line in doc[start..].lines().skip(1) {
		let line = line.trim();
		if !line.starts_with('|') {
			if in_table {
				break;
			}
			continue;
		}
		in_table = true;
		if let Some(cell) = line.trim_start_matches('|').split('|').next() {
			let name = cell.trim().trim_matches('`');
			if GROUPS.iter().any(|(prefix, _)| name.starts_with(prefix)) {
				keys.push(name.to_owned());
			}
		}
	}
	Ok(keys)
}

fn code_keys() -> Vec<String> {
	registry()
		.into_iter()
		.map(|k| k.name)
		.filter(|n| GROUPS.iter().any(|(prefix, _)| n.starts_with(prefix)))
		.map(str::to_owned)
		.collect()
}

fn check(doc: &[String], code: &[String]) -> Result<(), String> {
	for (prefix, count) in GROUPS {
		let in_doc = doc.iter().filter(|k| k.starts_with(prefix)).count();
		let in_code = code.iter().filter(|k| k.starts_with(prefix)).count();
		if in_doc != count || in_code != count {
			return Err(format!(
				"{prefix}* must have {count} keys; SDD-000 has {in_doc}, the registry has {in_code}"
			));
		}
	}
	if doc != code {
		return Err(format!("the key lists differ: doc {doc:?}, code {code:?}"));
	}
	Ok(())
}

fn read_doc() -> String {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	fs::read_to_string(root.join(DOC)).unwrap_or_else(|e| format!("cannot read {DOC}: {e}"))
}

#[test]
fn the_29_new_keys_are_on_both_sides() {
	let doc = doc_keys(&read_doc()).unwrap_or_default();
	let code = code_keys();
	assert_eq!(code.len(), 29, "{code:?}");
	assert_eq!(check(&doc, &code), Ok(()));
}

#[test]
fn a_key_removed_from_the_document_is_detected() {
	let doc = read_doc();
	let start = doc.find("| `video.fxaa`").expect("test premise");
	let end = start + doc[start..].find('\n').expect("line end") + 1;
	let cut = format!("{}{}", &doc[..start], &doc[end..]);
	let doc_names = doc_keys(&cut).unwrap_or_default();
	assert_eq!(doc_names.len(), 28);
	let err = check(&doc_names, &code_keys()).expect_err("drift");
	assert!(err.contains("video."), "{err}");
}

#[test]
fn a_key_removed_from_the_registry_is_detected() {
	let doc = doc_keys(&read_doc()).unwrap_or_default();
	let mut code = code_keys();
	code.retain(|k| k != "audio.latency_ms");
	let err = check(&doc, &code).expect_err("drift");
	assert!(err.contains("audio."), "{err}");
}

#[test]
fn a_key_added_to_one_side_only_is_detected() {
	let mut doc = doc_keys(&read_doc()).unwrap_or_default();
	doc.push("overlay.extra".to_owned());
	let err = check(&doc, &code_keys()).expect_err("drift");
	assert!(err.contains("overlay."), "{err}");
}

#[test]
fn a_missing_table_is_a_clear_message() {
	let err = doc_keys("# nothing here").expect_err("no table");
	assert!(err.contains("section 9.1"), "{err}");
}
