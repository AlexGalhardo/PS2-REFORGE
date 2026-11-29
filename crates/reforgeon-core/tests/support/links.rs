//! Links for the tests: a directory link (a junction on Windows, which needs no privilege),
//! a file symlink, and the rule for a test that cannot make one (skip with a reason, but
//! fail under `CI`, where a silent skip would hide a regression).

use std::path::{Path, PathBuf};

/// Outcome of a link attempt: `Err` carries the reason the link could not be made.
pub type LinkResult = Result<(), String>;

/// A skipped link test is allowed outside CI only.
pub fn link_skip_is_allowed(ci: bool) -> bool {
	!ci
}

/// Prints why a link test is skipped and returns false; panics under `CI`.
pub fn link_made_or_skip(result: LinkResult) -> bool {
	match result {
		Ok(()) => true,
		Err(why) => {
			eprintln!("skipped: cannot create a link here: {why}");
			assert!(
				link_skip_is_allowed(std::env::var_os("CI").is_some()),
				"link test cannot run under CI: {why}"
			);
			false
		}
	}
}

/// `cmd` reinterprets these in a command line, so a path holding one is not passed on.
pub fn cmd_metacharacter(path: &Path) -> Option<char> {
	path.to_string_lossy()
		.chars()
		.find(|c| "&|^%<>()\"".contains(*c))
}

/// Absolute `cmd.exe` of the Windows system directory (never a search-path lookup).
pub fn system_cmd_exe(system_root: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
	let root = system_root
		.map(PathBuf::from)
		.filter(|p| p.is_absolute())
		.ok_or_else(|| "SystemRoot and windir are not absolute paths".to_owned())?;
	let cmd = root.join("System32").join("cmd.exe");
	if cmd.is_file() {
		Ok(cmd)
	} else {
		Err(format!("{} is not present", cmd.display()))
	}
}

/// Creates a directory link: a junction on Windows, a symlink elsewhere.
pub fn try_dir_link(target: &Path, link: &Path) -> LinkResult {
	#[cfg(windows)]
	{
		for p in [target, link] {
			if let Some(c) = cmd_metacharacter(p) {
				return Err(format!("a path holds the cmd metacharacter {c:?}"));
			}
		}
		let root = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir"));
		let cmd = system_cmd_exe(root)?;
		let status = std::process::Command::new(cmd)
			.args(["/C", "mklink", "/J"])
			.arg(link)
			.arg(target)
			.stdout(std::process::Stdio::null())
			.stderr(std::process::Stdio::null())
			.status()
			.map_err(|e| format!("cmd.exe did not start: {e}"))?;
		if status.success() {
			Ok(())
		} else {
			Err(format!("mklink /J exited with {:?}", status.code()))
		}
	}
	#[cfg(unix)]
	{
		std::os::unix::fs::symlink(target, link).map_err(|e| format!("symlink failed: {e}"))
	}
	#[cfg(not(any(windows, unix)))]
	{
		let _ = (target, link);
		Err("no directory links on this platform".to_owned())
	}
}

/// [`try_dir_link`] for paths that hold `;`, `(`, `&` and the like: on Windows both paths are
/// put in quotes in the `cmd.exe` command line, so only a `"` or a `%` (which `cmd` expands even
/// in quotes) stops the attempt. The plain function is kept as it is for its older callers.
pub fn try_dir_link_quoted(target: &Path, link: &Path) -> LinkResult {
	#[cfg(windows)]
	{
		use std::os::windows::process::CommandExt;

		for p in [target, link] {
			if p.to_string_lossy().contains(['"', '%']) {
				return Err("a path holds a quote or a percent sign".to_owned());
			}
		}
		let root = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir"));
		let cmd = system_cmd_exe(root)?;
		let status = std::process::Command::new(cmd)
			.raw_arg(format!(
				"/C mklink /J \"{}\" \"{}\"",
				link.display(),
				target.display()
			))
			.stdout(std::process::Stdio::null())
			.stderr(std::process::Stdio::null())
			.status()
			.map_err(|e| format!("cmd.exe did not start: {e}"))?;
		if status.success() {
			Ok(())
		} else {
			Err(format!("mklink /J exited with {:?}", status.code()))
		}
	}
	#[cfg(not(windows))]
	{
		try_dir_link(target, link)
	}
}

/// Creates a file symlink; `Err` holds the reason when the platform or privileges forbid it.
pub fn try_file_symlink(target: &Path, link: &Path) -> LinkResult {
	#[cfg(windows)]
	let made = std::os::windows::fs::symlink_file(target, link);
	#[cfg(unix)]
	let made = std::os::unix::fs::symlink(target, link);
	#[cfg(not(any(windows, unix)))]
	let made: std::io::Result<()> = Err(std::io::Error::other("no symlinks"));
	made.map_err(|e| format!("symlink failed: {e}"))
}
