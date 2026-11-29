//! Placing the pinned snapshot and toolchain from verified artifacts.
//!
//! Nothing here downloads on its own: bytes arrive through an [`ArtifactSource`] and are
//! unpacked by an [`Extractor`]. The system `curl` and `tar` implementations only build
//! their command lines in this crate's tests; they are never executed by them.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::EngineError;
use crate::events::LogStream;
use crate::pin::PinnedArchive;
use crate::process::{LogOverflow, ProcessSpec, SuperviseError, Supervision, supervise};
use crate::types::ProcessLimits;

/// Delivers the bytes of a pinned archive to a local file.
pub trait ArtifactSource: Send + Sync {
	/// True when fetching may use the network (then `offline` refuses it).
	fn needs_network(&self) -> bool;

	/// Writes the archive to `dest`, reporting `(bytes_done, bytes_total)`.
	///
	/// The caller verifies size and SHA-256 afterwards; a source is never trusted.
	///
	/// # Errors
	///
	/// Returns [`EngineError::Transfer`] (or [`EngineError::Cancelled`]) on failure.
	fn fetch(
		&self,
		item: &PinnedArchive,
		dest: &Path,
		cancel: &AtomicBool,
		progress: &mut dyn FnMut(u64, u64),
	) -> Result<(), EngineError>;
}

/// Source that copies archives from a local directory, by file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSource {
	dir: PathBuf,
}

impl FileSource {
	/// Creates a source reading `<dir>/<file>`.
	#[must_use]
	pub fn new(dir: PathBuf) -> Self {
		Self { dir }
	}
}

impl ArtifactSource for FileSource {
	fn needs_network(&self) -> bool {
		false
	}

	fn fetch(
		&self,
		item: &PinnedArchive,
		dest: &Path,
		_cancel: &AtomicBool,
		progress: &mut dyn FnMut(u64, u64),
	) -> Result<(), EngineError> {
		let from = self.dir.join(&item.file);
		let bytes = fs::copy(&from, dest).map_err(|e| {
			EngineError::Transfer(format!("local artifact {} unavailable: {e}", item.file))
		})?;
		progress(bytes, bytes);
		Ok(())
	}
}

/// Source that downloads with the system `curl` (HTTPS only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurlSource {
	curl: PathBuf,
}

impl CurlSource {
	/// Creates a source using the given `curl` executable.
	#[must_use]
	pub fn new(curl: PathBuf) -> Self {
		Self { curl }
	}

	/// Command-line arguments for one download. Restricted to HTTPS, including redirects.
	///
	/// # Errors
	///
	/// Returns [`EngineError::Transfer`] when the pin has no HTTPS URL or no size bound.
	pub fn command_args(item: &PinnedArchive, dest: &Path) -> Result<Vec<OsString>, EngineError> {
		let url = item
			.url
			.as_deref()
			.filter(|u| u.starts_with("https://"))
			.ok_or_else(|| {
				EngineError::Transfer(format!("{} has no https:// location pinned", item.name))
			})?;
		if item.size_bytes == 0 {
			return Err(EngineError::Transfer(format!(
				"{} has no pinned size; a download needs a size bound",
				item.name
			)));
		}
		let mut args: Vec<OsString> = [
			// `-q` must come first to take effect: no curlrc from the user's home.
			"-q",
			"--fail",
			"--silent",
			"--show-error",
			"--location",
			"--max-redirs",
			"5",
			"--proto",
			"=https",
			"--proto-redir",
			"=https",
		]
		.iter()
		.map(Into::into)
		.collect();
		args.extend(["--max-filesize".into(), item.size_bytes.to_string().into()]);
		args.extend([
			"--output".into(),
			dest.as_os_str().to_owned(),
			"--url".into(),
			url.into(),
		]);
		Ok(args)
	}
}

/// Builds the transfer error text from curl's exit code and stderr lines. curl echoes the
/// `--output` path and its working directory, so every occurrence of a known host path is
/// replaced by its last component (SDD-000 section 7: no host paths in messages).
fn curl_failure_detail(exit_code: Option<i32>, stderr: &[String], host_paths: &[&Path]) -> String {
	let mut truncated = stderr.len() > DETAIL_MAX_LINES;
	let mut paths: Vec<&Path> = host_paths.to_vec();
	// Longest first, so a path is not partly rewritten through its own parent.
	paths.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
	let lines: Vec<String> = stderr
		.iter()
		.take(DETAIL_MAX_LINES)
		.map(|line| {
			let mut line = line.clone();
			for p in &paths {
				let full = p.to_string_lossy();
				if full.is_empty() || full == "." {
					continue;
				}
				let name = p
					.file_name()
					.map_or_else(|| "<path>".to_owned(), |n| n.to_string_lossy().into_owned());
				line = line.replace(full.as_ref(), &name);
				// curl on Windows may print the path with the other separator.
				let alt = if full.contains('\\') {
					full.replace('\\', "/")
				} else {
					full.replace('/', "\\")
				};
				line = line.replace(&alt, &name);
			}
			// Safety net for paths no known value matched (for example one printed in
			// another code page): drop every remaining absolute path token. The line is cut
			// first, so the scrubbing cost does not grow with a hostile line.
			let mut cut = line.len().min(DETAIL_MAX_BYTES);
			while !line.is_char_boundary(cut) {
				cut -= 1;
			}
			if cut < line.len() {
				truncated = true;
			}
			scrub_absolute_paths(&line[..cut])
		})
		.collect();
	let mut text = lines.join(" | ");
	if text.len() > DETAIL_MAX_BYTES {
		let mut cut = DETAIL_MAX_BYTES;
		while !text.is_char_boundary(cut) {
			cut -= 1;
		}
		text.truncate(cut);
		truncated = true;
	}
	if truncated {
		text.push_str(" ... [truncated]");
	}
	format!("curl exited with {exit_code:?}: {text}")
}

const DETAIL_MAX_LINES: usize = 8;
const DETAIL_MAX_BYTES: usize = 2048;

