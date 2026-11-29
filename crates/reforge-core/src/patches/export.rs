//! Exporting a stored patch to a new file (EPIC-011 TASK-178).
//!
//! Order: screen the destination path, refuse a link or reparse point as its parent, require
//! the parent to be a directory, re-verify the stored file against its record, then create
//! the destination with create-new semantics, so an existing file or link is never
//! overwritten or followed. A partial file is removed on failure.
//!
//! Residual: between the parent check and the create, the parent can be swapped for a link by
//! a process with write access to the user's own folders; closing it needs no-follow open
//! flags that the no-`unsafe` rule and the dependency list do not allow.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

use reforgeon_disc::GameId;

use super::index::PatchIndex;
use super::name::{collision_key, normalize_patch_name};
use super::store::{not_found, rejected};
use super::validate::sha256_hex;
use super::{MAX_PATCH_BYTES, PatchesApi};
use crate::error::{CoreError, ErrorCode};
use crate::scan::is_link;
use crate::schema::read_regular_capped;
use crate::user_path::{PathUse, screen};

fn export_refused(detail: &str) -> CoreError {
	CoreError::library(
		ErrorCode::PATCH_EXPORT_EXISTS,
		"the export destination cannot be used",
	)
	.with_detail(detail)
}

impl PatchesApi<'_> {
	/// Copies the stored patch to `destination`, which shall not exist. Returns the bytes
	/// written.
	///
	/// # Errors
	/// `RF-LIB-001` for an unknown game; `RF-PATCH-001` for a name that breaks the name rule;
	/// `RF-PATCH-002` when the patch is not stored; `RF-PATCH-006` when the stored file is
	/// missing or no longer matches its record; `RF-PATCH-005` when the destination path is
	/// refused, its directory is missing or a link, or the destination exists; `RF-IO-*`.
	pub fn export(&self, id: &GameId, name: &str, destination: &Path) -> Result<u64, CoreError> {
		self.export_with(id, name, destination, &|| Ok(()))
	}

	/// [`PatchesApi::export`] with a fault hook that runs after the destination is created,
	/// for tests of the partial-file clean-up.
	pub(crate) fn export_with(
		&self,
		id: &GameId,
		name: &str,
		destination: &Path,
		after_create: &dyn Fn() -> io::Result<()>,
	) -> Result<u64, CoreError> {
		let name = normalize_patch_name(name).map_err(|why| rejected(None, &why))?;
		self.services.library.get(id)?;
		let index = PatchIndex::load(&self.index_path(id))?;
		let key = collision_key(&name);
		let record = index
			.patches
			.iter()
			.find(|r| collision_key(&r.name) == key)
			.ok_or_else(not_found)?;

		let absolute = screen(destination, PathUse::Create, ErrorCode::PATCH_EXPORT_EXISTS)?;
		let parent = absolute
			.parent()
			.ok_or_else(|| export_refused("the destination has no directory"))?;
		match fs::symlink_metadata(parent) {
			Ok(meta) if is_link(&meta) => {
				return Err(export_refused("the destination directory is a link"));
			}
			Ok(meta) if meta.is_dir() => {}
			_ => return Err(export_refused("the destination directory does not exist")),
		}

		let stored = self.patch_path(id, &record.name)?;
		let Ok(bytes) = read_regular_capped(&stored, MAX_PATCH_BYTES) else {
			return Err(not_exportable("missing or not a regular file"));
		};
		if bytes.len() as u64 != record.size_bytes || sha256_hex(&bytes) != record.sha256 {
			return Err(not_exportable("changed on disk"));
		}

		let mut file = match OpenOptions::new()
			.write(true)
			.create_new(true)
			.open(&absolute)
		{
			Ok(file) => file,
			Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
				return Err(export_refused("the destination already exists"));
			}
			Err(e) => return Err(CoreError::from_io(&e, "create export file")),
		};
		let written = after_create()
			.and_then(|()| file.write_all(&bytes))
			.and_then(|()| file.sync_all());
		drop(file);
		if let Err(e) = written {
			let _ = fs::remove_file(&absolute);
			return Err(CoreError::from_io(&e, "write export file"));
		}
		Ok(bytes.len() as u64)
	}
}

