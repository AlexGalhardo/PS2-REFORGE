//! `Core::simple_support` and `Core::simple_plan` (EPIC-025 `TASK-476`): what Build will do,
//! before it does anything. The plan reads the settings, the pin, the download cache and the
//! free space and writes nothing, opens no connection and starts no job. Every case uses a
//! test pin of tiny archives, a fake engine that counts its calls, and a scratch data folder.

#![expect(clippy::expect_used, reason = "test helpers fail loudly by design")]

use std::cell::RefCell;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use reforgeon_core::engine::PinSet;
use reforgeon_core::output::{DOWNLOAD_CACHE_ESTIMATE_BYTES, ENGINE_FOLDER_ESTIMATE_BYTES};
use reforgeon_core::{
	Core, CoreDeps, CoreOptions, DownloadBlock, EngineNeed, HasErrorCode, SimplePlan, SpaceProbe,
	Support, registry, support_for,
};
use sha2::{Digest, Sha256};

#[path = "support/fake_engine.rs"]
#[allow(dead_code, reason = "shared with other test files")]
mod fake_engine;
#[path = "support/links.rs"]
#[allow(dead_code, reason = "shared with other test files")]
mod links;
#[path = "support/tree.rs"]
mod tree;

use fake_engine::FakeEngine;

const WINDOWS: &str = "windows";
const X86_64: &str = "x86_64";

fn hex(bytes: &[u8]) -> String {
	let mut out = String::new();
	for byte in Sha256::digest(bytes) {
		write!(out, "{byte:02x}").expect("write to a string");
	}
	out
}

/// A free-space probe that answers with one number and remembers what it was asked about.
struct Free {
	bytes: Option<u64>,
	asked: RefCell<Vec<PathBuf>>,
}

impl Free {
	fn plenty() -> Self {
		Self::exactly(Some(u64::MAX))
	}

	fn exactly(bytes: Option<u64>) -> Self {
		Self {
			bytes,
			asked: RefCell::new(Vec::new()),
		}
	}
}

impl SpaceProbe for Free {
	fn available(&self, path: &Path) -> Option<u64> {
		self.asked.borrow_mut().push(path.to_path_buf());
		self.bytes
	}
}

/// One archive of the test pin: its content decides the hash, `size` the size the pin states.
struct Archive {
	name: &'static str,
	file: &'static str,
	url: &'static str,
	bytes: Vec<u8>,
	size: u64,
}

impl Archive {
	fn new(
		name: &'static str,
		file: &'static str,
		url: &'static str,
		len: usize,
		seed: u8,
	) -> Self {
		let bytes: Vec<u8> = (0..len)
			.map(|i| u8::try_from(i % 200).unwrap_or(0).wrapping_add(seed))
			.collect();
		let size = u64::try_from(len).expect("a small size");
		Self {
			name,
			file,
			url,
			bytes,
			size,
		}
	}

	fn toml(&self) -> String {
		format!(
			"name = \"{}\"\nfile = \"{}\"\nurl = \"{}\"\nsha256 = \"{}\"\nsize_bytes = {}\n",
			self.name,
			self.file,
			self.url,
			hex(&self.bytes),
			self.size
		)
	}
}

fn commit() -> String {
	registry()
		.into_iter()
		.find(|k| k.name == "engine.commit")
		.and_then(|k| k.default.as_str().map(str::to_owned))
		.expect("engine.commit has a default")
}

/// The pin that the default of `engine.commit` names: one snapshot and two Windows archives.
fn archives() -> (Archive, Vec<Archive>) {
	(
		Archive::new(
			"snap",
			"snap.tar.gz",
			"https://github.com/o/r/snap.tar.gz",
			100,
			1,
		),
		vec![
			Archive::new("tool-a", "a.zip", "https://github.com/o/r/a.zip", 200, 2),
			Archive::new(
				"tool-b",
				"b.zip",
				"https://www.python.org/ftp/b.zip",
				300,
				3,
			),
		],
	)
}

