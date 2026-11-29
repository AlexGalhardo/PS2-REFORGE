//! The built-in file browser (EPIC-025 TASK-485): a layer that lists the folders and the disc
//! images of one folder, so a disc is chosen by clicking and not by typing its path.
//!
//! The window thread never reads a file. A [`Browser`] only decides: every read goes to an
//! [`Executor`] as a job, and its answer comes back through a queue that [`Browser::poll`]
//! drains. At most one read runs and one waits (the newest); an answer that is not the newest, or
//! that arrives after the layer was closed, is dropped. A [`Reader`] is the only code that touches
//! the file system, so a test can replace it.
//!
//! Paths stay `PathBuf` and `OsString` inside this module. What the user sees is cleaned text,
//! and it is never turned back into a path; the only text that becomes a path is what the user
//! typed, and it is screened first. A path that cannot be written as text without loss is refused.
//! No message, state or log holds a path.
//!
//! Residual (same-user race): between the check of a folder or file and the call that opens it, a
//! program running as the same user can replace the item by a link. `std` has no handle-based
//! directory API without `unsafe`, so the item is checked again right before it is opened and
//! once more when it is chosen, and the gap is documented, not closed.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use reforgeon_core::{PathUse, screen_user_path};

use crate::view::text::{MAX_TITLE, sanitize};

/// A folder shows at most this many entries; the user is told when the list is cut.
pub const CAP: usize = 5_000;
/// How many characters of a path the field shows.
const MAX_PATH_SHOWN: usize = 1_024;
/// The reader looks at the cancel flag this often (in directory entries).
const CANCEL_EVERY: usize = 256;

/// What the browser lists and returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
	/// Folders and disc images (`.iso`, `.chd`); a disc image is returned.
	File,
	/// Folders only; the folder that is open is returned.
	Folder,
}

/// One item of a folder, as it is on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	pub name: OsString,
	pub folder: bool,
}

/// What one folder holds, in the list order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
	pub entries: Vec<Entry>,
	/// More than [`CAP`] entries matched: only the first [`CAP`] of the order are here.
	pub cut: bool,
}

/// Why a read gave nothing. Fixed kinds: they never carry a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
	Missing,
	Unreadable,
	/// A link, or not the kind of item that was asked for.
	NotAllowed,
	/// The answer is not wanted any more.
	Cancelled,
}

/// The only code that reads the file system.
pub trait Reader: Send + Sync {
	/// The entries of `dir`: folders, and in [`Mode::File`] disc images. Links and special files
	/// are not listed, and nothing is followed.
	///
	/// # Errors
	/// The folder is missing, cannot be read, is a link or not a folder, or `cancel` was set.
	fn list(&self, dir: &Path, mode: Mode, cancel: &AtomicBool) -> Result<Listing, ReadError>;

	/// Checks again, right before it is used, that `path` is what the user was shown.
	///
	/// # Errors
	/// The item is gone, cannot be read, or is not a regular disc image (or folder).
	fn verify(&self, path: &Path, mode: Mode) -> Result<(), ReadError>;

	/// Those of `paths` that are real folders now (not links), in the same order.
	fn folders(&self, paths: &[PathBuf]) -> Vec<PathBuf>;
}

/// A job for the worker.
pub type Job = Box<dyn FnOnce() + Send>;

/// Where jobs run. The application uses one thread; a test can hold the jobs back.
pub trait Executor {
	fn run(&self, job: Job);
}

/// The file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsReader;

fn read_error(e: &std::io::Error) -> ReadError {
	if e.kind() == std::io::ErrorKind::NotFound {
		ReadError::Missing
	} else {
		ReadError::Unreadable
	}
}

fn is_image(name: &OsStr) -> bool {
	Path::new(name)
		.extension()
		.and_then(OsStr::to_str)
		.is_some_and(|e| e.eq_ignore_ascii_case("iso") || e.eq_ignore_ascii_case("chd"))
}

/// The list order: folders first, then by name without regard to case, then by the exact name,
/// so the order never depends on the file system.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Item {
	file: bool,
	folded: String,
	name: OsString,
}

