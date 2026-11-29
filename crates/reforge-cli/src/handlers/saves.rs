//! The `saves` command group (EPIC-010). Every name that came from disk or from the user passes
//! through `human::sanitize`, directly or through the table helper; no path other than the one
//! the user typed is ever printed.

use std::fmt::Write as _;

use serde_json::Value;

use super::Rendered;
use crate::backend::{Backend, BackendError};
use crate::render::human;

fn text(value: &Value) -> String {
	value.as_str().map_or_else(|| "-".to_owned(), str::to_owned)
}

fn size(value: &Value) -> String {
	value
		.as_u64()
		.map_or_else(|| "-".to_owned(), human::format_size)
}

fn id_list(value: &Value) -> String {
	let ids: Vec<String> = value
		.as_array()
		.map_or(&[][..], Vec::as_slice)
		.iter()
		.map(text)
		.collect();
	ids.join(", ")
}

fn note_of(entry: &Value) -> String {
	if entry["damaged"].as_bool() == Some(true) {
		return "damaged".to_owned();
	}
	let backup = &entry["backup"];
	let mut parts = Vec::new();
	if let Some(reason) = backup["reason"].as_str() {
		parts.push(reason.to_owned());
	}
	if let Some(build) = backup["build_id"].as_str() {
		parts.push(build.to_owned());
	}
	parts.join(", ")
}

/// `saves list <GameId>`.
///
/// # Errors
/// The backend's error.
pub fn list(backend: &dyn Backend, game: &str) -> Result<Rendered, BackendError> {
	let data = backend.saves_list(game)?;
	let entries = data["entries"].as_array().map_or(&[][..], Vec::as_slice);
	let mut out = String::new();
	if entries.is_empty() {
		out.push_str("No save files and no backups.\n");
	} else {
		let rows: Vec<Vec<String>> = entries
			.iter()
			.map(|e| {
				vec![
					text(&e["kind"]),
					text(&e["name"]),
					size(&e["size"]),
					text(&e["modified_at"]),
					note_of(e),
				]
			})
			.collect();
		out.push_str(&human::table(
			&["KIND", "NAME", "SIZE", "MODIFIED", "NOTE"],
			&rows,
		));
	}
	if let Some(n) = data["skipped"].as_u64().filter(|n| *n > 0) {
		let _ = writeln!(
			out,
			"{n} other entries were left out (links, special files, temporary files, reserved names)."
		);
	}
	if data["truncated"].as_bool() == Some(true) {
		out.push_str("The listing stopped at the scan limit; more entries exist.\n");
	}
	out.push_str("Quick saves: unavailable.\n");
	Ok(Rendered {
		data,
		text: out,
		exit_code: 0,
	})
}

/// `saves backup <GameId>`.
///
/// # Errors
/// The backend's error.
pub fn backup(backend: &dyn Backend, game: &str) -> Result<Rendered, BackendError> {
	let data = backend.saves_backup(game)?;
	let count = data["files"].as_array().map_or(0, Vec::len);
	let mut out = format!(
		"Backed up {count} file(s) as {}.\n",
		human::sanitize(&text(&data["backup_id"]))
	);
	let pruned = id_list(&data["pruned"]);
	if !pruned.is_empty() {
		let _ = writeln!(out, "Removed older backups: {}.", human::sanitize(&pruned));
	}
	Ok(Rendered {
		data,
		text: out,
		exit_code: 0,
	})
}

/// `saves export <GameId> <name> <destination> [--overwrite]`.
///
/// # Errors
/// The backend's error.
pub fn export(
	backend: &dyn Backend,
	game: &str,
	name: &str,
	destination: &str,
	overwrite: bool,
) -> Result<Rendered, BackendError> {
	let data = backend.saves_export(game, name, destination, overwrite)?;
	let out = format!(
		"Exported {} ({}) to {}\n",
		human::sanitize(&text(&data["name"])),
		size(&data["size"]),
		human::sanitize(destination)
	);
	Ok(Rendered {
		data,
		text: out,
		exit_code: 0,
	})
}

/// `saves import <GameId> <source>`.
///
/// # Errors
/// The backend's error.
pub fn import(backend: &dyn Backend, game: &str, source: &str) -> Result<Rendered, BackendError> {
	let data = backend.saves_import(game, source)?;
	let mut out = format!(
		"Replaced {} with {} ({}).\n",
		human::sanitize(&text(&data["name"])),
		human::sanitize(source),
		size(&data["size"])
	);
	match data["previous_backup"].as_str() {
		Some(id) => {
			let _ = writeln!(
				out,
				"The previous files were backed up as {}.",
				human::sanitize(id)
			);
		}
		None => out.push_str("There was no previous card, so no backup was made.\n"),
	}
	let pruned = id_list(&data["pruned"]);
	if !pruned.is_empty() {
		let _ = writeln!(out, "Removed older backups: {}.", human::sanitize(&pruned));
	}
	Ok(Rendered {
		data,
		text: out,
		exit_code: 0,
	})
}