/// Replaces every absolute path token (`X:\`, `X:/`, `\\?\`, `\\server`, `file://`, or `/`
/// followed by a path component) with `<path>`, one line at a time. A token starts at the
/// beginning of the line or after any character that is not a letter or digit (`error:/x`,
/// a backtick, `{C:\x}`), except inside an `http://` or `https://` URL, which is left alone.
/// Inside such a URL a path after `?`, `=`, `&` or `#` is scrubbed too, a UNC `\\` starts
/// one, and a path start after `|`, `,`, `;`, `>`, `<`, `(`, `+`, `*`, a backtick, `!`, an
/// unopened `)`, `]` or `}`, or (past the authority) `:` or `@` ends the URL.
/// A path ends at a quote, a closing bracket without an opener inside the token, a `: ` or
/// the end of the line; a Unix path also
/// ends at whitespace unless the next word still holds a separator (a name with a space).
///
/// Each line is cut at `DETAIL_MAX_BYTES` first (the rest is dropped), so the cost per line
/// is bounded whatever the caller passes; a long run of whitespace after a Unix path would
/// otherwise make the scan quadratic.
fn scrub_absolute_paths(text: &str) -> String {
	text.lines()
		.map(|line| {
			let mut cut = line.len().min(DETAIL_MAX_BYTES);
			while !line.is_char_boundary(cut) {
				cut -= 1;
			}
			scrub_line(&line[..cut])
		})
		.collect::<Vec<_>>()
		.join("\n")
}

fn scrub_line(line: &str) -> String {
	let chars: Vec<char> = line.chars().collect();
	let mut out = String::with_capacity(line.len());
	let mut i = 0;
	while i < chars.len() {
		let at_start = i == 0 || !chars[i - 1].is_alphanumeric();
		if at_start
			&& (starts_with_ci(&chars[i..], "http://") || starts_with_ci(&chars[i..], "https://"))
		{
			let authority = chars[i..]
				.iter()
				.position(|c| *c == ':')
				.map_or(0, |p| p + 3);
			out.extend(&chars[i..i + authority]);
			i += authority;
			let mut in_path = false;
			let mut depth = 0usize;
			while i < chars.len() && !chars[i].is_whitespace() && !"'\"".contains(chars[i]) {
				let c = chars[i];
				in_path |= c == '/';
				if c == '\\' && chars.get(i + 1) == Some(&'\\') {
					// A UNC path starts inside the URL.
					i = token_end(&chars, i, PathKind::Windows);
					out.push_str("<path>");
					break;
				}
				if ends_url_before_path(c, in_path, depth) && path_kind(&chars[i + 1..]).is_some() {
					break;
				}
				match c {
					'(' | '[' | '{' => depth += 1,
					')' | ']' | '}' => depth = depth.saturating_sub(1),
					_ => {}
				}
				out.push(c);
				i += 1;
				if matches!(c, '?' | '=' | '&' | '#')
					&& let Some(kind) = path_kind(&chars[i..])
				{
					i = token_end(&chars, i, kind);
					out.push_str("<path>");
					// The token ended by its own rules; the rest is plain text again.
					break;
				}
			}
			continue;
		}
		if let Some(kind) = at_start.then(|| path_kind(&chars[i..])).flatten() {
			i = token_end(&chars, i, kind);
			out.push_str("<path>");
		} else {
			out.push(chars[i]);
			i += 1;
		}
	}
	out
}

/// Whether `c`, followed by a path start, ends an `http(s)` URL: the list separators, the
/// characters curl output wraps or joins a URL with, and `:` or `@` once past the authority
/// (before it they are port and userinfo separators). A `)`, `]` or `}` first closes an
/// opener of the URL; `*`, a backtick and `!` always end it.
fn ends_url_before_path(c: char, in_path: bool, depth: usize) -> bool {
	match c {
		'|' | ',' | ';' | '>' | '<' | '(' | '+' | '*' | '`' | '!' => true,
		')' | ']' | '}' => depth == 0,
		':' | '@' => in_path,
		_ => false,
	}
}

fn starts_with_ci(s: &[char], prefix: &str) -> bool {
	prefix.chars().count() <= s.len()
		&& prefix
			.chars()
			.zip(s)
			.all(|(p, c)| p.eq_ignore_ascii_case(c))
}

#[derive(Clone, Copy, PartialEq)]
enum PathKind {
	Windows,
	Unix,
}

fn token_end(chars: &[char], start: usize, kind: PathKind) -> usize {
	let mut i = start;
	// Openers seen inside the token: a closer matching one of them belongs to the path
	// (`Program Files (x86)`), only an unmatched closer ends it.
	let mut open = 0usize;
	while i < chars.len() {
		let c = chars[i];
		if matches!(c, '(' | '[' | '{' | '<') {
			open += 1;
		} else if matches!(c, ')' | ']' | '}' | '>') {
			if open == 0 {
				break;
			}
			open -= 1;
		} else if c == '\'' || c == '"' || (c == ':' && chars.get(i + 1) == Some(&' ')) {
			break;
		}
		if c.is_whitespace() && kind == PathKind::Unix && !next_word_has_separator(chars, i) {
			break;
		}
		i += 1;
	}
	i
}

fn next_word_has_separator(chars: &[char], from: usize) -> bool {
	chars[from..]
		.iter()
		.skip_while(|c| c.is_whitespace())
		.take_while(|c| !c.is_whitespace() && !matches!(**c, '\'' | '"'))
		.any(|c| matches!(c, '/' | '\\'))
}

/// Whether the text after a single leading backslash is a root-relative Windows path
/// (`\Data\x`): a first component of at least two name characters, then a second backslash
/// (or `/`) and one more name character. The two-character minimum keeps text escapes such as `\n`,
/// `\n\t` and `\r\n` from matching; a path with a one-letter first component stays a residual.
fn is_root_relative(rest: &[char]) -> bool {
	let name = |c: &char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '~');
	let len = rest.iter().take_while(|c| name(c)).count();
	// A trailing `$` makes an administrative share name (`\Data$\alice`).
	let len = len + usize::from(len >= 2 && rest.get(len) == Some(&'$'));
	len >= 2 && matches!(rest.get(len), Some('\\' | '/')) && rest.get(len + 1).is_some_and(name)
}