fn pin_set(commit: &str, snapshot: &Archive, tools: &[Archive]) -> PinSet {
	let mut text = format!(
		"schema_version = 1\n[[pins]]\nkind = \"native-recomp\"\ncommit = \"{commit}\"\n\
		 [pins.snapshot]\n{}",
		snapshot.toml()
	);
	for tool in tools {
		text.push_str("[[pins.toolchain.windows]]\n");
		text.push_str(&tool.toml());
		text.push_str("stage = \"portable\"\n");
	}
	PinSet::from_toml(&text).expect("a valid test pin")
}

struct Rig {
	tmp: tempfile::TempDir,
	core: Core,
	engine: Arc<FakeEngine>,
	image: PathBuf,
}

impl Rig {
	fn new(prepared: bool, offline: bool) -> Self {
		let tmp = tempfile::tempdir().expect("temp dir");
		let engine = Arc::new(FakeEngine::new(prepared));
		engine.needs_network.store(true, Ordering::SeqCst);
		let core = Core::open_with(
			CoreOptions {
				data_dir: tmp.path().join("data"),
				offline,
			},
			CoreDeps::default().with_engine(engine.clone()),
		)
		.expect("open");
		let image = tmp.path().join("secret-disc.iso");
		fs::write(&image, vec![7_u8; 1000]).expect("write the image");
		Self {
			tmp,
			core,
			engine,
			image,
		}
	}

	fn downloads(&self) -> PathBuf {
		self.core.layout().cache_dir().join("downloads")
	}

	fn cache(&self, file: &str, bytes: &[u8]) {
		fs::create_dir_all(self.downloads()).expect("create the cache");
		fs::write(self.downloads().join(file), bytes).expect("write a cached file");
	}

	fn plan(&self, pins: &PinSet) -> Result<SimplePlan, reforgeon_core::CoreError> {
		self.plan_with(pins, &Free::plenty())
	}

	fn plan_with(
		&self,
		pins: &PinSet,
		probe: &Free,
	) -> Result<SimplePlan, reforgeon_core::CoreError> {
		let before = tree::snapshot(self.core.data_dir());
		let plan = self
			.core
			.simple_plan_with(&self.image, pins, WINDOWS, X86_64, probe);
		assert_eq!(
			tree::snapshot(self.core.data_dir()),
			before,
			"the plan wrote something in the data folder"
		);
		plan
	}

	/// Nothing was asked of the engine except its state, and nothing changed in it.
	fn assert_no_engine_work(&self, prepared: bool) {
		assert_eq!(self.engine.fetches.load(Ordering::SeqCst), 0, "a fetch");
		assert_eq!(self.engine.builds_started.load(Ordering::SeqCst), 0);
		assert!(self.engine.requests.lock().expect("lock").is_empty());
		let here = self.tmp.path().to_path_buf();
		let dirs = reforgeon_core::engine::EngineDirs {
			engine_root: here.clone(),
			builds_root: here.clone(),
			cache_root: here.clone(),
			logs_root: here,
		};
		let status = reforgeon_core::engine::Engine::status(&*self.engine, &dirs)
			.expect("the fake engine reports a state");
		assert_eq!(
			status.state == reforgeon_core::engine::EngineState::Prepared,
			prepared,
			"the plan changed the state of the engine"
		);
	}
}

fn download(plan: &SimplePlan) -> (&Vec<reforgeon_core::DownloadItem>, u64, u64) {
	let EngineNeed::Download {
		items,
		remaining_bytes,
		installed_estimate_bytes,
	} = &plan.engine
	else {
		assert_eq!(
			plan.engine,
			EngineNeed::Ready,
			"a download plan was expected"
		);
		unreachable!("a plan that is neither a download nor ready was refused above")
	};
	(items, *remaining_bytes, *installed_estimate_bytes)
}

// ---- the platform ----

#[test]
fn only_windows_on_x86_64_can_build() {
	assert_eq!(support_for("windows", "x86_64"), Support::Available);
	for (os, arch) in [
		("linux", "x86_64"),
		("macos", "x86_64"),
		("macos", "aarch64"),
		("windows", "aarch64"),
		("windows", "x86"),
		("android", "aarch64"),
		("freebsd", "x86_64"),
		("", ""),
		("Windows", "x86_64"),
	] {
		assert_eq!(
			support_for(os, arch),
			Support::UnavailableOnThisSystem,
			"{os} {arch}"
		);
	}
}

