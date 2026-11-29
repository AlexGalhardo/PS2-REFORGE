//! A synthetic data directory, pin and archives for script-driven `prepare` tests.
//!
//! The "scripts" are the `reforgeon-fake-engine` binary: it records its arguments and creates
//! the markers and files the real scripts leave. No real PowerShell, bash, curl or tar runs.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use reforgeon_engine::test_support::{CollectingSink, DirExtractor, fake_archive, sha256_hex};
use reforgeon_engine::{
	EngineDirs, EngineError, EngineEvent, EngineStatus, Extractor, FileSource, NativeRecompEngine,
	PinSet, PortScriptLauncher, PrepareRequest, RunCtx, SetupScripts,
};

pub const COMMIT: &str = "955a125621343c5dfbb08d3e9724fea4d6bfb299";
pub const NAMES: [&str; 9] = [
	"llvm-mingw",
	"cmake",
	"ninja",
	"python",
	"mingit",
	"busybox",
	"wgpu-native",
	"sdl2",
	"dxc",
];
pub const LIBRARIES: [&str; 3] = [
	"third_party/wgpu-native/lib/libwgpu_native.a",
	"third_party/sdl2/lib/libSDL2.dll.a",
	"third_party/dxc/dxcompiler.dll",
];
const PROBES: [&str; 6] = [
	"bin/clang++.exe",
	"bin/cmake.exe",
	"ninja.exe",
	"python.exe",
	"usr/bin/sh.exe",
	"busybox.exe",
];

pub struct CountingExtractor(pub DirExtractor, pub Arc<AtomicUsize>);

impl Extractor for CountingExtractor {
	fn list(
		&self,
		archive: &std::path::Path,
		cancel: &AtomicBool,
	) -> Result<Vec<String>, EngineError> {
		self.0.list(archive, cancel)
	}
	fn extract(
		&self,
		archive: &std::path::Path,
		dest: &std::path::Path,
		cancel: &AtomicBool,
	) -> Result<(), EngineError> {
		self.1.fetch_add(1, Ordering::SeqCst);
		self.0.extract(archive, dest, cancel)
	}
}

pub struct World {
	pub _dir: tempfile::TempDir,
	pub dirs: EngineDirs,
	pub artifacts: PathBuf,
	pub pins: PinSet,
	pub extracts: Arc<AtomicUsize>,
}

pub fn archive_bytes(name: &str) -> Vec<u8> {
	format!("synthetic archive of {name}\n")
		.repeat(8)
		.into_bytes()
}

pub fn file_of(name: &str) -> String {
	format!("{name}.zip")
}