fn path_kind(s: &[char]) -> Option<PathKind> {
	if starts_with_ci(s, "file://") {
		return Some(PathKind::Unix);
	}
	match s {
		[d, ':', '\\' | '/', ..] if d.is_ascii_alphabetic() => Some(PathKind::Windows),
		['\\', '\\', ..] => Some(PathKind::Windows),
		['\\', rest @ ..] if is_root_relative(rest) => Some(PathKind::Windows),
		['/', c, ..] if c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '~') => {
			Some(PathKind::Unix)
		}
		_ => None,
	}
}

impl ArtifactSource for CurlSource {
	fn needs_network(&self) -> bool {
		true
	}

	fn fetch(
		&self,
		item: &PinnedArchive,
		dest: &Path,
		cancel: &AtomicBool,
		progress: &mut dyn FnMut(u64, u64),
	) -> Result<(), EngineError> {
		let args = Self::command_args(item, dest)?;
		let cwd = dest.parent().unwrap_or(Path::new(".")).to_path_buf();
		let cwd_for_detail = cwd.clone();
		let scratch = curl_scratch_dir(&cwd)?;
		let spec = ProcessSpec {
			program: self.curl.clone(),
			args,
			scratch,
			cwd,
			path_dirs: Vec::new(),
			jobs: None,
			scale: None,
			gpu_backend: None,
			settings_snapshot: None,
		};
		let sup = Supervision {
			limits: ProcessLimits {
				wall_clock: Duration::from_hours(2),
				log_bytes: 1024 * 1024,
			},
			log_path: None,
			cancel,
			overflow: LogOverflow::Terminate,
			pid_record: None,
		};
		let mut errors = Vec::new();
		let out = supervise(&spec, &sup, &mut |_| {}, &mut |_: LogStream, l| {
			errors.push(l.to_owned());
		});
		let _ = fs::remove_dir_all(&spec.scratch);
		match out {
			Ok(o) if o.exit_code == Some(0) => {
				let size = fs::metadata(dest).map_or(0, |m| m.len());
				progress(size, size);
				Ok(())
			}
			Ok(o) => Err(EngineError::Transfer(curl_failure_detail(
				o.exit_code,
				&errors,
				&[dest, cwd_for_detail.as_path()],
			))),
			Err(SuperviseError::Cancelled) => Err(EngineError::Cancelled),
			Err(e) => Err(EngineError::Transfer(e.to_string())),
		}
	}
}

/// Lists and unpacks archives.
pub trait Extractor: Send + Sync {
	/// Member paths of the archive, as the archive spells them.
	///
	/// # Errors
	///
	/// Returns [`EngineError::Unpack`] when the archive cannot be listed.
	fn list(&self, archive: &Path, cancel: &AtomicBool) -> Result<Vec<String>, EngineError>;

	/// Unpacks into `dest` (created by the caller, empty).
	///
	/// # Errors
	///
	/// Returns [`EngineError::Unpack`] when unpacking fails.
	fn extract(&self, archive: &Path, dest: &Path, cancel: &AtomicBool) -> Result<(), EngineError>;
}

/// Rejects member paths that could escape the extraction directory.
///
/// # Errors
///
/// Returns [`EngineError::Unpack`] for empty names, NUL, `..` components, absolute paths,
/// drive letters and stream separators.
pub fn validate_member_path(member: &str) -> Result<(), EngineError> {
	let bad = |why: &str| {
		Err(EngineError::Unpack(format!(
			"unsafe archive member {member:?}: {why}"
		)))
	};
	if member.is_empty() || member.contains('\0') {
		return bad("empty or NUL");
	}
	if member.chars().any(char::is_control) {
		return bad("control character");
	}
	if member.starts_with(['/', '\\']) {
		return bad("absolute path");
	}
	if member.contains(':') {
		return bad("drive letter or stream separator");
	}
	if member.split(['/', '\\']).any(|c| c == "..") {
		return bad("parent directory component");
	}
	for comp in member.split(['/', '\\']) {
		if comp != "." && (comp.ends_with('.') || comp.ends_with(' ')) {
			return bad("component ends in a dot or space");
		}
		if is_windows_device_name(comp) {
			return bad("Windows device name");
		}
	}
	Ok(())
}

/// Reserved Windows device names, with or without an extension, in any case: `CON`, `PRN`,
/// `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `CLOCK$`, and `COM`/`LPT` followed by a digit `0`-`9` or
/// a superscript `1`-`3`. The stem is the text before the first dot with trailing dots and
/// spaces removed (Windows ignores them, so `CON .txt` is the console). Mirrored by
/// `is_reserved_device_name` in reforgeon-disc; both are checked against one fixed table.
fn is_windows_device_name(component: &str) -> bool {
	let stem = component
		.split('.')
		.next()
		.unwrap_or_default()
		.trim_end_matches([' ', '.'])
		.to_ascii_uppercase();
	matches!(
		stem.as_str(),
		"CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
	) || stem
		.strip_prefix("COM")
		.or_else(|| stem.strip_prefix("LPT"))
		.is_some_and(|n| {
			let mut it = n.chars();
			matches!(
				(it.next(), it.next()),
				(Some('0'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None)
			)
		})
}

/// Rejects a verbose listing (`tar -tvf`) that holds anything but regular files and
/// directories: symlinks, hardlinks, devices, fifos and unparseable lines.
///
/// The type is the first column of the mode string, which both GNU tar and bsdtar print
/// first. Every member produces a line that starts with its type, so a hostile member
/// cannot hide behind a name that contains a newline; the extra lines such a name
/// produces fail the mode check below.
///
/// # Errors
///
/// Returns [`EngineError::Unpack`] naming the first offending line.
pub fn validate_verbose_listing(lines: &[String]) -> Result<(), EngineError> {
	for line in lines {
		let mode = line.as_bytes().get(..10);
		let kind = mode.and_then(|m| m.first()).copied();
		let well_formed = mode.is_some_and(|m| m.iter().skip(1).all(|b| b"-rwxsStT".contains(b)));
		match (kind, well_formed) {
			(Some(b'-' | b'd'), true) => {}
			(Some(b'l' | b'h'), true) => {
				return Err(EngineError::Unpack(format!(
					"archive member is a link: {line:?}"
				)));
			}
			_ => {
				return Err(EngineError::Unpack(format!(
					"archive member is not a regular file or directory: {line:?}"
				)));
			}
		}
	}
	Ok(())
}

/// Validates every member of a listing.
///
/// # Errors
///
/// Returns the first [`EngineError::Unpack`] found, or one for an empty archive.
pub fn validate_listing(members: &[String]) -> Result<(), EngineError> {
	if members.is_empty() {
		return Err(EngineError::Unpack("the archive lists no members".into()));
	}
	members.iter().try_for_each(|m| validate_member_path(m))
}

/// Extractor using the system `tar` (bsdtar reads tar and zip archives).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemTarExtractor {
	tar: PathBuf,
}