#[test]
fn the_core_asks_the_system_it_runs_on() {
	let rig = Rig::new(false, false);
	assert_eq!(
		rig.core.simple_support(),
		support_for(std::env::consts::OS, std::env::consts::ARCH)
	);
}

#[test]
fn an_unsupported_system_gets_the_second_guard_and_touches_nothing() {
	let rig = Rig::new(false, false);
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let probe = Free::plenty();
	let missing = rig.tmp.path().join("no-such-image.iso");
	let before = tree::snapshot(rig.core.data_dir());
	for (os, arch) in [
		("linux", "x86_64"),
		("macos", "aarch64"),
		("windows", "aarch64"),
	] {
		let plan = rig
			.core
			.simple_plan_with(&missing, &pins, os, arch, &probe)
			.expect("the answer does not depend on the image");
		assert_eq!(plan.engine, EngineNeed::UnsupportedSystem, "{os} {arch}");
		assert_eq!(plan.blocked, None);
	}
	assert!(probe.asked.borrow().is_empty(), "no space was measured");
	assert_eq!(tree::snapshot(rig.core.data_dir()), before);
	rig.assert_no_engine_work(false);
}

// ---- the download items ----

#[test]
fn the_items_and_their_sum_equal_the_pin() {
	let rig = Rig::new(false, false);
	let (snap, tools) = archives();
	let plan = rig.plan(&pin_set(&commit(), &snap, &tools)).expect("plans");
	let (items, remaining, installed) = download(&plan);
	let seen: Vec<_> = items
		.iter()
		.map(|i| {
			(
				i.name.as_str(),
				i.file.as_str(),
				i.host.as_str(),
				i.size_bytes,
				i.cached,
			)
		})
		.collect();
	assert_eq!(
		seen,
		[
			("snap", "snap.tar.gz", "github.com", 100, false),
			("tool-a", "a.zip", "github.com", 200, false),
			("tool-b", "b.zip", "www.python.org", 300, false),
		]
	);
	assert_eq!(remaining, 600);
	assert_eq!(
		installed,
		DOWNLOAD_CACHE_ESTIMATE_BYTES + ENGINE_FOLDER_ESTIMATE_BYTES
	);
	assert_eq!(plan.blocked, None);
	rig.assert_no_engine_work(false);
}

#[test]
fn the_built_in_pin_is_ten_archives_and_360_947_417_bytes() {
	let rig = Rig::new(false, false);
	let plan = rig.plan(&PinSet::builtin()).expect("plans");
	let (items, remaining, _) = download(&plan);
	// The expected numbers come from the pin file, read here by the test itself.
	let text = fs::read_to_string(
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../reforgeon-engine/src/builtin_pin.toml"),
	)
	.expect("read the pin file");
	let doc: toml::Table = text.parse().expect("parse the pin file");
	let pin = doc["pins"]
		.as_array()
		.expect("pins")
		.iter()
		.rfind(|p| p["kind"].as_str() == Some("native-recomp"))
		.expect("a native-recomp pin");
	let mut sizes = vec![pin["snapshot"]["size_bytes"].as_integer().expect("size")];
	for archive in pin["toolchain"]["windows"]
		.as_array()
		.expect("windows archives")
	{
		sizes.push(archive["size_bytes"].as_integer().expect("size"));
	}
	let sum: i64 = sizes.iter().sum();
	assert_eq!(items.len(), 10);
	assert_eq!(items.len(), sizes.len());
	assert_eq!(i64::try_from(remaining).expect("fits"), sum);
	assert_eq!(remaining, 360_947_417);
	let mut hosts: Vec<&str> = items.iter().map(|i| i.host.as_str()).collect();
	hosts.sort_unstable();
	hosts.dedup();
	assert_eq!(hosts, ["frippery.org", "github.com", "www.python.org"]);
	assert!(items.iter().all(|i| !i.cached));
}