impl Reader for FsReader {
	fn list(&self, dir: &Path, mode: Mode, cancel: &AtomicBool) -> Result<Listing, ReadError> {
		let meta = std::fs::symlink_metadata(dir).map_err(|e| read_error(&e))?;
		if !meta.file_type().is_dir() {
			return Err(ReadError::NotAllowed);
		}
		let read = std::fs::read_dir(dir).map_err(|e| read_error(&e))?;
		// The smallest `CAP` names are kept while the folder is read, so the memory is bounded
		// and the entries that stay do not depend on the order the file system returns them.
		let mut kept = BTreeSet::new();
		let mut cut = false;
		for (n, item) in read.enumerate() {
			if n % CANCEL_EVERY == 0 && cancel.load(Ordering::Relaxed) {
				return Err(ReadError::Cancelled);
			}
			let Ok(item) = item else { continue };
			let Ok(kind) = item.file_type() else { continue };
			let name = item.file_name();
			let file = if kind.is_symlink() {
				continue;
			} else if kind.is_dir() {
				false
			} else if kind.is_file() && mode == Mode::File && is_image(&name) {
				true
			} else {
				continue;
			};
			kept.insert(Item {
				file,
				folded: name.to_string_lossy().to_lowercase(),
				name,
			});
			if kept.len() > CAP {
				kept.pop_last();
				cut = true;
			}
		}
		Ok(Listing {
			entries: kept
				.into_iter()
				.map(|i| Entry {
					name: i.name,
					folder: !i.file,
				})
				.collect(),
			cut,
		})
	}

	fn verify(&self, path: &Path, mode: Mode) -> Result<(), ReadError> {
		let meta = std::fs::symlink_metadata(path).map_err(|e| read_error(&e))?;
		let kind = meta.file_type();
		let ok = match mode {
			Mode::File => kind.is_file() && path.file_name().is_some_and(is_image),
			Mode::Folder => kind.is_dir(),
		};
		if ok {
			Ok(())
		} else {
			Err(ReadError::NotAllowed)
		}
	}

	fn folders(&self, paths: &[PathBuf]) -> Vec<PathBuf> {
		paths
			.iter()
			.filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir()))
			.cloned()
			.collect()
	}
}

/// One worker thread. Dropping the executor does not wait for it: a read on a drive that does not
/// answer cannot be interrupted, and the program must still be able to end. The thread stops by
/// itself once its queue is empty and closed.
pub struct ThreadExecutor {
	tx: Option<Sender<Job>>,
	thread: Option<JoinHandle<()>>,
}

impl ThreadExecutor {
	#[must_use]
	pub fn new() -> Self {
		let (tx, rx) = mpsc::channel::<Job>();
		let thread = std::thread::Builder::new()
			.name("browser".to_owned())
			.spawn(move || {
				for job in rx {
					job();
				}
			})
			.ok();
		Self {
			tx: Some(tx),
			thread,
		}
	}
}

impl Default for ThreadExecutor {
	fn default() -> Self {
		Self::new()
	}
}

impl Executor for ThreadExecutor {
	fn run(&self, job: Job) {
		if let Some(tx) = &self.tx {
			let _ = tx.send(job);
		}
	}
}

impl Drop for ThreadExecutor {
	fn drop(&mut self) {
		self.tx = None;
		drop(self.thread.take());
	}
}

/// What the layer tells the user. The words are in `ui/screens/browser.slint`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
	Loading,
	Ready,
	/// The folder holds nothing to choose.
	Empty,
	/// The list is cut at [`CAP`].
	Cut,
	Missing,
	Unreadable,
	/// The typed path, or the folder to enter, is not allowed.
	Refused,
	/// The chosen file is not what the list showed any more.
	Changed,
	/// The chosen path cannot be written as text without loss.
	NoText,
}

/// A row of the list, as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
	pub name: String,
	pub folder: bool,
}

enum Req {
	Start { candidates: Vec<PathBuf> },
	List { dir: PathBuf },
	Verify { path: PathBuf },
}

enum Res {
	Listed { dir: PathBuf, listing: Listing },
	Places(Vec<PathBuf>),
	ListFailed(ReadError),
	Verified(PathBuf),
	VerifyFailed,
}

struct Done {
	seq: u64,
	res: Res,
}

type Ticket = (u64, Req, Arc<AtomicBool>);

/// The state of the layer. See the module documentation.
pub struct Browser {
	reader: Arc<dyn Reader>,
	executor: Box<dyn Executor>,
	places: Vec<PathBuf>,
	results: Arc<Mutex<Vec<Done>>>,
	open: bool,
	mode: Mode,
	seq: u64,
	cancel: Arc<AtomicBool>,
	in_flight: Option<u64>,
	queued: Option<Ticket>,
	current: Option<PathBuf>,
	place_paths: Vec<PathBuf>,
	entries: Vec<Entry>,
	rows: Vec<Row>,
	/// Grows each time the rows are replaced, so a window can keep its rows when only the
	/// selection moved.
	rows_version: u64,
	selected: usize,
	phase: Phase,
	shown: String,
	typed_refused: bool,
	changed: bool,
}

