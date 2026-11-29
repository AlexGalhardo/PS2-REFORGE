//! A synthetic build tree, a scratch chosen folder and a file system that can fail on demand,
//! for the export tests (EPIC-025 `TASK-474`). Nothing here uses game data.

use std::cell::RefCell;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use reforgeon_core::output::{
	ExportFailure, ExportInput, ExportOps, Exported, OutputTarget, RealOps, Selection, Sink,
	SpaceProbe, export_tree_with, plan_output, select,
};
use reforgeon_core::{GameId, JobId};

pub fn exe(name: &str) -> String {
	format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

pub fn no_env(_: &str) -> Option<std::ffi::OsString> {
	None
}

/// Bytes of a file: a repeating pattern that depends on `seed`, so two files differ.
pub fn pattern(len: usize, seed: u8) -> Vec<u8> {
	(0..len)
		.map(|i| u8::try_from(i % 251).unwrap_or(0).wrapping_add(seed))
		.collect()
}

pub fn put(path: &Path, bytes: &[u8]) {
	fs::create_dir_all(path.parent().expect("a parent")).expect("create parents");
	fs::write(path, bytes).expect("write a test file");
}

/// A probe that says the same number for every folder and remembers what it was asked.
pub struct Free {
	pub bytes: Option<u64>,
	pub asked: RefCell<Vec<PathBuf>>,
}

impl Free {
	pub fn plenty() -> Self {
		Self {
			bytes: Some(u64::MAX),
			asked: RefCell::new(Vec::new()),
		}
	}

	pub fn exactly(bytes: u64) -> Self {
		Self {
			bytes: Some(bytes),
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

/// The build tree, the chosen folder and the identity of one export.
pub struct Rig {
	pub tmp: tempfile::TempDir,
	pub build: PathBuf,
	pub parent: PathBuf,
	pub id: GameId,
	pub job: JobId,
}

impl Rig {
	/// A complete build: the listed native files, a `game` folder with a nested tree and an empty
	/// folder, and the decoys that an export must never copy.
	pub fn new() -> Self {
		let tmp = tempfile::tempdir().expect("temp dir");
		let build = tmp.path().join("secret-build");
		let parent = tmp.path().join("secret-out");
		fs::create_dir_all(&parent).expect("create the chosen folder");
		let native = build.join("native");
		put(&native.join(exe("ps2run")), &pattern(300, 1));
		put(&native.join("SDL2.dll"), &pattern(200, 2));
		put(&native.join("dxcompiler.dll"), &pattern(70_000, 3));
		put(&native.join("dxil.dll"), &pattern(100, 4));
		put(&native.join("test_prog.exe"), b"decoy");
		put(&native.join("CMakeFiles").join("x.cmake"), b"decoy");
		put(&build.join("game").join("tables.bin"), &pattern(150_000, 5));
		put(
			&build
				.join("game")
				.join("vu1-live")
				.join("include")
				.join("ps2")
				.join("cpu.hpp"),
			&pattern(1000, 6),
		);
		fs::create_dir_all(build.join("game").join("empty")).expect("empty folder");
		put(&build.join("generated").join("gen.c"), b"decoy");
		put(&build.join("saves").join("card.ps2"), b"decoy");
		put(&build.join("build.log"), b"decoy");
		put(&build.join("build-manifest.json"), b"decoy");
		Self {
			tmp,
			build,
			parent,
			id: GameId::new("SLUS-00000").expect("a valid serial"),
			job: JobId::new(),
		}
	}

	pub fn prepare(&self) -> (Selection, OutputTarget) {
		let selection = select(&self.build).expect("selects");
		let target = plan_output(&self.parent, &self.id, selection.longest_relative, &no_env)
			.expect("plans");
		(selection, target)
	}

	pub fn export_with(
		&self,
		ops: &dyn ExportOps,
		selection: &Selection,
		target: &OutputTarget,
		probe: &dyn SpaceProbe,
		cancel: &dyn Fn() -> bool,
	) -> Result<Exported, ExportFailure> {
		let input = ExportInput {
			target,
			selection,
			id: &self.id,
			job: &self.job,
		};
		export_tree_with(ops, &input, probe, cancel)
	}

	/// Select, plan and export with the real file system.
	pub fn export(&self) -> Result<Exported, ExportFailure> {
		let (selection, target) = self.prepare();
		self.export_with(&RealOps, &selection, &target, &Free::plenty(), &|| false)
	}

	/// The staging folder of this rig's job.
	pub fn staging(&self) -> PathBuf {
		self.parent.join(format!("reforgeon-part-{}", self.job))
	}
}

/// The names of the exact export, written by hand here and not read from the code under test:
/// every path (with `/`) of the build that the export is expected to hold.
pub fn expected_paths(with_dx: bool) -> Vec<String> {
	let mut list = vec![
		"game".to_owned(),
		"game/empty".to_owned(),
		"game/tables.bin".to_owned(),
		"game/vu1-live".to_owned(),
		"game/vu1-live/include".to_owned(),
		"game/vu1-live/include/ps2".to_owned(),
		"game/vu1-live/include/ps2/cpu.hpp".to_owned(),
		"native".to_owned(),
		format!("native/{}", exe("ps2run")),
		"native/SDL2.dll".to_owned(),
	];
	if with_dx {
		list.push("native/dxcompiler.dll".to_owned());
		list.push("native/dxil.dll".to_owned());
	}
	list.sort();
	list
}

// ---------------------------------------------------------------------------------------------
// A file system that fails on demand.
// ---------------------------------------------------------------------------------------------

/// Which call fails: the `n`th (1-based) of its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
	CreateDir(u32),
	CreateFile(u32),
	Write(u32),
	Finish(u32),
	Read(u32),
	RenameFirst(u32),
	RenameAlways,
}

#[derive(Default, Debug)]
pub struct Counts {
	pub create_dir: u32,
	pub create_file: u32,
	pub write: u32,
	pub finish: u32,
	pub read: u32,
	pub rename: u32,
	pub remove_dir: u32,
	pub remove_file: u32,
	pub pauses: Vec<Duration>,
	/// Every file created, in order.
	pub created: Vec<PathBuf>,
	/// The longest buffer a read was asked to fill.
	pub max_read_ask: usize,
}

type ReadHook = Rc<dyn Fn(u32, &Path)>;
type RenameHook = Rc<dyn Fn(u32, &Path, &Path)>;
type PathHook = Rc<dyn Fn(u32, &Path)>;
type PauseHook = Rc<dyn Fn(usize)>;

/// The real file system with counters, one injected failure and hooks.
pub struct Faulty {
	pub counts: Rc<RefCell<Counts>>,
	pub fault: Option<(At, io::ErrorKind)>,
	/// Every removal of a folder fails with this kind.
	pub remove_dir_fails: Option<io::ErrorKind>,
	/// Every removal of a file fails with this kind.
	pub remove_file_fails: Option<io::ErrorKind>,
	/// Runs when the `n`th read starts (a source file can be changed here).
	pub on_read: Option<ReadHook>,
	/// Runs before the `n`th rename (a name can be taken here).
	pub on_rename: Option<RenameHook>,
	/// Runs right after a rename that worked.
	pub after_rename: Option<RenameHook>,
	/// Runs before the `n`th file is created.
	pub on_create_file: Option<PathHook>,
	/// Runs in the `n`th wait between two tries of the rename.
	pub on_pause: Option<PauseHook>,
	/// The `n`th read says that the file has ended, and nothing else about the file changes.
	pub end_at_read: Option<u32>,
}

impl Faulty {
	pub fn new() -> Self {
		Self {
			counts: Rc::new(RefCell::new(Counts::default())),
			fault: None,
			remove_dir_fails: None,
			remove_file_fails: None,
			on_read: None,
			on_rename: None,
			after_rename: None,
			on_create_file: None,
			on_pause: None,
			end_at_read: None,
		}
	}

	pub fn failing(at: At, kind: io::ErrorKind) -> Self {
		Self {
			fault: Some((at, kind)),
			..Self::new()
		}
	}

	fn hits(&self, at: At) -> Option<io::Error> {
		match self.fault {
			Some((planned, kind)) if planned == at => Some(io::Error::from(kind)),
			_ => None,
		}
	}
}

struct FaultySink {
	file: Box<dyn Sink>,
	counts: Rc<RefCell<Counts>>,
	fault: Option<(At, io::ErrorKind)>,
}

impl Write for FaultySink {
	fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
		let n = {
			let mut c = self.counts.borrow_mut();
			c.write += 1;
			c.write
		};
		if let Some((At::Write(at), kind)) = self.fault
			&& at == n
		{
			return Err(io::Error::from(kind));
		}
		self.file.write(buf)
	}

	fn flush(&mut self) -> io::Result<()> {
		self.file.flush()
	}
}

impl Sink for FaultySink {
	fn finish(&mut self) -> io::Result<()> {
		let n = {
			let mut c = self.counts.borrow_mut();
			c.finish += 1;
			c.finish
		};
		if let Some((At::Finish(at), kind)) = self.fault
			&& at == n
		{
			return Err(io::Error::from(kind));
		}
		self.file.finish()
	}

	fn facts(&self) -> io::Result<reforgeon_core::output::FileFacts> {
		self.file.facts()
	}
}

struct FaultySource {
	file: fs::File,
	path: PathBuf,
	counts: Rc<RefCell<Counts>>,
	fault: Option<(At, io::ErrorKind)>,
	hook: Option<ReadHook>,
	end_at: Option<u32>,
}

impl Read for FaultySource {
	fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		let n = {
			let mut c = self.counts.borrow_mut();
			c.read += 1;
			c.max_read_ask = c.max_read_ask.max(buf.len());
			c.read
		};
		if let Some(hook) = &self.hook {
			hook(n, &self.path);
		}
		if let Some((At::Read(at), kind)) = self.fault
			&& at == n
		{
			return Err(io::Error::from(kind));
		}
		if self.end_at == Some(n) {
			return Ok(0);
		}
		self.file.read(buf)
	}
}

impl reforgeon_core::output::Source for FaultySource {
	fn facts(&self) -> io::Result<reforgeon_core::output::FileFacts> {
		reforgeon_core::output::Source::facts(&self.file)
	}
}

impl ExportOps for Faulty {
	fn create_dir(&self, path: &Path) -> io::Result<()> {
		let n = {
			let mut c = self.counts.borrow_mut();
			c.create_dir += 1;
			c.create_dir
		};
		if let Some(e) = self.hits(At::CreateDir(n)) {
			return Err(e);
		}
		RealOps.create_dir(path)
	}

	fn create_file(&self, path: &Path) -> io::Result<Box<dyn Sink>> {
		let n = {
			let mut c = self.counts.borrow_mut();
			c.create_file += 1;
			c.created.push(path.to_path_buf());
			c.create_file
		};
		if let Some(hook) = &self.on_create_file {
			hook(n, path);
		}
		if let Some(e) = self.hits(At::CreateFile(n)) {
			return Err(e);
		}
		Ok(Box::new(FaultySink {
			file: RealOps.create_file(path)?,
			counts: Rc::clone(&self.counts),
			fault: self.fault,
		}))
	}

	fn open_source(&self, path: &Path) -> io::Result<Box<dyn reforgeon_core::output::Source>> {
		Ok(Box::new(FaultySource {
			// Not the real open: on Windows that one keeps others from changing the file, and
			// the tests of a file that grows or shrinks need to change it.
			file: fs::File::open(path)?,
			path: path.to_path_buf(),
			counts: Rc::clone(&self.counts),
			fault: self.fault,
			hook: self.on_read.clone(),
			end_at: self.end_at_read,
		}))
	}

	fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
		let n = {
			let mut c = self.counts.borrow_mut();
			c.rename += 1;
			c.rename
		};
		if let Some(hook) = &self.on_rename {
			hook(n, from, to);
		}
		match self.fault {
			Some((At::RenameAlways, kind)) => return Err(io::Error::from(kind)),
			Some((At::RenameFirst(count), kind)) if n <= count => {
				return Err(io::Error::from(kind));
			}
			_ => {}
		}
		RealOps.rename(from, to)?;
		if let Some(hook) = &self.after_rename {
			hook(n, from, to);
		}
		Ok(())
	}

	fn remove_file(&self, path: &Path) -> io::Result<()> {
		self.counts.borrow_mut().remove_file += 1;
		if let Some(kind) = self.remove_file_fails {
			return Err(io::Error::from(kind));
		}
		RealOps.remove_file(path)
	}

	fn remove_dir(&self, path: &Path) -> io::Result<()> {
		self.counts.borrow_mut().remove_dir += 1;
		if let Some(kind) = self.remove_dir_fails {
			return Err(io::Error::from(kind));
		}
		RealOps.remove_dir(path)
	}

	fn pause(&self, how_long: Duration) {
		let n = {
			let mut c = self.counts.borrow_mut();
			c.pauses.push(how_long);
			c.pauses.len()
		};
		if let Some(hook) = &self.on_pause {
			hook(n);
		}
	}
}

/// Asserts that a failure holds no path and no name of the test's folders.
pub fn assert_private(failure: &ExportFailure, rig: &Rig) {
	let text = format!("{failure:?} {}", failure.error);
	for secret in ["secret", rig.tmp.path().to_string_lossy().as_ref()] {
		assert!(!text.contains(secret), "{text}");
	}
}
