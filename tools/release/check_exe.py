"""Program header check (EPIC-024 TASK-460).

check_exe.py --kind pe|elf --cpu x64|arm64 [--subsystem gui|console] FILE...

Every FILE must be a 64-bit executable image (PE for Windows, ELF for Linux)
of the named CPU. With --subsystem (PE only) it must also be a graphical or a
console program: the launcher is `gui` (no terminal), the command line is
`console`. Reads the files, runs nothing. Exit 0 on pass, 1 on
findings (one line each on stderr), 2 on a usage error.
"""

import argparse
import importlib.util
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
MAX_BYTES = 536870912


def _load(name):
	spec = importlib.util.spec_from_file_location(f"release_{name}", HERE / f"{name}.py")
	module = importlib.util.module_from_spec(spec)
	sys.modules[spec.name] = module
	spec.loader.exec_module(module)
	return module


ef = _load("exe_formats")


def check_file(path, kind, cpu, subsystem=None):
	path = pathlib.Path(path)
	try:
		if path.stat().st_size > MAX_BYTES:
			return f"{path.name}: too large", [f"{path.name}: larger than the cap"]
		data = path.read_bytes()
	except OSError as err:
		return f"{path.name}: unreadable", [f"{path.name}: cannot read: {err}"]
	try:
		image = ef.parse_pe(data) if kind == "pe" else ef.parse_elf(data)
	except ef.FormatError as err:
		return f"{path.name}: not usable", [f"{path.name}: {err}"]
	summary = f"{path.name}: {image.kind} {image.cpu} {image.detail}"
	found = [] if image.cpu == cpu else [f"{path.name}: built for {image.cpu}, expected {cpu}"]
	if subsystem and image.detail != subsystem:
		found.append(f"{path.name}: subsystem is {image.detail}, expected {subsystem}")
	return summary, found


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("files", nargs="+", type=pathlib.Path)
	parser.add_argument("--kind", required=True, choices=["pe", "elf"])
	parser.add_argument("--cpu", required=True, choices=["x64", "arm64"])
	parser.add_argument("--subsystem", choices=["gui", "console"])
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	if args.subsystem and args.kind != "pe":
		print("check_exe.py: --subsystem needs --kind pe", file=sys.stderr)
		return 2
	findings = []
	for path in args.files:
		summary, found = check_file(path, args.kind, args.cpu, args.subsystem)
		print(summary)
		findings.extend(found)
	for f in findings:
		print(f, file=sys.stderr)
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