#[test]
fn verified_cache_files_are_marked_and_left_out_of_the_remaining_size() {
	let rig = Rig::new(false, false);
	let (snap, tools) = archives();
	rig.cache(snap.file, &snap.bytes);
	rig.cache(tools[1].file, &tools[1].bytes);
	let plan = rig.plan(&pin_set(&commit(), &snap, &tools)).expect("plans");
	let (items, remaining, _) = download(&plan);
	let cached: Vec<_> = items.iter().map(|i| i.cached).collect();
	assert_eq!(cached, [true, false, true]);
	assert_eq!(remaining, 200);
	// The sizes of the items stay the sizes of the pin.
	assert_eq!(items.iter().map(|i| i.size_bytes).sum::<u64>(), 600);
	rig.assert_no_engine_work(false);
}

#[test]
fn everything_cached_is_nothing_left_to_download_but_still_a_download_plan() {
	let rig = Rig::new(false, false);
	let (snap, tools) = archives();
	rig.cache(snap.file, &snap.bytes);
	for tool in &tools {
		rig.cache(tool.file, &tool.bytes);
	}
	let plan = rig.plan(&pin_set(&commit(), &snap, &tools)).expect("plans");
	let (items, remaining, _) = download(&plan);
	assert!(items.iter().all(|i| i.cached));
	assert_eq!(remaining, 0);
}

#[test]
fn a_damaged_cache_file_is_not_cached_and_is_left_alone() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let a = &tools[0];
	let mut flipped = a.bytes.clone();
	flipped[10] ^= 0xff;
	let cases: [(&str, Vec<u8>); 4] = [
		("same size, other bytes", flipped),
		("shorter", a.bytes[..a.bytes.len() - 1].to_vec()),
		("longer", [a.bytes.as_slice(), b"x"].concat()),
		("empty", Vec::new()),
	];
	for (what, bytes) in cases {
		let rig = Rig::new(false, false);
		rig.cache(a.file, &bytes);
		let plan = rig.plan(&pins).expect("plans");
		let (items, remaining, _) = download(&plan);
		assert!(!items[1].cached, "{what}");
		assert_eq!(remaining, 600, "{what}");
		assert_eq!(
			fs::read(rig.downloads().join(a.file)).expect("still there"),
			bytes,
			"{what}: the damaged file is not touched"
		);
	}
}

/// The preparation refuses an archive with the right hash and another size, so the plan must not
/// count it either.
#[test]
fn a_cached_file_with_the_hash_but_not_the_size_of_the_pin_is_not_cached() {
	for wrong in [199, 201] {
		let (snap, mut tools) = archives();
		let rig = Rig::new(false, false);
		rig.cache(tools[0].file, &tools[0].bytes);
		tools[0].size = wrong;
		let plan = rig.plan(&pin_set(&commit(), &snap, &tools)).expect("plans");
		let (items, remaining, _) = download(&plan);
		assert!(!items[1].cached, "{wrong}");
		assert_eq!(remaining, 400 + wrong, "{wrong}");
	}
}

#[test]
fn a_folder_a_part_file_or_a_link_in_the_cache_is_not_a_cached_archive() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let rig = Rig::new(false, false);
	fs::create_dir_all(rig.downloads().join(snap.file)).expect("a folder named like the file");
	rig.cache("a.zip.part", &tools[0].bytes);
	let real = rig.tmp.path().join("real-b");
	fs::write(&real, &tools[1].bytes).expect("write");
	// A skip prints its reason, and fails under `CI`: a link that cannot be made is not a pass.
	let linked = links::link_made_or_skip(links::try_file_symlink(
		&real,
		&rig.downloads().join(tools[1].file),
	));
	let plan = rig.plan(&pins).expect("plans");
	let (items, remaining, _) = download(&plan);
	assert!(!items[0].cached, "a folder");
	assert!(!items[1].cached, "a partial download");
	if linked {
		assert!(!items[2].cached, "a link, even to a good file");
	}
	assert_eq!(remaining, 600);
}