/// What the user typed, without the quotes and spaces a paste carries.
fn clean(text: &str) -> &str {
	text.trim().trim_matches('"').trim()
}

/// The root of a local drive (`C:\`) and nothing else: it names no user-chosen item, so it can be
/// listed even though the core screen wants a name under a drive. A network, device or verbatim
/// form is not a plain drive prefix and never passes.
fn is_drive_root(path: &Path) -> bool {
	use std::path::{Component, Prefix};
	let mut parts = path.components();
	matches!(
		(parts.next(), parts.next(), parts.next()),
		(Some(Component::Prefix(p)), Some(Component::RootDir), None) if matches!(p.kind(), Prefix::Disk(_))
	)
}

fn screened(path: &Path) -> Option<PathBuf> {
	if cfg!(windows) && is_drive_root(path) {
		return Some(path.to_path_buf());
	}
	screen_user_path(path, PathUse::Read).ok()
}

fn shown_text(path: &Path) -> String {
	sanitize(&path.to_string_lossy(), MAX_PATH_SHOWN)
}

fn row_of(entry: &Entry) -> Row {
	Row {
		name: sanitize(&entry.name.to_string_lossy(), MAX_TITLE),
		folder: entry.folder,
	}
}

/// The places a user starts from when the typed path gives nothing: the usual folders of the
/// home folder, the home folder, and the main drive. `std` has no safe list of the other drives
/// (asking every letter can block on a network drive), so those are reached by typing.
#[must_use]
pub fn default_places() -> Vec<PathBuf> {
	let mut places = Vec::new();
	let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
	if let Some(home) = std::env::var_os(home).map(PathBuf::from) {
		for sub in ["Downloads", "Documents", "Desktop"] {
			places.push(home.join(sub));
		}
		places.push(home);
	}
	if cfg!(windows) {
		if let Some(drive) = std::env::var_os("SystemDrive") {
			let mut root = PathBuf::from(drive);
			root.push(std::path::MAIN_SEPARATOR_STR);
			places.push(root);
		}
	} else {
		places.push(PathBuf::from("/"));
	}
	places
}

impl Browser {
	#[must_use]
	pub fn new(reader: Arc<dyn Reader>, executor: Box<dyn Executor>, places: Vec<PathBuf>) -> Self {
		Self {
			reader,
			executor,
			places,
			results: Arc::default(),
			open: false,
			mode: Mode::File,
			seq: 0,
			cancel: Arc::new(AtomicBool::new(false)),
			in_flight: None,
			queued: None,
			current: None,
			place_paths: Vec::new(),
			entries: Vec::new(),
			rows: Vec::new(),
			rows_version: 0,
			selected: 0,
			phase: Phase::Loading,
			shown: String::new(),
			typed_refused: false,
			changed: true,
		}
	}

	/// The browser of the application: the file system and one worker thread.
	#[must_use]
	pub fn real() -> Self {
		Self::new(
			Arc::new(FsReader),
			Box::new(ThreadExecutor::new()),
			default_places(),
		)
	}

	#[must_use]
	pub fn is_open(&self) -> bool {
		self.open
	}

	#[must_use]
	pub fn phase(&self) -> Phase {
		self.phase
	}

	/// The folder that is open, as cleaned text for the field. Never a path to use.
	#[must_use]
	pub fn path_text(&self) -> &str {
		&self.shown
	}

	#[must_use]
	pub fn rows(&self) -> &[Row] {
		&self.rows
	}

	#[must_use]
	pub fn rows_version(&self) -> u64 {
		self.rows_version
	}

	#[must_use]
	pub fn selected(&self) -> usize {
		self.selected
	}

	#[must_use]
	pub fn mode(&self) -> Mode {
		self.mode
	}

	/// True once after anything the window shows has changed.
	pub fn take_changed(&mut self) -> bool {
		std::mem::take(&mut self.changed)
	}

	fn set_phase(&mut self, phase: Phase) {
		self.phase = phase;
		self.changed = true;
	}