impl SystemTarExtractor {
	/// Creates an extractor using the given `tar` executable.
	#[must_use]
	pub fn new(tar: PathBuf) -> Self {
		Self { tar }
	}

	/// Arguments that list the members of an archive.
	#[must_use]
	pub fn list_args(archive: &Path) -> Vec<OsString> {
		vec!["-tf".into(), archive.as_os_str().to_owned()]
	}

	/// Arguments that list the members with their types.
	#[must_use]
	pub fn list_verbose_args(archive: &Path) -> Vec<OsString> {
		vec!["-tvf".into(), archive.as_os_str().to_owned()]
	}

	/// Arguments that unpack an archive into `dest`.
	#[must_use]
	pub fn extract_args(archive: &Path, dest: &Path) -> Vec<OsString> {
		vec![
			"-xf".into(),
			archive.as_os_str().to_owned(),
			"-C".into(),
			dest.as_os_str().to_owned(),
		]
	}

	fn run(
		&self,
		args: Vec<OsString>,
		cwd: &Path,
		cancel: &AtomicBool,
		lines: &mut Vec<String>,
	) -> Result<(), EngineError> {
		let scratch = tar_scratch_dir(cwd)?;
		let spec = ProcessSpec {
			program: self.tar.clone(),
			args,
			cwd: cwd.to_path_buf(),
			path_dirs: Vec::new(),
			scratch,
			jobs: None,
			scale: None,
			gpu_backend: None,
			settings_snapshot: None,
		};
		let sup = Supervision {
			limits: ProcessLimits {
				wall_clock: Duration::from_hours(1),
				log_bytes: 64 * 1024 * 1024,
			},
			log_path: None,
			cancel,
			overflow: LogOverflow::Terminate,
			pid_record: None,
		};
		let out = supervise(&spec, &sup, &mut |_| {}, &mut |stream, l| {
			if stream == LogStream::Stdout {
				lines.push(l.to_owned());
			}
		});
		let _ = fs::remove_dir_all(&spec.scratch);
		match out {
			Ok(o) if o.exit_code == Some(0) => Ok(()),
			Ok(o) => Err(EngineError::Unpack(format!(
				"tar exited with {:?}",
				o.exit_code
			))),
			Err(SuperviseError::Cancelled) => Err(EngineError::Cancelled),
			Err(e) => Err(EngineError::Unpack(e.to_string())),
		}
	}
}

/// Creates the scratch directory for one tar run: a sibling of `cwd`, never inside it, so
/// extraction into `cwd` can neither see nor overwrite it and the destination holds only
/// members. The directory is created exclusively under a unique name (pid, clock, counter);
/// an existing entry of any kind, a link included, is never accepted. A destination without
/// a parent is refused rather than given a predictable scratch in the system temp directory.
fn tar_scratch_dir(cwd: &Path) -> Result<PathBuf, EngineError> {
	static COUNTER: AtomicU64 = AtomicU64::new(0);
	let refuse = |why: &str| EngineError::Unpack(format!("no safe scratch directory: {why}"));
	let name = cwd
		.file_name()
		.ok_or_else(|| refuse("destination has no name"))?
		.to_string_lossy()
		.into_owned();
	let parent = cwd
		.parent()
		.filter(|p| !p.as_os_str().is_empty())
		.ok_or_else(|| refuse("destination has no parent directory"))?;
	let pid = std::process::id();
	let nanos = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |d| d.as_nanos());
	let candidates = (0..SCRATCH_ATTEMPTS).map(|_| {
		let n = COUNTER.fetch_add(1, Ordering::Relaxed);
		format!("{name}.tar-scratch-{pid}-{nanos:x}-{n}")
	});
	create_exclusive_dir(parent, candidates)
}

const SCRATCH_ATTEMPTS: usize = 16;

/// Creates the scratch directory of one curl run inside `cwd` (it is only `HOME` and the temp
/// directory of the child), under a unique name and exclusively, like the tar scratch; an
/// existing entry of any kind is never accepted. The caller removes it on every path.
fn curl_scratch_dir(cwd: &Path) -> Result<PathBuf, EngineError> {
	static COUNTER: AtomicU64 = AtomicU64::new(0);
	let pid = std::process::id();
	let nanos = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |d| d.as_nanos());
	let candidates = (0..SCRATCH_ATTEMPTS).map(|_| {
		let n = COUNTER.fetch_add(1, Ordering::Relaxed);
		format!("curl-scratch-{pid}-{nanos:x}-{n}")
	});
	create_exclusive_dir(cwd, candidates)
}

/// Creates the first candidate that does not exist yet, with `create_dir` (which fails on an
/// existing file, directory or link), and leaves every existing entry untouched.
fn create_exclusive_dir(
	parent: &Path,
	candidates: impl Iterator<Item = String>,
) -> Result<PathBuf, EngineError> {
	for candidate in candidates {
		let path = parent.join(candidate);
		match fs::create_dir(&path) {
			Ok(()) => return Ok(path),
			Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
			Err(e) => return Err(EngineError::io("creating the scratch directory", &e)),
		}
	}
	Err(EngineError::Unpack(
		"no safe scratch directory: every candidate name exists".into(),
	))
}