#[test]
fn a_directory_link_named_like_an_archive_is_not_a_cached_archive() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let rig = Rig::new(false, false);
	fs::create_dir_all(rig.downloads()).expect("create the cache");
	let target = rig.tmp.path().join("elsewhere");
	fs::create_dir(&target).expect("create");
	fs::write(target.join("inside"), &tools[0].bytes).expect("write");
	if !links::link_made_or_skip(links::try_dir_link(
		&target,
		&rig.downloads().join(tools[0].file),
	)) {
		return;
	}
	let plan = rig.plan(&pins).expect("plans");
	let (items, remaining, _) = download(&plan);
	assert!(!items[1].cached);
	assert_eq!(remaining, 600);
	assert!(target.join("inside").is_file(), "nothing was changed");
}

/// Nothing outside the cache is read: the folder of the downloads, or the cache folder above it,
/// can be a link to a place that holds files with the right content.
#[test]
fn a_cache_behind_a_folder_link_is_not_read() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let mut read = Vec::new();
	for linked in ["downloads", "cache"] {
		let rig = Rig::new(false, false);
		rig.cache(snap.file, &snap.bytes);
		let link = match linked {
			"cache" => rig.core.layout().cache_dir(),
			_ => rig.downloads(),
		};
		// The folder of this test moves outside the data folder, and a link takes its place.
		let elsewhere = rig.tmp.path().join("elsewhere");
		fs::rename(&link, &elsewhere).expect("move the folder of this test");
		if !links::link_made_or_skip(links::try_dir_link(&elsewhere, &link)) {
			return;
		}
		let plan = rig
			.core
			.simple_plan_with(&rig.image, &pins, WINDOWS, X86_64, &Free::plenty())
			.expect("plans");
		let (items, _, _) = download(&plan);
		if items.iter().any(|i| i.cached) {
			read.push(linked);
		}
	}
	assert_eq!(read, Vec::<&str>::new());
}

/// A person cannot agree to a host that the dialog cannot show. A local archive has no address
/// and stays in the plan with an empty host.
#[test]
fn an_archive_with_an_address_but_no_host_to_show_stops_the_plan() {
	let mut planned = Vec::new();
	for url in [
		"http://host.example/a.zip",
		"https://127.1/a.zip",
		"https://user@host.example/a.zip",
		"https://host.example:8443/a.zip",
		"https://[::1]/a.zip",
	] {
		for in_snapshot in [false, true] {
			let (mut snap, mut tools) = archives();
			if in_snapshot {
				snap.url = url;
			} else {
				tools[1].url = url;
			}
			let rig = Rig::new(false, false);
			match rig.plan(&pin_set(&commit(), &snap, &tools)) {
				Ok(_) => planned.push(url),
				Err(e) => {
					assert_eq!(e.code(), Some("RF-ENGINE-008"), "{url}");
					let text = format!("{e} {e:?}");
					assert!(!text.contains("example") && !text.contains("127"), "{text}");
				}
			}
			rig.assert_no_engine_work(false);
		}
	}
	assert_eq!(planned, Vec::<&str>::new());
	// A prepared engine downloads nothing, so nothing has to be shown.
	let (snap, mut tools) = archives();
	tools[0].url = "http://host.example/a.zip";
	let ready = Rig::new(true, false);
	let plan = ready
		.plan(&pin_set(&commit(), &snap, &tools))
		.expect("plans");
	assert_eq!(plan.engine, EngineNeed::Ready);
}

#[test]
fn a_download_folder_that_is_a_file_gives_no_cached_archive_and_no_error() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let rig = Rig::new(false, false);
	fs::create_dir_all(rig.downloads().parent().expect("cache folder")).expect("create");
	fs::write(rig.downloads(), b"not a folder").expect("a file in its place");
	let plan = rig.plan(&pins).expect("plans");
	let (items, remaining, _) = download(&plan);
	assert!(items.iter().all(|i| !i.cached));
	assert_eq!(remaining, 600);
	assert_eq!(
		fs::read(rig.downloads()).expect("still there"),
		b"not a folder"
	);
}