	fn submit(&mut self, req: Req) {
		self.seq += 1;
		self.cancel.store(true, Ordering::Relaxed);
		self.cancel = Arc::new(AtomicBool::new(false));
		let ticket = (self.seq, req, Arc::clone(&self.cancel));
		self.set_phase(Phase::Loading);
		if self.in_flight.is_some() {
			self.queued = Some(ticket);
		} else {
			self.start(ticket);
		}
	}

	fn start(&mut self, (seq, req, cancel): Ticket) {
		self.in_flight = Some(seq);
		let reader = Arc::clone(&self.reader);
		let results = Arc::clone(&self.results);
		let places = self.places.clone();
		let mode = self.mode;
		self.executor.run(Box::new(move || {
			let res = match req {
				Req::Start { candidates } => {
					let mut found = None;
					for dir in candidates {
						match reader.list(&dir, mode, &cancel) {
							Ok(listing) => {
								found = Some(Res::Listed { dir, listing });
								break;
							}
							Err(ReadError::Cancelled) => {
								found = Some(Res::ListFailed(ReadError::Cancelled));
								break;
							}
							Err(_) => {}
						}
					}
					found.unwrap_or_else(|| Res::Places(reader.folders(&places)))
				}
				Req::List { dir } => match reader.list(&dir, mode, &cancel) {
					Ok(listing) => Res::Listed { dir, listing },
					Err(e) => Res::ListFailed(e),
				},
				Req::Verify { path } => match reader.verify(&path, mode) {
					Ok(()) => Res::Verified(path),
					Err(_) => Res::VerifyFailed,
				},
			};
			results
				.lock()
				.unwrap_or_else(PoisonError::into_inner)
				.push(Done { seq, res });
		}));
	}

	/// Opens the layer. It starts in the folder of `typed` (the path in the field of the
	/// caller), or in the one that holds it, or else in the safe places.
	pub fn open(&mut self, mode: Mode, typed: &str) {
		self.mode = mode;
		self.open = true;
		self.current = None;
		self.place_paths.clear();
		self.entries.clear();
		self.rows.clear();
		self.rows_version += 1;
		self.selected = 0;
		self.shown.clear();
		self.typed_refused = false;
		let mut candidates = Vec::new();
		let typed = clean(typed);
		if !typed.is_empty() && Path::new(typed).is_absolute() {
			match screened(Path::new(typed)) {
				Some(path) => {
					candidates.push(path.clone());
					candidates.extend(path.parent().map(Path::to_path_buf));
				}
				None => self.typed_refused = true,
			}
		}
		self.submit(Req::Start { candidates });
	}

	/// The user typed a folder path (Enter in the field, or its button).
	pub fn go(&mut self, text: &str) {
		let typed = clean(text);
		if typed.is_empty() {
			return;
		}
		if typed == self.shown {
			// The field still shows the folder as it was drawn: nothing new was typed.
			if let Some(dir) = self.current.clone() {
				self.submit(Req::List { dir });
			}
			return;
		}
		self.enter_path(Path::new(typed));
	}

	fn enter_path(&mut self, path: &Path) {
		if !path.is_absolute() {
			self.set_phase(Phase::Refused);
			return;
		}
		match screened(path) {
			Some(dir) => self.submit(Req::List { dir }),
			None => self.set_phase(Phase::Refused),
		}
	}

	/// Enter on a row: a folder is opened, a file is chosen.
	pub fn enter(&mut self, index: usize) {
		let Some(entry) = self.entries.get(index).cloned() else {
			return;
		};
		self.selected = index;
		self.changed = true;
		if entry.folder {
			let dir = match &self.current {
				Some(current) => current.join(&entry.name),
				None => match self.place_paths.get(index) {
					Some(p) => p.clone(),
					None => return,
				},
			};
			self.enter_path(&dir);
		} else if self.mode == Mode::File {
			self.choose_file(&entry);
		}
	}

	fn choose_file(&mut self, entry: &Entry) {
		let Some(current) = &self.current else {
			return;
		};
		let path = current.join(&entry.name);
		// Only a path that is exact text can reach the field of the dialog.
		if path.to_str().is_none() {
			self.set_phase(Phase::NoText);
			return;
		}
		match screened(&path) {
			Some(path) => self.submit(Req::Verify { path }),
			None => self.set_phase(Phase::Refused),
		}
	}