fn not_exportable(detail: &str) -> CoreError {
	CoreError::library(
		ErrorCode::PATCH_NOT_ENABLEABLE,
		"the stored patch cannot be exported",
	)
	.with_detail(detail)
}

#[cfg(test)]
mod tests {
	use std::path::PathBuf;

	use super::*;
	use crate::HasErrorCode;
	use crate::patches::NewPatch;
	use crate::patches::testkit::{Env, env, source};

	fn add(env: &Env, name: &str, bytes: &[u8]) {
		let path = source(env, name, bytes);
		env.core
			.patches()
			.add(&env.id, &path, NewPatch::default())
			.expect("add");
	}

	fn code<T>(r: Result<T, CoreError>) -> Option<&'static str> {
		r.err().and_then(|e| e.code())
	}

	fn out_dir(env: &Env) -> PathBuf {
		let dir = env.source_dir.join("out");
		fs::create_dir_all(&dir).expect("dir");
		dir
	}

	#[test]
	fn the_export_is_byte_identical_and_reports_the_size() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\r\ntwo\n");
		let dest = out_dir(&env).join("copy.pnach");
		let n = env
			.core
			.patches()
			.export(&env.id, "synthetic-a.pnach", &dest)
			.expect("export");
		assert_eq!(n, 9);
		assert_eq!(fs::read(&dest).expect("read"), b"one\r\ntwo\n");
	}

	#[test]
	fn an_existing_destination_is_refused_and_left_unchanged() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let dest = out_dir(&env).join("copy.pnach");
		fs::write(&dest, b"mine\n").expect("existing");
		let e = env
			.core
			.patches()
			.export(&env.id, "synthetic-a.pnach", &dest)
			.expect_err("exists");
		assert_eq!(e.code(), Some("RF-PATCH-005"));
		assert_eq!(fs::read(&dest).expect("read"), b"mine\n");
	}

	#[test]
	fn a_missing_or_non_directory_parent_is_refused() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let patches = env.core.patches();
		let missing = out_dir(&env).join("nope").join("copy.pnach");
		assert_eq!(
			code(patches.export(&env.id, "synthetic-a.pnach", &missing)),
			Some("RF-PATCH-005")
		);
		let file = out_dir(&env).join("plain");
		fs::write(&file, b"x").expect("file");
		assert_eq!(
			code(patches.export(&env.id, "synthetic-a.pnach", &file.join("copy.pnach"))),
			Some("RF-PATCH-005")
		);
	}

	#[test]
	fn a_changed_or_missing_stored_file_refuses_the_export() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		add(&env, "synthetic-b.pnach", b"two\n");
		let dir = env.core.layout().patches_dir(&env.id);
		fs::write(dir.join("synthetic-a.pnach"), b"ONE\n").expect("tamper");
		fs::remove_file(dir.join("synthetic-b.pnach")).expect("delete");
		let out = out_dir(&env);
		let patches = env.core.patches();
		assert_eq!(
			code(patches.export(&env.id, "synthetic-a.pnach", &out.join("a.pnach"))),
			Some("RF-PATCH-006")
		);
		assert_eq!(
			code(patches.export(&env.id, "synthetic-b.pnach", &out.join("b.pnach"))),
			Some("RF-PATCH-006")
		);
		assert!(!out.join("a.pnach").exists());
		assert_eq!(
			code(patches.export(&env.id, "synthetic-zzz.pnach", &out.join("c.pnach"))),
			Some("RF-PATCH-002")
		);
	}

	#[test]
	fn a_failure_after_the_create_removes_the_partial_file() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let dest = out_dir(&env).join("copy.pnach");
		let e = env
			.core
			.patches()
			.export_with(&env.id, "synthetic-a.pnach", &dest, &|| {
				Err(io::Error::other("injected fault"))
			})
			.expect_err("injected");
		assert_eq!(e.code(), Some("RF-IO-001"));
		assert!(!dest.exists());
	}

	#[cfg(windows)]
	#[test]
	fn the_windows_screening_corpus_is_refused_as_a_destination() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let bs = |t: &str| PathBuf::from(t.replace('~', "\u{5c}"));
		let stream = out_dir(&env).join("existing.txt:s");
		let mut corpus = vec![
			bs("~??~C:~x"),
			bs("~~??~C:~x"),
			bs("~??~UNC~h~s~x"),
			bs("~~?~UNC~h~s~x"),
			PathBuf::from("//?/UNC/h/s/x"),
			bs("~/?~UNC~h~s"),
			bs("~~?~GLOBALROOT~Device~Mup~h~s~x"),
			bs("~~.~C:~x"),
			bs("~~.~pipe~x"),
			bs("~~h~s~x"),
			PathBuf::from("NUL"),
			bs("~~?~C:"),
			bs("~~?~C:~"),
			bs("~~?~C:~a~..~b"),
			bs("~~?~C:~.~x"),
			bs("C:~dir~CON"),
			bs("C:~dir~nul.txt"),
			bs("C:~di:r~x"),
			out_dir(&env).join("a?b.pnach"),
			out_dir(&env).join("a*b.pnach"),
			stream,
		];
		let verbatim = format!("{}{}", r"\\?\", out_dir(&env).display());
		corpus.push(PathBuf::from(
			format!("{verbatim}~name.pnach.").replace('~', "\u{5c}"),
		));
		corpus.push(PathBuf::from(
			format!("{verbatim}~name.pnach ").replace('~', "\u{5c}"),
		));
		for dest in corpus {
			let e = env
				.core
				.patches()
				.export(&env.id, "synthetic-a.pnach", &dest)
				.expect_err("refused");
			assert_eq!(e.code(), Some("RF-PATCH-005"), "{dest:?}");
		}
		let entries = fs::read_dir(out_dir(&env)).expect("dir").count();
		assert_eq!(entries, 0, "nothing was created");
	}

	#[cfg(windows)]
	#[test]
	fn a_verbatim_local_destination_is_accepted() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let dest = out_dir(&env).join("copy.pnach");
		let verbatim = PathBuf::from(format!("{}{}", r"\\?\", dest.display()));
		let n = env
			.core
			.patches()
			.export(&env.id, "synthetic-a.pnach", &verbatim)
			.expect("export");
		assert_eq!(n, 4);
	}

	#[cfg(unix)]
	#[test]
	fn a_link_at_the_destination_or_as_its_directory_is_refused() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let out = out_dir(&env);
		let target = out.join("target.txt");
		fs::write(&target, b"mine\n").expect("target");
		let link = out.join("link.pnach");
		std::os::unix::fs::symlink(&target, &link).expect("symlink");
		let patches = env.core.patches();
		assert_eq!(
			code(patches.export(&env.id, "synthetic-a.pnach", &link)),
			Some("RF-PATCH-005")
		);
		assert_eq!(fs::read(&target).expect("read"), b"mine\n");
		let dangling = out.join("dangling.pnach");
		std::os::unix::fs::symlink(out.join("nowhere"), &dangling).expect("symlink");
		assert_eq!(
			code(patches.export(&env.id, "synthetic-a.pnach", &dangling)),
			Some("RF-PATCH-005")
		);
		assert!(!out.join("nowhere").exists());
		let real = out.join("real");
		fs::create_dir(&real).expect("dir");
		let dir_link = out.join("dirlink");
		std::os::unix::fs::symlink(&real, &dir_link).expect("symlink");
		assert_eq!(
			code(patches.export(&env.id, "synthetic-a.pnach", &dir_link.join("x.pnach"))),
			Some("RF-PATCH-005")
		);
	}

	#[cfg(windows)]
	#[test]
	fn a_junction_as_the_destination_directory_is_refused_when_one_can_be_made() {
		let env = env();
		add(&env, "synthetic-a.pnach", b"one\n");
		let out = out_dir(&env);
		let real = out.join("real");
		fs::create_dir(&real).expect("dir");
		let junction = out.join("junction");
		let made = crate::test_links::try_dir_link(&real, &junction);
		if crate::test_links::link_made_or_skip(made) {
			let e = env
				.core
				.patches()
				.export(&env.id, "synthetic-a.pnach", &junction.join("x.pnach"))
				.expect_err("link");
			assert_eq!(e.code(), Some("RF-PATCH-005"));
			assert!(!real.join("x.pnach").exists());
		}
	}
}