/// The fake engine proves little about what the real status does. The real engine of a pin reads
/// the engine folder and writes nothing, for a folder that is absent and for one that was left
/// half made. Windows only, because that is the one system that can build.
#[cfg(windows)]
#[test]
fn the_real_engine_state_is_read_without_writing_or_removing_anything() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let tmp = tempfile::tempdir().expect("temp dir");
	let core = Core::open(CoreOptions {
		data_dir: tmp.path().join("data"),
		offline: false,
	})
	.expect("open with the real engine");
	let image = tmp.path().join("disc.iso");
	fs::write(&image, vec![1_u8; 10]).expect("write the image");
	let engine_dir = core.data_dir().join("engine");
	for case in ["absent", "half made"] {
		if case == "half made" {
			let short = &commit()[..12];
			fs::create_dir_all(engine_dir.join(short)).expect("create");
			fs::write(engine_dir.join(short).join("left-over"), b"x").expect("write");
			fs::create_dir_all(engine_dir.join(format!("{short}.partial"))).expect("create");
		}
		let before = tree::snapshot(core.data_dir());
		let plan = core
			.simple_plan_with(&image, &pins, WINDOWS, X86_64, &Free::plenty())
			.expect("plans");
		assert!(matches!(plan.engine, EngineNeed::Download { .. }), "{case}");
		assert_eq!(tree::snapshot(core.data_dir()), before, "{case}");
	}
}

// ---- why a download cannot simply start ----

#[test]
fn the_two_block_reasons_are_told_apart() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);

	let open = Rig::new(false, false);
	assert_eq!(open.plan(&pins).expect("plans").blocked, None);

	let offline = Rig::new(false, true);
	let plan = offline.plan(&pins).expect("plans");
	assert_eq!(plan.blocked, Some(DownloadBlock::OfflineFlag));
	assert!(matches!(plan.engine, EngineNeed::Download { .. }));

	let configured = Rig::new(false, false);
	configured
		.core
		.settings()
		.set("network.allow_toolchain_download", "false", None)
		.expect("set");
	assert_eq!(
		configured.plan(&pins).expect("plans").blocked,
		Some(DownloadBlock::Configuration)
	);

	let both = Rig::new(false, true);
	both.core
		.settings()
		.set("network.allow_toolchain_download", "false", None)
		.expect("set");
	assert_eq!(
		both.plan(&pins).expect("plans").blocked,
		Some(DownloadBlock::OfflineFlag),
		"offline mode wins"
	);
	for rig in [&open, &offline, &configured, &both] {
		rig.assert_no_engine_work(false);
	}
}

// ---- the engine states ----

#[test]
fn a_prepared_engine_is_ready_and_nothing_is_listed() {
	for offline in [false, true] {
		let rig = Rig::new(true, offline);
		let (snap, tools) = archives();
		let plan = rig.plan(&pin_set(&commit(), &snap, &tools)).expect("plans");
		assert_eq!(plan.engine, EngineNeed::Ready);
		assert_eq!(
			plan.blocked, None,
			"nothing is downloaded, so nothing is blocked"
		);
		assert_eq!(plan.space.needed_bytes, 1000 + 1000_u64.div_ceil(32));
		rig.assert_no_engine_work(true);
	}
}

#[test]
fn a_commit_that_is_not_pinned_is_not_configured() {
	let (snap, tools) = archives();
	let rig = Rig::new(false, false);
	rig.core
		.settings()
		.set("engine.commit", &"0".repeat(40), None)
		.expect("a well-formed commit is accepted by the setting");
	let plan = rig.plan(&pin_set(&commit(), &snap, &tools)).expect("plans");
	assert_eq!(plan.engine, EngineNeed::NotConfigured);
	assert_eq!(plan.blocked, None);
	rig.assert_no_engine_work(false);

	let empty = Rig::new(false, false);
	let plan = empty.plan(&PinSet::default()).expect("plans");
	assert_eq!(plan.engine, EngineNeed::NotConfigured);
}