impl Extractor for SystemTarExtractor {
	fn list(&self, archive: &Path, cancel: &AtomicBool) -> Result<Vec<String>, EngineError> {
		let cwd = archive.parent().unwrap_or(Path::new("."));
		let mut lines = Vec::new();
		self.run(Self::list_args(archive), cwd, cancel, &mut lines)?;
		let mut verbose = Vec::new();
		self.run(Self::list_verbose_args(archive), cwd, cancel, &mut verbose)?;
		validate_verbose_listing(&verbose)?;
		Ok(lines)
	}

	fn extract(&self, archive: &Path, dest: &Path, cancel: &AtomicBool) -> Result<(), EngineError> {
		self.run(
			Self::extract_args(archive, dest),
			dest,
			cancel,
			&mut Vec::new(),
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn item(url: Option<&str>, size: u64) -> PinnedArchive {
		PinnedArchive {
			name: "fork".into(),
			file: "fork.tar".into(),
			url: url.map(str::to_owned),
			sha256: "0".repeat(64),
			size_bytes: size,
			stage: crate::pin::ArchiveStage::default(),
		}
	}

	#[test]
	fn curl_failure_detail_carries_no_host_paths() {
		let dest = std::env::temp_dir()
			.join("user-profile")
			.join("downloads")
			.join("fork.tar.part");
		let cwd = dest.parent().unwrap().to_path_buf();
		let slash = dest.to_string_lossy().replace('\\', "/");
		let stderr = vec![
			format!(
				"curl: (23) Failure writing output to destination {}",
				dest.display()
			),
			format!("curl: (23) cannot write {slash}"),
			format!("cwd was {}", cwd.display()),
		];
		let text = curl_failure_detail(Some(23), &stderr, &[&dest, &cwd]);
		let root = std::env::temp_dir().to_string_lossy().into_owned();
		assert!(!text.contains(&root), "{text}");
		assert!(!text.contains("user-profile\\"), "{text}");
		assert!(!text.contains("user-profile/"), "{text}");
		assert!(text.contains("curl exited with Some(23)"), "{text}");
		assert!(text.contains("Failure writing output"), "{text}");
		assert!(text.contains("fork.tar.part"), "{text}");
	}

	#[test]
	fn curl_failure_detail_scrubs_unknown_absolute_paths() {
		let stderr = vec![
			r"curl: (23) cannot write Z:\Users\Jos{FFFD}\AppData\x.part: Permission denied"
				.replace("{FFFD}", "\u{fffd}"),
			r"retry Z:/Users/someone/dl and 'D:\other dir\f' failed".to_owned(),
			r"unc \\?\C:\a\b and \\server\share\f here".to_owned(),
			"open /home/someone/.cache/f.part: No such file".to_owned(),
			"see https://example.org/path and and/or".to_owned(),
		];
		let text = curl_failure_detail(Some(23), &stderr, &[]);
		for leak in [
			"Users",
			"Jos",
			"AppData",
			"someone",
			"other dir",
			"server",
			"share",
			"home",
			".cache",
		] {
			assert!(!text.contains(leak), "{leak}: {text}");
		}
		assert!(text.contains("Permission denied"), "{text}");
		assert!(text.contains("No such file"), "{text}");
		assert!(text.contains("https://example.org/path"), "{text}");
		assert!(text.contains("and/or"), "{text}");
	}

	#[test]
	fn scrubber_catches_paths_glued_to_punctuation() {
		let cases = [
			("error:/home/alice/x", "alice"),
			("file:///home/alice/x.part: err", "alice"),
			("see `/home/alice/x`", "alice"),
			("msg|/home/alice/x", "alice"),
			(r"at{Z:\Users\alice}", "alice"),
			(r"*Z:\Users\alice\x", "alice"),
			(r"x>Z:\Users\alice\x", "alice"),
			("file:Z:/Users/alice", "alice"),
		];
		for (input, secret) in cases {
			let out = scrub_absolute_paths(input);
			assert!(!out.contains(secret), "{input} -> {out}");
			assert!(out.contains("<path>"), "{input} -> {out}");
		}
		let url = scrub_absolute_paths("see https://example.org/a/b and HTTP://h/x");
		assert_eq!(url, "see https://example.org/a/b and HTTP://h/x");
		assert!(scrub_absolute_paths("file:///home/alice/x.part: err").ends_with(": err"));
	}

	#[test]
	fn scrubber_catches_root_relative_windows_paths() {
		let cases = [
			(r"\Data\alice\x", "<path>"),
			(r"open \Data\alice\x.part: denied", "open <path>: denied"),
			(r"(\Data\alice\x) denied", "(<path>) denied"),
			(r"see '\Data\alice\x'", "see '<path>'"),
			(r"at:\Data\alice\x", "at:<path>"),
			(r"\Users/alice/x", "<path>"),
			(r"open \Data$\alice\x: denied", "open <path>: denied"),
			(r"\Data$/alice", "<path>"),
		];
		for (input, expected) in cases {
			assert_eq!(scrub_absolute_paths(input), expected, "{input}");
		}
		for kept in [
			r"line one\nline two",
			r"tab\tsep \n\t end",
			r"a\nb",
			r"\n",
			r"word\Data\x",
			r"\Data alone",
		] {
			assert_eq!(scrub_absolute_paths(kept), kept, "{kept}");
		}
	}

	#[test]
	fn scrubber_keeps_diagnostics_around_a_path() {
		let out = scrub_absolute_paths("open /home/alice/x then more");
		assert_eq!(out, "open <path> then more");
		let out = scrub_absolute_paths(r"(Z:\Users\alice\x.part) denied");
		assert_eq!(out, "(<path>) denied");
		let out = scrub_absolute_paths("open /home/alice smith/x then more");
		assert!(
			!out.contains("smith") && out.ends_with("then more"),
			"{out}"
		);
		let stderr = vec![
			"first /home/alice/a".to_owned(),
			"second line kept".to_owned(),
		];
		let text = curl_failure_detail(Some(1), &stderr, &[]);
		assert!(text.contains("second line kept"), "{text}");
		assert!(!text.contains("alice"), "{text}");
	}

	#[test]
	fn scrubber_keeps_brackets_inside_a_path() {
		let cases = [
			(
				r"Z:\Program Files (x86)\alice\x.part: denied",
				"<path>: denied",
			),
			(r"Z:\Users\alice (work)\secret\x", "<path>"),
			(r"D:\Games [PS2]\alice\x", "<path>"),
			(r"Z:\Users\alice\{tmp}\x", "<path>"),
			("/home/alice/dir (1)/secret/x", "<path>"),
			(r"(Z:\x) denied", "(<path>) denied"),
		];
		for (input, expected) in cases {
			assert_eq!(scrub_absolute_paths(input), expected, "{input}");
		}
	}

	#[test]
	fn scrubber_reaches_paths_inside_urls() {
		let cases = [
			("https://h/?f=/home/alice/x", "https://h/?f=<path>"),
			("https://h/x,/home/alice/x", "https://h/x,<path>"),
			("https://h/x|/home/alice/x", "https://h/x|<path>"),
			("https://h/x;/home/alice/x", "https://h/x;<path>"),
			("https://h/?a=1&f=/home/alice/x", "https://h/?a=1&f=<path>"),
			("https://h/#/home/alice/x", "https://h/#<path>"),
			("https://h/a,b;c|d/e", "https://h/a,b;c|d/e"),
		];
		for (input, expected) in cases {
			assert_eq!(scrub_absolute_paths(input), expected, "{input}");
		}
	}

	#[test]
	fn scrubber_ends_a_url_at_a_joiner_before_a_path() {
		let cases = [
			("https://h/x)/home/alice/x", "https://h/x)<path>"),
			("https://h/x>/home/alice/x", "https://h/x><path>"),
			("https://h/x(/home/alice/x", "https://h/x(<path>"),
			("https://h/x:/home/alice/x", "https://h/x:<path>"),
			("https://h/x@/home/alice/x", "https://h/x@<path>"),
			("https://h/x+/home/alice/x", "https://h/x+<path>"),
			("https://h/x*/home/alice/x", "https://h/x*<path>"),
			("https://h/x]/home/alice/x", "https://h/x]<path>"),
			("https://h/x}/home/alice/x", "https://h/x}<path>"),
			("https://h/x`/home/alice/x", "https://h/x`<path>"),
			("https://h/x!/home/alice/x", "https://h/x!<path>"),
			(r"https://h/x\\server\share\alice", "https://h/x<path>"),
			("https://h/x)Z:\\Users\\alice", "https://h/x)<path>"),
			(
				"https://h/?f=/home/alice)/home/bob",
				"https://h/?f=<path>)<path>",
			),
			("https://h/?f=/home/alice)", "https://h/?f=<path>)"),
		];
		for (input, expected) in cases {
			assert_eq!(scrub_absolute_paths(input), expected, "{input}");
		}
		for kept in [
			"https://h:8080/a/b",
			"https://user@h/a/b",
			"https://h/a+b/c",
			"https://h/a:b/c@d",
			"https://h/wiki/Foo_(bar)/baz",
			"https://h/a[1]/b{2}/c",
			"https://h/a*b!c/d",
			"(https://h/a/b) next",
			"<https://h/a/b> next",
		] {
			assert_eq!(scrub_absolute_paths(kept), kept, "{kept}");
		}
	}

	#[test]
	fn curl_scratch_dir_failure_stays_an_io_error() {
		let missing = std::env::temp_dir().join("reforgeon-no-such-parent-td029/inner");
		let err = curl_scratch_dir(&missing).expect_err("the parent does not exist");
		assert!(matches!(err, EngineError::Io { .. }), "{err:?}");
		assert_eq!(err.code(), Some("RF-IO-001"));
	}

	#[test]
	fn long_hostile_line_is_bounded() {
		let time = |n: usize| {
			let line = format!("/a{}x/", " ".repeat(n));
			let start = std::time::Instant::now();
			let text = curl_failure_detail(Some(1), &[line], &[]);
			assert!(text.len() <= 2048 + 64, "{}", text.len());
			start.elapsed()
		};
		let small = time(4096);
		let big = time(200_000);
		assert!(
			big < small * 20 + std::time::Duration::from_millis(100),
			"small {small:?}, big {big:?}"
		);
	}

	#[test]
	fn scrubber_bounds_its_own_input() {
		let time = |n: usize| {
			let line = format!("/a{}x/", " ".repeat(n));
			let start = std::time::Instant::now();
			let out = scrub_absolute_paths(&line);
			assert!(out.len() <= DETAIL_MAX_BYTES + 64, "{}", out.len());
			start.elapsed()
		};
		let small = time(4096);
		let big = time(400_000);
		assert!(
			big < small * 20 + std::time::Duration::from_millis(100),
			"small {small:?}, big {big:?}"
		);
		let many_lines = "/home/alice/x\n".repeat(10);
		assert_eq!(
			scrub_absolute_paths(&many_lines),
			"<path>\n".repeat(10).trim_end()
		);
		let wide = format!("{}é", "a".repeat(DETAIL_MAX_BYTES - 1));
		assert!(scrub_absolute_paths(&wide).len() <= DETAIL_MAX_BYTES);
	}

	#[test]
	fn curl_failure_detail_is_capped() {
		let lines: Vec<String> = (0..50)
			.map(|i| format!("line {i} {}", "x".repeat(900)))
			.collect();
		let text = curl_failure_detail(Some(1), &lines, &[]);
		assert!(text.len() <= 2048 + 64, "{}", text.len());
		assert!(text.ends_with("[truncated]"), "{text}");
		assert!(text.contains("line 0"), "{text}");
		assert!(!text.contains("line 20 "), "{text}");
		let few = curl_failure_detail(Some(1), &["short".to_owned()], &[]);
		assert!(!few.contains("truncated"), "{few}");
		let many: Vec<String> = (0..9).map(|i| format!("l{i}")).collect();
		let text = curl_failure_detail(Some(1), &many, &[]);
		assert!(text.contains("l7") && !text.contains("l8"), "{text}");
		assert!(text.ends_with("[truncated]"), "{text}");
	}

	#[test]
	fn curl_arguments_are_https_only_and_exact() {
		let dest = Path::new("cache/downloads/fork.tar.part");
		let args =
			CurlSource::command_args(&item(Some("https://example.invalid/fork.tar"), 123), dest)
				.unwrap();
		let text: Vec<_> = args
			.iter()
			.map(|a| a.to_string_lossy().into_owned())
			.collect();
		assert_eq!(
			text,
			[
				"-q",
				"--fail",
				"--silent",
				"--show-error",
				"--location",
				"--max-redirs",
				"5",
				"--proto",
				"=https",
				"--proto-redir",
				"=https",
				"--max-filesize",
				"123",
				"--output",
				"cache/downloads/fork.tar.part",
				"--url",
				"https://example.invalid/fork.tar",
			]
		);
		// An unbounded download is never started.
		let e = CurlSource::command_args(&item(Some("https://example.invalid/x"), 0), dest)
			.unwrap_err();
		assert_eq!(e.code(), Some("RF-NET-002"));
	}

	#[test]
	fn curl_refuses_non_https_and_missing_urls() {
		let dest = Path::new("x");
		for url in [
			None,
			Some("http://example.invalid/x"),
			Some("file:///etc/passwd"),
			Some("ftp://h/x"),
		] {
			let e = CurlSource::command_args(&item(url, 0), dest).unwrap_err();
			assert_eq!(e.code(), Some("RF-NET-002"));
		}
	}

	#[test]
	fn tar_arguments_are_exact() {
		let a = Path::new("dl/fork.tar");
		assert_eq!(SystemTarExtractor::list_args(a), ["-tf", "dl/fork.tar"]);
		assert_eq!(
			SystemTarExtractor::list_verbose_args(a),
			["-tvf", "dl/fork.tar"]
		);
		assert_eq!(
			SystemTarExtractor::extract_args(a, Path::new("engine/x.partial")),
			["-xf", "dl/fork.tar", "-C", "engine/x.partial"]
		);
	}

	fn lines(text: &[&str]) -> Vec<String> {
		text.iter().map(|l| (*l).to_owned()).collect()
	}

	#[test]
	fn verbose_listings_with_regular_members_pass() {
		let gnu = [
			"drwxr-xr-x user/group 0 2024-01-01 00:00 scripts/",
			"-rwxr-xr-x user/group 1234 2024-01-01 00:00 scripts/port.sh",
			"-rw-r--r-- user/group 5 2024-01-01 00:00 a b/c d.txt",
		];
		let bsd = [
			"drwxr-xr-x  0 user group       0 Jan  1  2024 scripts/",
			"-rw-r--r--  0 user group    1234 Jan  1  2024 scripts/port.sh",
			"-rwsr-xr-t  0 user group       1 Jan  1  2024 odd-bits",
		];
		validate_verbose_listing(&lines(&gnu)).unwrap();
		validate_verbose_listing(&lines(&bsd)).unwrap();
	}

	#[test]
	fn link_and_special_members_are_rejected() {
		for l in [
			"lrwxrwxrwx user/group 0 2024-01-01 00:00 a -> /etc/passwd",
			"hrw-r--r-- user/group 0 2024-01-01 00:00 b link to a",
			"lrwxr-xr-x  0 user group 0 Jan  1  2024 a -> ../x",
			"hr--r--r--  0 user group 0 Jan  1  2024 b link to a",
			"crw-rw-rw- user/group 1,3 2024-01-01 00:00 dev",
			"brw-rw---- user/group 8,0 2024-01-01 00:00 disk",
			"prw-r--r-- user/group 0 2024-01-01 00:00 fifo",
			"srwxr-xr-x user/group 0 2024-01-01 00:00 sock",
		] {
			let listing = lines(&["-rw-r--r-- u/g 1 2024-01-01 00:00 ok", l]);
			assert_eq!(
				validate_verbose_listing(&listing).unwrap_err().code(),
				Some("RF-ENGINE-003"),
				"{l}"
			);
		}
	}

	#[test]
	fn unparseable_verbose_lines_are_rejected() {
		for l in [
			"",
			"short",
			"continuation of a name with a newline",
			"-rw-r--r",
		] {
			assert!(validate_verbose_listing(&lines(&[l])).is_err(), "{l:?}");
		}
	}

	#[test]
	fn control_characters_in_member_names_are_rejected() {
		for m in ["a\nb", "a\rb", "a\tb", "a\u{1b}[31mb", "a\u{7f}"] {
			assert!(validate_member_path(m).is_err(), "{m:?}");
		}
	}

	#[test]
	fn hostile_member_paths_are_rejected() {
		for m in [
			"",
			"../evil",
			"a/../../evil",
			"a\\..\\evil",
			"/etc/passwd",
			"\\\\server\\share",
			"C:\\Windows\\x",
			"c:/x",
			"a/b:stream",
			"nul\0byte",
			"con",
			"a/NUL",
			"a/aux.txt",
			"COM1",
			"lpt9.log",
			"x/Prn.tar.gz",
			"dir./x",
			"a/b ",
			"trailing.",
			"a /b",
			"COM\u{b9}",
			"com\u{b2}.txt",
			"a/LPT\u{b3}",
			"lpt\u{b9}.log",
			"CON .txt",
			"a/nul..txt",
			"aux  .x",
			"prn . .y",
			"com0.txt",
			"LPT0",
			"a/CLOCK$",
			"CONIN$",
			"conout$.x",
		] {
			assert_eq!(
				validate_member_path(m).unwrap_err().code(),
				Some("RF-ENGINE-003"),
				"{m:?}"
			);
		}
		for m in [
			"scripts/port.sh",
			"a b/c d.txt",
			"dir/",
			"..hidden/x",
			"a/b..c",
			"./scripts/port.sh",
			"console/x",
			"com10",
			"lpt/x",
			"clock/x",
		] {
			validate_member_path(m).unwrap();
		}
		assert!(validate_listing(&[]).is_err());
		assert!(validate_listing(&["ok".into(), "../bad".into()]).is_err());
	}

	/// Keep byte-identical with the same table in the other crate (reforgeon-engine
	/// `prepare.rs` and reforgeon-disc `iso9660.rs`): the crates share no code, so this
	/// table is what keeps their device-name rules in step.
	const DEVICE_NAME_TABLE: &[(&str, bool)] = &[
		("CON", true),
		("con", true),
		("Prn.txt", true),
		("AUX.tar.gz", true),
		("NUL", true),
		("nul.", true),
		("CON .TXT", true),
		("CON  ", true),
		("CON. .", true),
		("CONIN$", true),
		("conout$.x", true),
		("CLOCK$", true),
		("COM0", true),
		("COM1", true),
		("COM9.BIN", true),
		("LPT0", true),
		("lpt9.txt", true),
		("COM\u{b9}", true),
		("LPT\u{b2}.TXT", true),
		("COM\u{b3}", true),
		("CONSOLE", false),
		("COM10", false),
		("COM\u{b9}\u{b2}", false),
		("COM", false),
		("LPT", false),
		("COMA", false),
		("NULL.TXT", false),
		("A.CON", false),
		("PRNT", false),
		("AUXILIARY", false),
		("CONIN", false),
		("CLOCK", false),
		(".CON", false),
		("", false),
	];

	#[test]
	fn device_name_rules_match_the_shared_table() {
		for (name, reserved) in DEVICE_NAME_TABLE {
			assert_eq!(is_windows_device_name(name), *reserved, "{name:?}");
		}
	}

	#[test]
	fn tar_scratch_sits_outside_the_destination() {
		let dir = tempfile::tempdir().unwrap();
		let dest = dir.path().join("dest");
		let scratch = tar_scratch_dir(&dest).unwrap();
		assert!(scratch.is_dir());
		assert!(!scratch.starts_with(&dest), "{}", scratch.display());
		assert_eq!(scratch.parent(), dest.parent());
		assert_ne!(scratch, dest);
		let second = tar_scratch_dir(&dest).unwrap();
		assert_ne!(scratch, second);
	}

	#[test]
	fn curl_scratch_is_unique_exclusive_and_inside_the_working_directory() {
		let dir = tempfile::tempdir().unwrap();
		fs::create_dir(dir.path().join("curl-scratch")).unwrap();
		fs::write(dir.path().join("curl-scratch").join("keep"), b"x").unwrap();
		let first = curl_scratch_dir(dir.path()).unwrap();
		let second = curl_scratch_dir(dir.path()).unwrap();
		assert!(first.is_dir() && second.is_dir());
		assert_ne!(first, second);
		assert_eq!(first.parent(), Some(dir.path()));
		assert_ne!(first, dir.path().join("curl-scratch"));
		assert!(dir.path().join("curl-scratch").join("keep").is_file());
		assert!(curl_scratch_dir(&dir.path().join("missing")).is_err());
	}

	#[test]
	fn curl_fetch_removes_its_scratch_when_the_program_cannot_run() {
		let dir = tempfile::tempdir().unwrap();
		let source = CurlSource::new(dir.path().join("no-such-curl"));
		let dest = dir.path().join("fork.tar.part");
		let cancel = AtomicBool::new(false);
		let it = item(Some("https://example.invalid/fork.tar"), 1);
		assert!(source.fetch(&it, &dest, &cancel, &mut |_, _| {}).is_err());
		let left: Vec<_> = fs::read_dir(dir.path())
			.unwrap()
			.map(|e| e.unwrap().file_name())
			.collect();
		assert!(left.is_empty(), "{left:?}");
	}

	#[test]
	fn tar_scratch_refuses_a_destination_without_a_parent() {
		assert!(tar_scratch_dir(Path::new("")).is_err());
		assert!(tar_scratch_dir(Path::new("/")).is_err());
		assert!(tar_scratch_dir(Path::new("rel")).is_err());
	}

	#[test]
	fn tar_scratch_never_accepts_an_existing_entry() {
		let dir = tempfile::tempdir().unwrap();
		fs::create_dir(dir.path().join("s-a")).unwrap();
		fs::write(dir.path().join("s-a").join("keep"), b"x").unwrap();
		fs::write(dir.path().join("s-b"), b"file").unwrap();
		let made = create_exclusive_dir(
			dir.path(),
			["s-a", "s-b", "s-c"].iter().map(|s| (*s).to_owned()),
		)
		.unwrap();
		assert_eq!(made, dir.path().join("s-c"));
		assert!(dir.path().join("s-a").join("keep").is_file());
		let none = create_exclusive_dir(dir.path(), ["s-a", "s-b"].iter().map(|s| (*s).to_owned()));
		assert!(none.is_err());
	}

	/// One-member ustar archive, built by hand so the test needs no archiver.
	fn ustar_with_one_file(name: &str, data: &[u8]) -> Vec<u8> {
		let mut h = [0u8; 512];
		h[..name.len()].copy_from_slice(name.as_bytes());
		h[100..107].copy_from_slice(b"0000644");
		h[108..115].copy_from_slice(b"0000000");
		h[116..123].copy_from_slice(b"0000000");
		h[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
		h[136..147].copy_from_slice(b"00000000000");
		h[148..156].copy_from_slice(b"        ");
		h[156] = b'0';
		h[257..263].copy_from_slice(b"ustar\0");
		h[263..265].copy_from_slice(b"00");
		let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
		h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
		let mut out = h.to_vec();
		out.extend_from_slice(data);
		out.resize(512 + data.len().div_ceil(512) * 512 + 1024, 0);
		out
	}

	#[test]
	fn extraction_leaves_only_archive_members_in_the_destination() {
		let Ok(tar) = crate::native::trusted_program("tar") else {
			eprintln!("skipped: no trusted tar location");
			return;
		};
		if !tar.is_file() {
			eprintln!("skipped: {} is not present", tar.display());
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let archive = dir.path().join("a.tar");
		fs::write(&archive, ustar_with_one_file("member.txt", b"hello")).unwrap();
		let dest = dir.path().join("dest");
		fs::create_dir(&dest).unwrap();
		let cancel = AtomicBool::new(false);
		SystemTarExtractor::new(tar)
			.extract(&archive, &dest, &cancel)
			.unwrap();
		let names: Vec<_> = fs::read_dir(&dest)
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		assert_eq!(names, ["member.txt"]);
		let leftovers: Vec<_> = fs::read_dir(dir.path())
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.filter(|n| n.contains("scratch"))
			.collect();
		assert!(leftovers.is_empty(), "{leftovers:?}");
	}
}