/// `saves restore <GameId> <BackupId> --yes`.
///
/// # Errors
/// The backend's error.
pub fn restore(backend: &dyn Backend, game: &str, backup: &str) -> Result<Rendered, BackendError> {
	let data = backend.saves_restore(game, backup)?;
	let restored = id_list(&data["restored"]);
	let mut out = format!(
		"Restored backup {}: {}.\n",
		human::sanitize(&text(&data["backup_id"])),
		human::sanitize(&restored)
	);
	let kept = id_list(&data["kept"]);
	if !kept.is_empty() {
		let _ = writeln!(
			out,
			"Left in place, not part of the backup: {}.",
			human::sanitize(&kept)
		);
	}
	match data["previous_backup"].as_str() {
		Some(id) => {
			let _ = writeln!(
				out,
				"The files before the restore were backed up as {}; restore that backup to go back.",
				human::sanitize(id)
			);
		}
		None => out.push_str("There were no files to back up before the restore.\n"),
	}
	let pruned = id_list(&data["pruned"]);
	if !pruned.is_empty() {
		let _ = writeln!(out, "Removed older backups: {}.", human::sanitize(&pruned));
	}
	Ok(Rendered {
		data,
		text: out,
		exit_code: 0,
	})
}

/// `saves delete <GameId> <name> --yes`.
///
/// # Errors
/// The backend's error.
pub fn delete(backend: &dyn Backend, game: &str, name: &str) -> Result<Rendered, BackendError> {
	let data = backend.saves_delete(game, name)?;
	let deleted = human::sanitize(&text(&data["deleted"]));
	let out = match data["backup"].as_str() {
		Some(id) => format!(
			"Deleted {deleted}. It was backed up first as {}.\n",
			human::sanitize(id)
		),
		None if deleted.starts_with("backups/") => format!("Deleted {deleted}.\n"),
		None => {
			format!("Deleted {deleted}. No backup was made (the file is over the size limit).\n")
		}
	};
	Ok(Rendered {
		data,
		text: out,
		exit_code: 0,
	})
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;
	use crate::backend::{Backend, ConfigEntryView, DoctorView};
	use reforgeon_core::GameId;

	struct Fake {
		doc: Value,
	}

	impl Backend for Fake {
		fn config_get(&self, _: &str, _: Option<&GameId>) -> Result<ConfigEntryView, BackendError> {
			Err(BackendError::usage("unused", None))
		}
		fn config_set(
			&self,
			_: &str,
			_: &str,
			_: Option<&GameId>,
		) -> Result<ConfigEntryView, BackendError> {
			Err(BackendError::usage("unused", None))
		}
		fn config_unset(
			&self,
			_: &str,
			_: Option<&GameId>,
		) -> Result<ConfigEntryView, BackendError> {
			Err(BackendError::usage("unused", None))
		}
		fn config_list(&self, _: Option<&GameId>) -> Result<Vec<ConfigEntryView>, BackendError> {
			Err(BackendError::usage("unused", None))
		}
		fn doctor(&self) -> Result<DoctorView, BackendError> {
			Err(BackendError::usage("unused", None))
		}
		crate::backend::unused_documents!();
		fn saves_list(&self, _: &str) -> Result<Value, BackendError> {
			Ok(self.doc.clone())
		}
		fn saves_backup(&self, _: &str) -> Result<Value, BackendError> {
			Ok(self.doc.clone())
		}
		fn saves_export(&self, _: &str, _: &str, _: &str, _: bool) -> Result<Value, BackendError> {
			Ok(self.doc.clone())
		}
		fn saves_import(&self, _: &str, _: &str) -> Result<Value, BackendError> {
			Ok(self.doc.clone())
		}
		fn saves_restore(&self, _: &str, _: &str) -> Result<Value, BackendError> {
			Ok(self.doc.clone())
		}
		fn saves_delete(&self, _: &str, _: &str) -> Result<Value, BackendError> {
			Ok(self.doc.clone())
		}
		crate::backend::unused_jobs!();
	}

	#[test]
	fn the_listing_is_a_table_with_the_notes_and_the_quick_save_line() {
		let fake = Fake {
			doc: json!({
				"game_id": "SLUS-21672",
				"quick_saves": "unavailable",
				"entries": [
					{ "kind": "card", "name": "card.ps2", "size": 8192,
					  "modified_at": "2026-11-28T12:00:00Z", "backup": null, "damaged": false },
					{ "kind": "backup", "name": "backups/20261128T120000Z", "size": 8192,
					  "modified_at": "2026-11-28T12:00:00Z", "damaged": false,
					  "backup": { "id": "20261128T120000Z", "reason": "pre-run",
								  "created_at": "2026-11-28T12:00:00Z", "build_id": "bld-1", "files": 1 } },
					{ "kind": "backup", "name": "backups/20261127T120000Z", "size": 0,
					  "modified_at": null, "damaged": true,
					  "backup": { "id": "20261127T120000Z", "reason": null,
								  "created_at": null, "build_id": null, "files": 0 } }
				],
				"skipped": 2,
				"truncated": true
			}),
		};
		let out = list(&fake, "SLUS-21672").expect("list");
		assert!(out.text.contains("KIND"));
		assert!(out.text.contains("8.0 KiB"));
		assert!(out.text.contains("pre-run, bld-1"));
		assert!(out.text.contains("damaged"));
		assert!(out.text.contains("2 other entries were left out"));
		assert!(out.text.contains("stopped at the scan limit"));
		assert!(out.text.ends_with("Quick saves: unavailable.\n"));
		assert_eq!(out.data["entries"][1]["backup"]["reason"], "pre-run");
	}

	#[test]
	fn an_empty_listing_says_so() {
		let fake = Fake {
			doc: json!({ "entries": [], "skipped": 0, "truncated": false }),
		};
		assert!(
			list(&fake, "SLUS-21672")
				.expect("list")
				.text
				.starts_with("No save files and no backups.")
		);
	}

	#[test]
	fn hostile_names_never_reach_the_terminal_raw() {
		let fake = Fake {
			doc: json!({ "entries": [{ "kind": "other", "name": "bad\u{1b}[31m\u{202e}name",
				"size": 1, "modified_at": null, "backup": null, "damaged": false }],
				"skipped": 0, "truncated": false }),
		};
		let out = list(&fake, "SLUS-21672").expect("list");
		assert!(!out.text.contains('\u{1b}'));
		assert!(!out.text.contains('\u{202e}'));
	}

	#[test]
	fn each_result_names_what_happened() {
		let backup_doc = json!({ "backup_id": "20261128T120000Z", "files": [{}, {}],
			"pruned": ["20260101T000000Z"] });
		let made = backup(&Fake { doc: backup_doc }, "SLUS-21672").expect("backup");
		assert!(
			made.text
				.contains("Backed up 2 file(s) as 20261128T120000Z.")
		);
		assert!(
			made.text
				.contains("Removed older backups: 20260101T000000Z.")
		);

		let export_doc = json!({ "name": "card.ps2", "size": 2048 });
		let exported = export(
			&Fake { doc: export_doc },
			"SLUS-21672",
			"card.ps2",
			"out.ps2",
			false,
		)
		.expect("export");
		assert_eq!(exported.text, "Exported card.ps2 (2.0 KiB) to out.ps2\n");

		let with = json!({ "name": "card.ps2", "size": 1024, "previous_backup": "20261128T120000Z",
			"pruned": [] });
		let imported = import(&Fake { doc: with }, "SLUS-21672", "in.bin").expect("import");
		assert!(imported.text.contains("backed up as 20261128T120000Z"));
		let without =
			json!({ "name": "card.ps2", "size": 1024, "previous_backup": null, "pruned": [] });
		let imported = import(&Fake { doc: without }, "SLUS-21672", "in.bin").expect("import");
		assert!(imported.text.contains("no backup was made"));

		let restore_doc = json!({ "backup_id": "20261128T120000Z", "restored": ["card.ps2"],
			"kept": ["side.bin"], "previous_backup": "20261128T120001Z", "pruned": [] });
		let restored =
			restore(&Fake { doc: restore_doc }, "SLUS-21672", "20261128T120000Z").expect("restore");
		assert!(
			restored
				.text
				.contains("Restored backup 20261128T120000Z: card.ps2.")
		);
		assert!(restored.text.contains("side.bin"));
		assert!(restored.text.contains("restore that backup to go back"));

		let file = json!({ "deleted": "card.ps2", "backup": "20261128T120000Z" });
		let deleted = delete(&Fake { doc: file }, "SLUS-21672", "card.ps2").expect("delete");
		assert!(deleted.text.contains("backed up first as 20261128T120000Z"));
		let big = json!({ "deleted": "huge.bin", "backup": null });
		assert!(
			delete(&Fake { doc: big }, "SLUS-21672", "huge.bin")
				.expect("delete")
				.text
				.contains("No backup was made")
		);
		let gone = json!({ "deleted": "backups/20261128T120000Z", "backup": null });
		assert_eq!(
			delete(
				&Fake { doc: gone },
				"SLUS-21672",
				"backups/20261128T120000Z"
			)
			.expect("delete")
			.text,
			"Deleted backups/20261128T120000Z.\n"
		);
	}
}