#[test]
fn the_default_commit_is_known_to_the_built_in_pin() {
	let rig = Rig::new(false, false);
	let plan = rig.plan(&PinSet::builtin()).expect("plans");
	assert!(matches!(plan.engine, EngineNeed::Download { .. }));
}

// ---- the numbers ----

#[test]
fn sizes_that_overflow_stop_at_the_largest_number_and_do_not_panic() {
	let rig = Rig::new(false, false);
	let (mut snap, mut tools) = archives();
	snap.size = u64::MAX / 2 + 1;
	tools[0].size = u64::MAX / 2 + 1;
	tools[1].size = 5;
	let plan = rig.plan(&pin_set(&commit(), &snap, &tools)).expect("plans");
	let (items, remaining, _) = download(&plan);
	assert_eq!(items[0].size_bytes, u64::MAX / 2 + 1);
	assert_eq!(remaining, u64::MAX);
}

#[test]
fn the_space_of_the_data_folder_is_asked_once_and_a_shortfall_is_rf_io_003() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let rig = Rig::new(false, false);
	let first_run = 1000 + DOWNLOAD_CACHE_ESTIMATE_BYTES + ENGINE_FOLDER_ESTIMATE_BYTES;
	let needed = first_run + first_run.div_ceil(32);

	let enough = Free::exactly(Some(needed));
	let plan = rig.plan_with(&pins, &enough).expect("an exact fit passes");
	assert_eq!(plan.space.needed_bytes, needed);
	assert_eq!(plan.space.free_bytes, Some(needed));
	assert!(plan.space.estimate_is_partial);
	assert_eq!(enough.asked.borrow().len(), 1, "one call for one volume");
	assert_eq!(
		enough.asked.borrow()[0],
		rig.core.data_dir(),
		"the volume of the data folder"
	);

	let short = Free::exactly(Some(needed - 1));
	let err = rig.plan_with(&pins, &short).expect_err("one byte short");
	assert_eq!(err.code(), Some("RF-IO-003"));
	assert_eq!(err.exit_code(), 30);

	let unknown = Free::exactly(None);
	let plan = rig
		.plan_with(&pins, &unknown)
		.expect("unknown space passes");
	assert_eq!(plan.space.free_bytes, None);
}

#[test]
fn a_ready_engine_needs_only_the_disc_copy() {
	let rig = Rig::new(true, false);
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let needed = 1000 + 1000_u64.div_ceil(32);
	let probe = Free::exactly(Some(needed));
	let plan = rig.plan_with(&pins, &probe).expect("fits");
	assert_eq!(plan.space.needed_bytes, needed);
	let err = rig
		.plan_with(&pins, &Free::exactly(Some(needed - 1)))
		.expect_err("short");
	assert_eq!(err.code(), Some("RF-IO-003"));
}

// ---- the image and the texts ----

#[test]
fn an_image_that_is_missing_or_not_a_file_is_rf_disc_001() {
	let (snap, tools) = archives();
	let pins = pin_set(&commit(), &snap, &tools);
	let rig = Rig::new(false, false);
	for path in [
		rig.tmp.path().join("nope.iso"),
		rig.tmp.path().to_path_buf(),
	] {
		let err = rig
			.core
			.simple_plan_with(&path, &pins, WINDOWS, X86_64, &Free::plenty())
			.expect_err("refused");
		assert_eq!(err.code(), Some("RF-DISC-001"), "{err}");
		assert_eq!(err.exit_code(), 10);
		let text = format!("{err} {err:?}");
		assert!(!text.contains("nope") && !text.contains("secret"), "{text}");
	}
}

#[test]
fn no_text_of_the_plan_holds_a_path() {
	let rig = Rig::new(false, false);
	rig.cache("snap.tar.gz", b"x");
	let (snap, tools) = archives();
	let plan = rig.plan(&pin_set(&commit(), &snap, &tools)).expect("plans");
	let text = format!("{plan:?}");
	let tmp = rig.tmp.path().to_string_lossy().into_owned();
	assert!(!text.contains(&tmp) && !text.contains("secret"), "{text}");
}
