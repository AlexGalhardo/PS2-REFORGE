"""Shared test helpers. Scripts are loaded by path because `python -I` keeps
the script directory off sys.path. Every repository here is built by the test."""

import importlib.util
import os
import pathlib
import subprocess
import sys
import tempfile

TOOL_DIR = pathlib.Path(__file__).resolve().parent.parent


def load(name):
	spec = importlib.util.spec_from_file_location(f"engine_import_{name}", TOOL_DIR / f"{name}.py")
	module = importlib.util.module_from_spec(spec)
	sys.modules[spec.name] = module
	spec.loader.exec_module(module)
	return module


def isolated(env=None):
	"""`env` without the Git settings of the person or the system that runs the tests."""
	keep = {k: v for k, v in (os.environ if env is None else env).items()
		if not k.startswith("GIT_") or k.startswith(("GIT_AUTHOR_", "GIT_COMMITTER_"))}
	return keep | {"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull, "GIT_TERMINAL_PROMPT": "0"}


def link_directory(target, link):
	"""Makes a link to a directory: a junction on Windows, where it needs no right."""
	if os.name == "nt":
		import _winapi
		_winapi.CreateJunction(str(target), str(link))
	else:
		os.symlink(target, link, target_is_directory=True)
	return True


def unlink_directory(link):
	"""Removes only the link, never what it leads to."""
	if os.name == "nt":
		os.rmdir(link)
	else:
		os.unlink(link)


def git(cwd, *args, env=None, text=True, input=None):
	result = subprocess.run(
		["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false",
		 "-c", "tag.gpgsign=false", "-c", "core.autocrlf=false", *args],
		cwd=cwd, check=True, capture_output=True, text=text, env=isolated(env), input=input,
		**({"encoding": "utf-8"} if text else {}),
	)
	return result.stdout.strip() if text else result.stdout


class Repo:
	"""A synthetic repository that the test creates in a temporary directory."""

	def __init__(self, parent):
		self.path = pathlib.Path(tempfile.mkdtemp(prefix="repo-", dir=parent))
		git(self.path, "init", "-q", "--template=", "-b", "main")

	def write(self, rel, data, mode=None):
		target = self.path / rel
		target.parent.mkdir(parents=True, exist_ok=True)
		target.write_bytes(data if isinstance(data, bytes) else data.encode("utf-8"))
		if mode:
			git(self.path, "update-index", "--add", "--chmod=" + mode, rel)

	def remove(self, rel):
		git(self.path, "rm", "-q", "-f", rel)

	def commit(self, message="c", author=None, date=None):
		git(self.path, "add", "-A")
		env = None
		if author or date:
			env = dict(os.environ)
			if author:
				env["GIT_AUTHOR_NAME"] = author
				env["GIT_COMMITTER_NAME"] = author
			if date:
				env["GIT_AUTHOR_DATE"] = date
				env["GIT_COMMITTER_DATE"] = date
		git(self.path, "commit", "-q", "--allow-empty", "-m", message, env=env)
		return git(self.path, "rev-parse", "HEAD")

	def branch(self, name, start=None):
		git(self.path, "checkout", "-q", "-b", name, *([start] if start else []))

	def checkout(self, name):
		git(self.path, "checkout", "-q", name)

	def merge(self, name, message="merge"):
		git(self.path, "merge", "-q", "--no-ff", "-m", message, name)
		return git(self.path, "rev-parse", "HEAD")

	def git(self, *args, **kw):
		return git(self.path, *args, **kw)
