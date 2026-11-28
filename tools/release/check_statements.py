"""Non-affiliation statement check (EPIC-017 TASK-315, FR-COMM-013).

check_statements.py [--readme README.md] [--portable README-PORTABLE.txt] [--about FILE]

The canonical sentence lives in tools/release/non_affiliation.txt. Every file
named must contain it (case, white space and Markdown emphasis are ignored).
The About text is checked only when --about is given; otherwise a visible
"skipped" line is printed (EPIC-008 TASK-224 has not provided it yet).
Exit 0 on pass, 1 on findings, 2 on a usage or input error.
"""

import argparse
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
STATEMENT_FILE = HERE / "non_affiliation.txt"


def normalise(text):
	text = re.sub(r"[*_`>]", " ", text)
	return re.sub(r"\s+", " ", text).strip().casefold()


def canonical_statement(path=STATEMENT_FILE):
	return pathlib.Path(path).read_text(encoding="utf-8").strip()


def contains_statement(text, statement):
	return normalise(statement) in normalise(text)


def check_files(files, statement):
	"""files: list of (label, path). Returns findings."""
	findings = []
	for label, path in files:
		try:
			text = pathlib.Path(path).read_text(encoding="utf-8")
		except OSError as err:
			findings.append(f"{label}: cannot read {path}: {err}")
			continue
		if not contains_statement(text, statement):
			findings.append(f"{label}: the non-affiliation statement is missing")
	return findings


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("--readme", type=pathlib.Path, default=REPO / "README.md")
	parser.add_argument("--portable", type=pathlib.Path)
	parser.add_argument("--about", type=pathlib.Path)
	parser.add_argument("--statement", type=pathlib.Path, default=STATEMENT_FILE)
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	try:
		statement = canonical_statement(args.statement)
	except OSError as err:
		print(f"check_statements: {err}", file=sys.stderr)
		return 2
	if not statement:
		print("check_statements: the canonical statement file is empty", file=sys.stderr)
		return 2
	files = [("README", args.readme)]
	if args.portable:
		files.append(("README-PORTABLE", args.portable))
	if args.about:
		files.append(("About text", args.about))
	else:
		print("check_statements: SKIPPED the About text check (EPIC-008 TASK-224 not integrated)")
	findings = check_files(files, statement)
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print("check_statements: statement present in " + ", ".join(label for label, _ in files))
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
