"""Shared test helpers. Scripts are loaded by path because `python -I` keeps
the script directory off sys.path."""

import importlib.util
import pathlib
import subprocess
import sys

RELEASE_DIR = pathlib.Path(__file__).resolve().parent.parent
REPO_ROOT = RELEASE_DIR.parent.parent


def load(name):
	spec = importlib.util.spec_from_file_location(f"release_{name}", RELEASE_DIR / f"{name}.py")
	module = importlib.util.module_from_spec(spec)
	sys.modules[spec.name] = module
	spec.loader.exec_module(module)
	return module


def git(cwd, *args):
	return subprocess.run(
		["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false",
		 "-c", "tag.gpgsign=false", *args],
		cwd=cwd, check=True, capture_output=True, text=True,
	).stdout.strip()