	/// The Choose button: the selected disc image, or in folder mode the folder that is open.
	pub fn choose(&mut self) {
		match self.mode {
			Mode::File => self.enter(self.selected),
			Mode::Folder => {
				let Some(current) = self.current.clone() else {
					return;
				};
				if current.to_str().is_none() {
					self.set_phase(Phase::NoText);
					return;
				}
				match screen_user_path(&current, PathUse::Create) {
					Ok(path) => self.submit(Req::Verify { path }),
					Err(_) => self.set_phase(Phase::Refused),
				}
			}
		}
	}

	/// Selects one row (a click).
	pub fn select(&mut self, index: usize) {
		if index < self.entries.len() && index != self.selected {
			self.selected = index;
			self.changed = true;
		}
	}

	/// Moves the selection inside the list; it stops at both ends.
	pub fn move_by(&mut self, delta: isize) {
		if self.entries.is_empty() {
			return;
		}
		let last = self.entries.len() - 1;
		let to = self.selected.saturating_add_signed(delta).min(last);
		if to != self.selected {
			self.selected = to;
			self.changed = true;
		}
	}

	/// The parent folder; from a place, or from a folder with no parent, the list of places.
	pub fn up(&mut self) {
		let Some(current) = self.current.clone() else {
			return;
		};
		let parent = if self.places.contains(&current) {
			None
		} else {
			current.parent().filter(|p| !p.as_os_str().is_empty())
		};
		if let Some(parent) = parent {
			self.enter_path(parent);
		} else {
			self.typed_refused = false;
			self.submit(Req::Start {
				candidates: Vec::new(),
			});
		}
	}

	/// Closes the layer. A read that is still running is told to stop and its answer is dropped.
	pub fn close(&mut self) {
		self.seq += 1;
		self.cancel.store(true, Ordering::Relaxed);
		self.queued = None;
		self.open = false;
		self.current = None;
		self.place_paths.clear();
		self.entries.clear();
		self.rows.clear();
		self.rows_version += 1;
		self.selected = 0;
		self.shown.clear();
		self.changed = true;
	}

	/// Applies the answers that came in. Returns the path the user chose, as exact text, once
	/// it was checked again; the layer is closed then.
	pub fn poll(&mut self) -> Option<String> {
		let done: Vec<Done> =
			std::mem::take(&mut *self.results.lock().unwrap_or_else(PoisonError::into_inner));
		let mut chosen = None;
		for d in done {
			if self.in_flight == Some(d.seq) {
				self.in_flight = None;
				if let Some(next) = self.queued.take() {
					self.start(next);
				}
			}
			if !self.open || d.seq != self.seq {
				continue;
			}
			if let Some(path) = self.apply(d.res) {
				chosen = Some(path);
			}
		}
		chosen
	}

	fn apply(&mut self, res: Res) -> Option<String> {
		match res {
			Res::Listed { dir, listing } => {
				self.shown = shown_text(&dir);
				self.current = Some(dir);
				self.place_paths.clear();
				self.show(listing.entries, listing.cut);
			}
			Res::Places(paths) => {
				self.shown.clear();
				self.current = None;
				let entries = paths
					.iter()
					.map(|p| Entry {
						name: p
							.file_name()
							.map_or_else(|| p.as_os_str().to_os_string(), OsStr::to_os_string),
						folder: true,
					})
					.collect();
				self.place_paths = paths;
				self.show(entries, false);
				if std::mem::take(&mut self.typed_refused) {
					self.set_phase(Phase::Refused);
				}
			}
			Res::ListFailed(why) => {
				self.set_phase(if why == ReadError::Missing {
					Phase::Missing
				} else {
					Phase::Unreadable
				});
			}
			Res::Verified(path) => match path.to_str() {
				Some(text) => {
					let text = text.to_owned();
					self.close();
					return Some(text);
				}
				None => self.set_phase(Phase::NoText),
			},
			Res::VerifyFailed => self.set_phase(Phase::Changed),
		}
		None
	}

	fn show(&mut self, entries: Vec<Entry>, cut: bool) {
		self.rows = entries.iter().map(row_of).collect();
		self.rows_version += 1;
		self.entries = entries;
		self.selected = 0;
		self.set_phase(if self.entries.is_empty() {
			Phase::Empty
		} else if cut {
			Phase::Cut
		} else {
			Phase::Ready
		});
	}
}

impl Drop for Browser {
	fn drop(&mut self) {
		// A read that is still running stops at its next look at the flag, so the worker can end.
		self.cancel.store(true, Ordering::Relaxed);
	}
}
