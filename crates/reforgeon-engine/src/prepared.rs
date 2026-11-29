//! The preparation record `.reforge-prepared.json` and the states derived from it.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::contract::{EngineKind, EngineRef, RunCtx};
use crate::error::EngineError;
use crate::events::EngineEvent;
use crate::hash::sha256_file;
use crate::seed_check::hash_if_plain;
use crate::types::{EngineState, EngineStatus, VerifyReport};
use std::sync::atomic::Ordering;

/// Name of the record inside the engine root.
pub const RECORD_FILE: &str = ".reforge-prepared.json";

/// Marker written by a failed `verify`; removed by a passing one and by `prepare`.
pub(crate) const DRIFT_FILE: &str = ".reforge-drifted";

/// One tracked file of the snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TreeEntry {
	pub(crate) path: String,
	pub(crate) sha256: String,
	pub(crate) size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SnapshotRecord {
	pub(crate) sha256: String,
	pub(crate) tree: Vec<TreeEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToolchainRecord {
	pub(crate) name: String,
	pub(crate) archive_sha256: String,
	/// `ok` for archives unpacked by this crate; otherwise the path, relative to the engine
	/// root, of the file the engine's scripts leave behind when the archive is installed.
	pub(crate) marker: String,
	/// Seeded copy of the archive under `downloads/`; empty when none was seeded.
	#[serde(default)]
	pub(crate) file: String,
	/// Size of the seeded copy; zero when none was seeded.
	#[serde(default)]
	pub(crate) size_bytes: u64,
}

impl ToolchainRecord {
	/// Path of the seeded archive relative to the engine root, when there is one.
	pub(crate) fn seeded_path(&self) -> Option<String> {
		(!self.file.is_empty()).then(|| format!("{SEED_DIR}/{}", self.file))
	}

	/// Path of the marker relative to the engine root, when the scripts leave one.
	pub(crate) fn marker_path(&self) -> Option<&str> {
		(self.marker != "ok").then_some(self.marker.as_str())
	}
}

/// Folder of the seeded archives, relative to the engine root.
pub(crate) const SEED_DIR: &str = "downloads";

/// A translator tool that must exist for the engine to be usable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToolRecord {
	pub(crate) name: String,
	pub(crate) path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EngineRefRecord {
	pub(crate) kind: String,
	pub(crate) commit: String,
	pub(crate) toolchain_manifest_sha256: String,
}

impl EngineRefRecord {
	pub(crate) fn of(r: &EngineRef) -> Self {
		Self {
			kind: r.kind.as_str().to_owned(),
			commit: r.commit.clone(),
			toolchain_manifest_sha256: r.toolchain_manifest_sha256.clone(),
		}
	}

	fn matches(&self, r: &EngineRef) -> bool {
		EngineKind::parse(&self.kind) == Some(r.kind)
			&& self.commit == r.commit
			&& self.toolchain_manifest_sha256 == r.toolchain_manifest_sha256
	}
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PreparedRecord {
	pub(crate) schema_version: u32,
	pub(crate) engine_ref: EngineRefRecord,
	pub(crate) prepared_at: String,
	pub(crate) snapshot: SnapshotRecord,
	pub(crate) toolchain: Vec<ToolchainRecord>,
	pub(crate) tools: Vec<ToolRecord>,
}

fn record_path(engine_root: &Path) -> PathBuf {
	engine_root.join(RECORD_FILE)
}

/// Reads the record; `Ok(None)` when absent.
pub(crate) fn read_record(engine_root: &Path) -> Result<Option<PreparedRecord>, EngineError> {
	let text = match fs::read_to_string(record_path(engine_root)) {
		Ok(t) => t,
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
		Err(e) => return Err(EngineError::io("reading the preparation record", &e)),
	};
	let rec: PreparedRecord = serde_json::from_str(&text)
		.map_err(|e| EngineError::NotPrepared(format!("preparation record is invalid: {e}")))?;
	if rec.schema_version != 1 {
		return Err(EngineError::NotPrepared(
			"preparation record has an unknown schema version".into(),
		));
	}
	// The record sits on disk next to untrusted build output; its paths are joined to the
	// engine root, so an absolute or climbing path would reach outside it.
	let paths = rec
		.snapshot
		.tree
		.iter()
		.map(|e| e.path.as_str())
		.chain(rec.tools.iter().map(|t| t.path.as_str()))
		.chain(
			rec.toolchain
				.iter()
				.filter_map(ToolchainRecord::marker_path),
		);
	for p in paths {
		if !is_confined_relative(p) {
			return Err(EngineError::NotPrepared(
				"preparation record names a path outside the engine root".into(),
			));
		}
	}
	// A seeded archive is a plain file name inside `downloads/`.
	if rec.toolchain.iter().any(|t| {
		!t.file.is_empty() && (t.file.contains(['/', '\\', ':']) || t.file.starts_with('.'))
	}) {
		return Err(EngineError::NotPrepared(
			"preparation record names a seeded archive outside downloads".into(),
		));
	}
	Ok(Some(rec))
}

/// A non-empty relative path made of plain names only.
fn is_confined_relative(path: &str) -> bool {
	!path.is_empty()
		&& !path
			.chars()
			.any(|c| c.is_control() || c == ':' || c == char::from(92))
		&& Path::new(path)
			.components()
			.all(|c| matches!(c, Component::Normal(_)))
}

/// Writes the record atomically.
pub(crate) fn write_record(engine_root: &Path, rec: &PreparedRecord) -> Result<(), EngineError> {
	let mut text = serde_json::to_string_pretty(rec)
		.map_err(|e| EngineError::NotPrepared(format!("record serialisation: {e}")))?;
	text.push('\n');
	let tmp = engine_root.join(format!("{RECORD_FILE}.tmp"));
	fs::write(&tmp, text).map_err(|e| EngineError::io("writing the preparation record", &e))?;
	fs::rename(&tmp, record_path(engine_root))
		.map_err(|e| EngineError::io("publishing the preparation record", &e))
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<TreeEntry>) -> Result<(), EngineError> {
	let mut entries: Vec<_> = fs::read_dir(dir)
		.map_err(|e| EngineError::io("listing the engine tree", &e))?
		.collect::<Result<_, _>>()
		.map_err(|e| EngineError::io("listing the engine tree", &e))?;
	entries.sort_by_key(fs::DirEntry::file_name);
	for entry in entries {
		let path = entry.path();
		let kind = entry
			.file_type()
			.map_err(|e| EngineError::io("inspecting the engine tree", &e))?;
		if kind.is_dir() {
			walk(root, &path, out)?;
		} else if kind.is_file() {
			let rel = path
				.strip_prefix(root)
				.map_err(|_| EngineError::Unpack("path escaped the engine root".into()))?
				.components()
				.map(|c| c.as_os_str().to_string_lossy().into_owned())
				.collect::<Vec<_>>()
				.join("/");
			if rel == RECORD_FILE || rel == DRIFT_FILE || rel == format!("{RECORD_FILE}.tmp") {
				continue;
			}
			let size_bytes = entry
				.metadata()
				.map_err(|e| EngineError::io("inspecting the engine tree", &e))?
				.len();
			let sha256 =
				sha256_file(&path).map_err(|e| EngineError::io("hashing the engine tree", &e))?;
			out.push(TreeEntry {
				path: rel,
				sha256,
				size_bytes,
			});
		}
	}
	Ok(())
}

/// Lists and hashes every regular file under `root`, in path order.
pub(crate) fn scan_tree(root: &Path) -> Result<Vec<TreeEntry>, EngineError> {
	let mut out = Vec::new();
	walk(root, root, &mut out)?;
	Ok(out)
}

/// Derives the state from the record and the file system, without hashing.
pub(crate) fn compute_status(
	engine_root: &Path,
	expected: &EngineRef,
) -> Result<EngineStatus, EngineError> {
	let make = |state, tools_ok| EngineStatus {
		state,
		engine_ref: expected.clone(),
		tools_ok,
	};
	let non_empty = fs::read_dir(engine_root).is_ok_and(|mut d| d.next().is_some());
	let partial_dir = engine_root
		.file_name()
		.map(|n| {
			let mut partial = n.to_os_string();
			partial.push(".partial");
			engine_root.with_file_name(partial)
		})
		.is_some_and(|p| p.exists());
	let rec = match read_record(engine_root) {
		Ok(Some(r)) if r.engine_ref.matches(expected) => r,
		Ok(None | Some(_)) | Err(EngineError::NotPrepared(_)) => {
			return Ok(make(
				if non_empty || partial_dir {
					EngineState::Partial
				} else {
					EngineState::NotPrepared
				},
				false,
			));
		}
		Err(e) => return Err(e),
	};
	let tools_ok = !rec.tools.is_empty()
		&& rec
			.tools
			.iter()
			.all(|t| engine_root.join(&t.path).is_file());
	if engine_root.join(DRIFT_FILE).exists() {
		return Ok(make(EngineState::Drifted, tools_ok));
	}
	for e in &rec.snapshot.tree {
		match fs::metadata(engine_root.join(&e.path)) {
			Ok(m) if m.is_file() && m.len() == e.size_bytes => {}
			_ => return Ok(make(EngineState::Drifted, tools_ok)),
		}
	}
	for t in &rec.toolchain {
		let seeded_ok = t.seeded_path().is_none_or(|p| {
			fs::metadata(engine_root.join(p)).is_ok_and(|m| m.is_file() && m.len() == t.size_bytes)
		});
		let marker_ok = t
			.marker_path()
			.is_none_or(|p| engine_root.join(p).is_file());
		if !seeded_ok || !marker_ok {
			return Ok(make(EngineState::Drifted, tools_ok));
		}
	}
	Ok(make(EngineState::Prepared, tools_ok))
}

/// Re-hashes the recorded tree, emitting one result per item.
pub(crate) fn verify_tree(
	engine_root: &Path,
	ctx: &mut RunCtx<'_>,
) -> Result<VerifyReport, EngineError> {
	let rec = read_record(engine_root)?
		.ok_or_else(|| EngineError::NotPrepared("no preparation record".into()))?;
	let mut mismatches = Vec::new();
	for e in &rec.snapshot.tree {
		if ctx.cancel.load(Ordering::SeqCst) {
			return Err(EngineError::Cancelled);
		}
		let found = sha256_file(&engine_root.join(&e.path)).ok();
		let ok = found.as_deref() == Some(e.sha256.as_str());
		ctx.sink.emit(EngineEvent::VerifyResult {
			item: e.path.clone(),
			ok,
			expected: Some(e.sha256.clone()),
			found,
		});
		if !ok {
			mismatches.push(e.path.clone());
		}
	}
	for t in &rec.tools {
		let ok = engine_root.join(&t.path).is_file();
		ctx.sink.emit(EngineEvent::VerifyResult {
			item: format!("tool:{}", t.name),
			ok,
			expected: None,
			found: None,
		});
		if !ok {
			mismatches.push(format!("tool:{}", t.name));
		}
	}
	for t in &rec.toolchain {
		if ctx.cancel.load(Ordering::SeqCst) {
			return Err(EngineError::Cancelled);
		}
		if let Some(seeded) = t.seeded_path() {
			let found = hash_if_plain(&engine_root.join(seeded), ctx.cancel)?;
			let ok = found.as_deref() == Some(t.archive_sha256.as_str());
			let item = format!("archive:{}", t.name);
			ctx.sink.emit(EngineEvent::VerifyResult {
				item: item.clone(),
				ok,
				expected: Some(t.archive_sha256.clone()),
				found,
			});
			if !ok {
				mismatches.push(item);
			}
		}
		if let Some(marker) = t.marker_path() {
			let ok = engine_root.join(marker).is_file();
			let item = format!("marker:{}", t.name);
			ctx.sink.emit(EngineEvent::VerifyResult {
				item: item.clone(),
				ok,
				expected: None,
				found: None,
			});
			if !ok {
				mismatches.push(item);
			}
		}
	}
	let drift = engine_root.join(DRIFT_FILE);
	if mismatches.is_empty() {
		match fs::remove_file(&drift) {
			Ok(()) => {}
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
			Err(e) => return Err(EngineError::io("clearing the drift marker", &e)),
		}
	} else {
		fs::write(&drift, "drifted\n")
			.map_err(|e| EngineError::io("writing the drift marker", &e))?;
	}
	Ok(VerifyReport {
		ok: mismatches.is_empty(),
		mismatches,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn rref() -> EngineRef {
		EngineRef::new(EngineKind::NativeRecomp, &"a".repeat(40), &"b".repeat(64)).unwrap()
	}

	#[test]
	fn an_unreadable_record_is_a_not_prepared_error() {
		let dir = tempfile::tempdir().unwrap();
		fs::write(record_path(dir.path()), "{ not json").unwrap();
		assert_eq!(
			read_record(dir.path()).unwrap_err().code(),
			Some("RF-ENGINE-001")
		);
		// The state degrades to Partial instead of failing.
		let st = compute_status(dir.path(), &rref()).unwrap();
		assert_eq!(st.state, EngineState::Partial);
	}

	fn record_with(tree_path: &str, tool_path: &str) -> PreparedRecord {
		PreparedRecord {
			schema_version: 1,
			engine_ref: EngineRefRecord::of(&rref()),
			prepared_at: "2026-01-01T00:00:00Z".into(),
			snapshot: SnapshotRecord {
				sha256: "0".repeat(64),
				tree: vec![TreeEntry {
					path: tree_path.into(),
					sha256: "0".repeat(64),
					size_bytes: 0,
				}],
			},
			toolchain: Vec::new(),
			tools: vec![ToolRecord {
				name: "t".into(),
				path: tool_path.into(),
			}],
		}
	}

	#[test]
	fn a_record_with_paths_outside_the_engine_root_is_refused() {
		let dir = tempfile::tempdir().unwrap();
		write_record(dir.path(), &record_with("scripts/port.sh", "tools/bin/t")).unwrap();
		assert!(read_record(dir.path()).unwrap().is_some());
		for bad in [
			"../x",
			"a/../../x",
			"/etc/passwd",
			"C:/x",
			"a\\..\\b",
			"",
			"./x",
		] {
			for rec in [record_with(bad, "ok/t"), record_with("ok/f", bad)] {
				write_record(dir.path(), &rec).unwrap();
				assert_eq!(
					read_record(dir.path()).unwrap_err().code(),
					Some("RF-ENGINE-001"),
					"{bad:?}"
				);
				// Status degrades instead of touching the path.
				let st = compute_status(dir.path(), &rref()).unwrap();
				assert_eq!(st.state, EngineState::Partial);
			}
		}
	}

	/// Sets the cancel flag shortly after the event that comes before the archive is hashed.
	struct CancelSoon(std::sync::Arc<std::sync::atomic::AtomicBool>);

	impl crate::events::EngineEventSink for CancelSoon {
		fn emit(&self, event: EngineEvent) {
			if matches!(&event, EngineEvent::VerifyResult { item, .. } if item == "tool:t") {
				let cancel = self.0.clone();
				std::thread::spawn(move || {
					std::thread::sleep(std::time::Duration::from_millis(20));
					cancel.store(true, Ordering::SeqCst);
				});
			}
		}
	}

	/// A cancel is not a damaged archive. If the cancel comes too late the check just passes,
	/// so a slow computer cannot make this test fail.
	#[test]
	fn a_cancel_while_an_archive_is_hashed_does_not_mark_the_engine_as_drifted() {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path();
		fs::create_dir_all(root.join(SEED_DIR)).unwrap();
		let archive = root.join(SEED_DIR).join("a.zip");
		fs::write(&archive, vec![7_u8; 64 << 20]).unwrap();
		fs::write(root.join("f"), b"x").unwrap();
		let mut rec = record_with("f", "f");
		rec.snapshot.tree[0].sha256 = sha256_file(&root.join("f")).unwrap();
		rec.snapshot.tree[0].size_bytes = 1;
		rec.toolchain.push(ToolchainRecord {
			name: "a".into(),
			archive_sha256: sha256_file(&archive).unwrap(),
			marker: "ok".into(),
			file: "a.zip".into(),
			size_bytes: 64 << 20,
		});
		write_record(root, &rec).unwrap();
		let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
		let sink = CancelSoon(cancel.clone());
		let mut ctx = RunCtx {
			sink: &sink,
			cancel: &cancel,
			offline: true,
		};
		let result = verify_tree(root, &mut ctx);
		assert!(
			!root.join(DRIFT_FILE).exists(),
			"a cancel marked the engine as drifted"
		);
		match result {
			Err(EngineError::Cancelled) => {}
			Ok(report) => assert!(report.ok, "{:?}", report.mismatches),
			Err(e) => panic!("{e}"),
		}
	}

	#[test]
	fn an_empty_or_missing_directory_is_not_prepared() {
		let dir = tempfile::tempdir().unwrap();
		let missing = dir.path().join("missing");
		assert_eq!(
			compute_status(&missing, &rref()).unwrap().state,
			EngineState::NotPrepared
		);
		assert_eq!(
			compute_status(dir.path(), &rref()).unwrap().state,
			EngineState::NotPrepared
		);
	}

	#[test]
	fn scan_lists_files_in_path_order_with_slashes() {
		let dir = tempfile::tempdir().unwrap();
		fs::create_dir_all(dir.path().join("b dir")).unwrap();
		fs::write(dir.path().join("b dir").join("x"), b"1").unwrap();
		fs::write(dir.path().join("a"), b"22").unwrap();
		fs::write(dir.path().join(RECORD_FILE), b"ignored").unwrap();
		let tree = scan_tree(dir.path()).unwrap();
		let paths: Vec<_> = tree.iter().map(|e| e.path.as_str()).collect();
		assert_eq!(paths, ["a", "b dir/x"]);
		assert_eq!(tree[0].size_bytes, 2);
	}
}