/// `mode` is written to the snapshot as `fake-script-mode` (empty means success).
pub fn world(mode: &str) -> World {
	let dir = tempfile::tempdir().expect("tempdir");
	let data = dir.path().join("data dir \u{e9}");
	let artifacts = dir.path().join("artifacts");
	fs::create_dir_all(&artifacts).expect("artifacts");
	let mut plan = String::new();
	let mut seed_plan = String::new();
	let mut pin_text = String::new();
	for (i, name) in NAMES.iter().enumerate() {
		let bytes = archive_bytes(name);
		fs::write(artifacts.join(file_of(name)), &bytes).expect("archive");
		let stage = if i < 6 { "portable" } else { "setup" };
		write!(
			pin_text,
			"\n[[pins.toolchain.windows]]\nname = \"{name}\"\nfile = \"{}\"\nsha256 = \"{}\"\nsize_bytes = {}\nstage = \"{stage}\"\n",
			file_of(name),
			sha256_hex(&bytes),
			bytes.len()
		)
		.expect("string");
		let library = LIBRARIES.get(i.wrapping_sub(6)).copied().unwrap_or("-");
		write!(
			seed_plan,
			"{}|{}|{stage}|{library};",
			file_of(name),
			sha256_hex(&bytes)
		)
		.expect("string");
		if let Some(probe) = PROBES.get(i) {
			write!(plan, "{name}|{}|{probe};", sha256_hex(&bytes)).expect("string");
		}
	}
	let prefix = "ps2-reforge-engine-955a125";
	let mut files: Vec<(String, String)> = vec![
		(format!("{prefix}/scripts/port.sh"), "# script".into()),
		(format!("{prefix}/scripts/setup.sh"), "# script".into()),
		(format!("{prefix}/README.md"), "hello".into()),
		(format!("{prefix}/fake-portable-plan.txt"), plan),
		(format!("{prefix}/fake-seed-plan.txt"), seed_plan),
	];
	if !mode.is_empty() {
		files.push((format!("{prefix}/fake-script-mode"), mode.to_owned()));
	}
	let refs: Vec<(&str, &str)> = files
		.iter()
		.map(|(p, c)| (p.as_str(), c.as_str()))
		.collect();
	let snapshot = fake_archive(&refs);
	fs::write(artifacts.join("snapshot.tar"), &snapshot).expect("snapshot");
	let text = format!(
		r#"
schema_version = 1

[[pins]]
kind = "native-recomp"
commit = "{COMMIT}"

[pins.snapshot]
name = "ps2-reforge-engine"
file = "snapshot.tar"
sha256 = "{}"
size_bytes = {}
{pin_text}"#,
		sha256_hex(&snapshot),
		snapshot.len()
	);
	let dirs = EngineDirs {
		engine_root: data.join("engine").join("955a12562134"),
		builds_root: data.join("builds").join("SCUS-97481"),
		cache_root: data.join("cache"),
		logs_root: data.join("logs"),
	};
	World {
		_dir: dir,
		dirs,
		artifacts,
		pins: PinSet::from_toml(&text).expect("pin"),
		extracts: Arc::new(AtomicUsize::new(0)),
	}
}

pub fn fake_program() -> PathBuf {
	PathBuf::from(env!("CARGO_BIN_EXE_reforgeon-fake-engine"))
}

pub fn engine(w: &World) -> NativeRecompEngine {
	let pin = w
		.pins
		.lookup("native-recomp", COMMIT)
		.expect("pinned")
		.clone();
	let program = fake_program();
	NativeRecompEngine::with_parts(
		pin,
		Box::new(PortScriptLauncher::in_toolchain()),
		Box::new(FileSource::new(w.artifacts.clone())),
		Box::new(CountingExtractor(DirExtractor, w.extracts.clone())),
	)
	.expect("engine")
	.with_scripts(SetupScripts::new(program.clone(), Some(program)))
}

/// Like [`engine`], with another extractor and the fake program as the build script's bash.
pub fn engine_with(
	w: &World,
	extractor: Box<dyn Extractor>,
	launcher: PortScriptLauncher,
) -> NativeRecompEngine {
	let pin = w
		.pins
		.lookup("native-recomp", COMMIT)
		.expect("pinned")
		.clone();
	let program = fake_program();
	NativeRecompEngine::with_parts(
		pin,
		Box::new(launcher),
		Box::new(FileSource::new(w.artifacts.clone())),
		extractor,
	)
	.expect("engine")
	.with_scripts(SetupScripts::new(program.clone(), Some(program)))
}

/// The script starts the fake recorded, one name per line (`portable`, `setup`, `port`).
pub fn script_runs(w: &World) -> Vec<String> {
	fs::read_to_string(w.dirs.logs_root.join("script-runs.txt"))
		.unwrap_or_default()
		.lines()
		.map(str::to_owned)
		.collect()
}

/// The archives a fake script found missing or wrong, which a real script would download.
pub fn would_download(w: &World) -> Vec<String> {
	fs::read_to_string(w.dirs.logs_root.join("would-download.txt"))
		.unwrap_or_default()
		.lines()
		.map(str::to_owned)
		.collect()
}

pub fn prepare(
	e: &NativeRecompEngine,
	w: &World,
	offline: bool,
) -> (Result<EngineStatus, EngineError>, Vec<EngineEvent>) {
	let sink = CollectingSink::new();
	let cancel = AtomicBool::new(false);
	let mut ctx = RunCtx {
		sink: &sink,
		cancel: &cancel,
		offline,
	};
	let result = e.prepare(&PrepareRequest { offline }, &w.dirs, &mut ctx);
	(result, sink.events())
}
