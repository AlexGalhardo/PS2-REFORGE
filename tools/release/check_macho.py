"""Mach-O release check (EPIC-024 TASK-453).

check_macho.py FILE... [--min-os 11.0 | --min-os-file FILE] [--cpu arm64|x86_64] [--no-signature-required]

Every FILE must be a thin 64-bit Mach-O executable of the CPU named by --cpu (default arm64) built for the
deployment target and carrying an ad-hoc code signature without a
certificate. The deployment target defaults to the one file that holds it
(tools/release/macos-deployment-target.txt). Reads the files, runs nothing.
Exit 0 on pass, 1 on findings (one line each on stderr), 2 on a usage error.
"""

import argparse
import importlib.util
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent


def _load_macho():
	spec = importlib.util.spec_from_file_location("release_macho", HERE / "macho.py")
	module = importlib.util.module_from_spec(spec)
	sys.modules[spec.name] = module
	spec.loader.exec_module(module)
	return module


macho = _load_macho()
MAX_BYTES = 536870912


def check_file(path, want_minos, require_signature=True, cpu=None):
	"""Return (summary line, findings) for one file."""
	path = pathlib.Path(path)
	try:
		size = path.stat().st_size
		if size > MAX_BYTES:
			return f"{path.name}: too large", [f"{path.name}: {size} bytes exceed the cap"]
		data = path.read_bytes()
	except OSError as err:
		return f"{path.name}: unreadable", [f"{path.name}: cannot read: {err}"]
	try:
		info = macho.parse(data)
	except macho.MachOError as err:
		return f"{path.name}: not usable", [f"{path.name}: {err}"]
	found = macho.problems(info, want_minos, cpu=cpu or macho.CPU_TYPE_ARM64)
	if not require_signature:
		found = [f for f in found if "signature" not in f]
	signature = "none" if not info.has_signature else ("ad hoc" if info.adhoc else "identity")
	summary = f"{path.name}: arm64={info.is_arm64} minos={info.minos_text} signature={signature}"
	return summary, [f"{path.name}: {f}" for f in found]


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("files", nargs="+", type=pathlib.Path)
	group = parser.add_mutually_exclusive_group()
	group.add_argument("--min-os")
	group.add_argument("--min-os-file", type=pathlib.Path, default=macho.TARGET_FILE)
	parser.add_argument("--no-signature-required", action="store_true")
	parser.add_argument("--cpu", choices=["arm64", "x86_64"], default="arm64")
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	try:
		want = macho.parse_version_text(args.min_os) if args.min_os else macho.deployment_target(args.min_os_file)[1]
	except macho.MachOError as err:
		print(f"check_macho: {err}", file=sys.stderr)
		return 2
	findings = []
	for path in args.files:
		cpu = macho.CPU_TYPE_ARM64 if args.cpu == "arm64" else macho.CPU_TYPE_X86_64
		summary, found = check_file(path, want, not args.no_signature_required, cpu)
		print(summary)
		findings.extend(found)
	for f in findings:
		print(f, file=sys.stderr)
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
