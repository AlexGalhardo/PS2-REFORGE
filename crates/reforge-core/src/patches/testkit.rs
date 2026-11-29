//! Shared fixtures of the unit tests of the patch store: a data directory with one synthetic
//! game, and source files built from test code.

use std::fs;
use std::path::PathBuf;

use reforgeon_disc::GameId;

use crate::records::{BootExecutable, IdentityRecord, ImageInfo};
use crate::schema::Extra;
use crate::{Core, CoreOptions};

pub(crate) struct Env {
	pub _dir: tempfile::TempDir,
	pub core: Core,
	pub id: GameId,
	pub source_dir: PathBuf,
}

pub(crate) fn identity(game: &str, disc_version: Option<&str>) -> IdentityRecord {
	IdentityRecord {
		schema_version: 1,
		game_id: game.to_owned(),
		region: "NTSC-U".to_owned(),
		disc_version: disc_version.map(str::to_owned),
		media: "dvd".to_owned(),
		boot_executable: BootExecutable {
			name: "SLUS_216.72".to_owned(),
			size_bytes: 1024,
		},
		video_mode: None,
		image: ImageInfo {
			format: "iso".to_owned(),
			size_bytes: 4096,
			sha256: "a".repeat(64),
		},
		identified_at: "2026-11-28T12:00:00Z".to_owned(),
		tool_version: "0.1.0".to_owned(),
		serial_raw: None,
		volume_id: None,
		extra: Extra::new(),
	}
}

/// A core over a temporary data directory that holds game `SLUS-21672` at disc version 1.00.
pub(crate) fn env() -> Env {
	env_with(false)
}

/// Like [`env`] with `--offline` set.
pub(crate) fn env_offline() -> Env {
	env_with(true)
}

fn env_with(offline: bool) -> Env {
	let dir = tempfile::tempdir().expect("tempdir");
	let core = Core::open(CoreOptions {
		data_dir: dir.path().join("data"),
		offline,
	})
	.expect("open");
	let id = GameId::new("SLUS-21672").expect("id");
	core.library()
		.add(&identity("SLUS-21672", Some("1.00")), "/x/a.iso")
		.expect("add game");
	let source_dir = dir.path().join("user files");
	fs::create_dir_all(&source_dir).expect("dir");
	Env {
		_dir: dir,
		core,
		id,
		source_dir,
	}
}

/// Writes `bytes` as `name` under the user's folder and returns its path.
pub(crate) fn source(env: &Env, name: &str, bytes: &[u8]) -> PathBuf {
	let path = env.source_dir.join(name);
	fs::write(&path, bytes).expect("write");
	path
}
