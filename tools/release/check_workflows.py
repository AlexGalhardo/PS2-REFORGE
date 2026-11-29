"""Workflow lint for the release workflows (EPIC-017 TASK-320, TASK-321, TASK-322).

check_workflows.py <workflow.yml>...

This is NOT a YAML validator. It reads a small, strict subset of YAML (block
mappings and lists, block scalars, simple flow lists, `{}`) and fails closed
on anything else. It checks the properties that matter for a privileged
workflow: least permissions, pinned actions, no untrusted expression in a
shell, no unexpected secret, draft-only releases. Exit 0 on pass, 1 on
findings, 2 on a usage error.

Rules that name jobs (`publish`, `attest`, `sign`) are written so that a job
`sign` can be added later: it may use `MINISIGN_*` secrets, nothing else may.
"""

import argparse
import functools
import pathlib
import re
import sys
import tomllib

HERE = pathlib.Path(__file__).resolve().parent
ALLOWED_ACTIONS = {
	"actions/checkout",
	"actions/upload-artifact",
	"actions/download-artifact",
	"actions/attest-build-provenance",
	"Swatinem/rust-cache",
}
# Jobs that may hold a write permission, and which ones.
WRITE_PERMISSIONS = {
	"publish": {"contents"},
	"attest": {"attestations", "id-token"},
}
SECRET_JOBS = {"sign": re.compile(r"^MINISIGN_[A-Z0-9_]+$")}
MAX_RETENTION_DAYS = 7
SHA_RE = re.compile(r"^[0-9a-f]{40}$")
KEY_RE = re.compile(r"""^(?P<k>"[^"]*"|'[^']*'|[A-Za-z0-9_][\w.\-/*]*)\s*:(?:\s+(?P<v>.*))?$""")


class YamlError(Exception):
	pass


@functools.lru_cache(maxsize=None)
def strip_comment(line):
	out, quote = [], None
	for i, ch in enumerate(line):
		if quote:
			if ch == quote:
				quote = None
		elif ch in "\"'":
			quote = ch
		elif ch == "#" and (i == 0 or line[i - 1] in " \t"):
			break
		out.append(ch)
	return "".join(out).rstrip()


def unquote(text):
	text = text.strip()
	if len(text) >= 2 and text[0] == text[-1] and text[0] in "\"'":
		return text[1:-1]
	return text


def scalar(text):
	text = text.strip()
	if text in ("", "~", "null"):
		return None
	if text.startswith(("&", "*", "!", "|*")):
		raise YamlError(f"anchors, aliases and tags are not supported: {text[:30]!r}")
	if text.startswith("[") and text.endswith("]"):
		inner = text[1:-1].strip()
		if "[" in inner or "{" in inner:
			raise YamlError("nested flow collections are not supported")
		return [scalar(p) for p in split_flow(inner)] if inner else []
	if text.startswith("["):
		raise YamlError(f"unbalanced flow list: {text[:30]!r}")
	if text.startswith("{") and not text.startswith("${{"):
		if text == "{}":
			return {}
		raise YamlError(f"flow mappings are not supported: {text[:30]!r}")
	if text[0] in "\"'":
		if len(text) < 2 or text[-1] != text[0] or text[0] in text[1:-1] or "\\" in text:
			raise YamlError(f"a quoted value with an escape, an inner quote or no closing quote: {text[:30]!r}")
	elif re.search(r":(\s|$)", text):
		raise YamlError(f"a plain value that holds ': ' can be read in two ways: {text[:30]!r}")
	text = unquote(text)
	if re.fullmatch(r"[0-9]+", text):
		return int(text)
	return text


def split_flow(inner):
	"""Items of a flat flow list; a quote that is not closed, or a comma inside quotes, is refused."""
	items, current, quote = [], [], None
	for ch in inner:
		if quote:
			if ch == quote:
				quote = None
			elif ch == ",":
				raise YamlError("a comma inside a quoted flow item can be read in two ways")
			current.append(ch)
		elif ch in "\"'":
			quote = ch
			current.append(ch)
		elif ch == ",":
			items.append("".join(current))
			current = []
		else:
			current.append(ch)
	if quote:
		raise YamlError("a quote that is not closed in a flow list")
	items.append("".join(current))
	return items


class Parser:
	def __init__(self, text):
		self.lines = []
		self.started = False
		text = text.replace("\r\n", "\n")
		if "\r" in text:
			raise YamlError("a carriage return that is not part of a line end")
		for no, raw in enumerate(text.split("\n"), 1):
			if "\t" in raw[: len(raw) - len(raw.lstrip())]:
				raise YamlError(f"line {no}: tab indentation")
			self.lines.append((no, raw))
		self.pos = 0

	def peek(self):
		while self.pos < len(self.lines):
			no, raw = self.lines[self.pos]
			body = strip_comment(raw)
			if body.strip() == "":
				self.pos += 1
				continue
			if body.strip() == "---" and not self.started:
				self.pos += 1
				self.started = True
				continue
			if body.strip() in ("---", "...") or body.lstrip().startswith("%"):
				raise YamlError(f"line {no}: a document marker or directive after the start")
			if "\t" in body:
				raise YamlError(f"line {no}: a tab")
			self.started = True
			return no, len(body) - len(body.lstrip()), body.strip()
		return None

	def parse(self):
		first = self.peek()
		if first is None:
			return {}
		value = self.block(first[1])
		if self.peek() is not None:
			raise YamlError(f"line {self.peek()[0]}: unexpected content")
		return value

	def block(self, indent):
		no, ind, body = self.peek()
		if body.startswith("- ") or body == "-":
			return self.sequence(ind)
		return self.mapping(ind)

	def sequence(self, indent):
		items = []
		while True:
			nxt = self.peek()
			if nxt is None or nxt[1] != indent or not (nxt[2].startswith("- ") or nxt[2] == "-"):
				if nxt is not None and nxt[1] > indent:
					raise YamlError(f"line {nxt[0]}: unexpected indentation in a list")
				return items
			no, _, body = nxt
			rest = body[1:].lstrip()
			if rest == "":
				self.pos += 1
				child = self.peek()
				items.append(self.block(child[1]) if child and child[1] > indent else None)
				continue
			inner = indent + (len(body) - len(rest))
			if KEY_RE.match(rest):
				self.lines[self.pos] = (no, " " * inner + rest)
				items.append(self.mapping(inner))
			else:
				self.pos += 1
				items.append(scalar(rest))

	def mapping(self, indent):
		result = {}
		while True:
			nxt = self.peek()
			if nxt is None or nxt[1] < indent:
				return result
			no, ind, body = nxt
			if ind > indent:
				raise YamlError(f"line {no}: unexpected indentation")
			if body.startswith("- "):
				return result
			m = KEY_RE.match(body)
			if not m:
				raise YamlError(f"line {no}: cannot read {body[:40]!r} as a key")
			key = unquote(m.group("k"))
			value = (m.group("v") or "").strip()
			if key in result:
				raise YamlError(f"line {no}: duplicate key {key!r}")
			self.pos += 1
			if value[:1] in ("|", ">"):
				if value != "|":
					raise YamlError(f"line {no}: only a plain | block scalar is supported, not {value!r}")
				result[key] = self.block_scalar(indent)
				continue
			if value == "":
				child = self.peek()
				if child is not None and (child[1] > indent or (child[1] == indent and child[2].startswith("- "))):
					result[key] = self.block(child[1])
				else:
					result[key] = None
				continue
			result[key] = scalar(value)
			child = self.peek()
			if child is not None and child[1] > indent:
				raise YamlError(f"line {child[0]}: multi-line plain scalars are not supported")

	def block_scalar(self, key_indent):
		collected = []
		while self.pos < len(self.lines):
			no, raw = self.lines[self.pos]
			if raw.strip() == "":
				collected.append("")
				self.pos += 1
				continue
			ind = len(raw) - len(raw.lstrip())
			if ind <= key_indent:
				break
			collected.append(raw)
			self.pos += 1
		real = [ln for ln in collected if ln.strip()]
		if not real:
			return ""
		cut = min(len(ln) - len(ln.lstrip()) for ln in real)
		return "\n".join(ln[cut:] if ln.strip() else "" for ln in collected).rstrip("\n") + "\n"


def parse_workflow(text):
	return Parser(text).parse()


def job_slices(text):
	"""Raw text of each job: name -> text."""
	lines = text.split("\n")
	start = next((i for i, ln in enumerate(lines) if re.match(r"^jobs:\s*$", ln)), None)
	if start is None:
		return {}
	slices, name, buf = {}, None, []
	for ln in lines[start + 1:]:
		if ln.strip() and not ln.startswith(" "):
			break
		m = re.match(r"^  ([A-Za-z0-9_\-]+):\s*(#.*)?$", ln)
		if m:
			if name:
				slices[name] = "\n".join(buf)
			name, buf = m.group(1), []
		elif name:
			buf.append(ln)
	if name:
		slices[name] = "\n".join(buf)
	return slices


def as_list(value):
	if value is None:
		return []
	return value if isinstance(value, list) else [value]


def triggers(wf):
	on = wf.get("on", wf.get(True))
	if isinstance(on, dict):
		return on
	return {t: None for t in as_list(on)}


def lint(text, filename):
	findings = []

	def add(msg, job=None):
		findings.append(f"{filename}: {'job ' + job + ': ' if job else ''}{msg}")

	try:
		wf = parse_workflow(text)
	except YamlError as err:
		return [f"{filename}: unsupported or malformed YAML ({err})"]
	if not isinstance(wf, dict) or not isinstance(wf.get("jobs"), dict) or not wf["jobs"]:
		return [f"{filename}: no jobs found"]

	for forbidden in ("pull_request_target", "workflow_run"):
		if re.search(r"\b" + forbidden + r"\b", text):
			add(f"{forbidden} is forbidden")
	if re.search(r"^\s*secrets:\s*inherit\b", text, re.M):
		add("'secrets: inherit' is forbidden")

	top = wf.get("permissions")
	if not isinstance(top, dict):
		add("top-level permissions must be a mapping (contents: read)")
	else:
		for scope, level in top.items():
			if level not in ("read", "none"):
				add(f"top-level permission {scope}: {level} is not read or none")
	if not (isinstance(wf.get("concurrency"), dict) and wf["concurrency"].get("group")):
		add("a concurrency group is required")

	slices = job_slices(text)
	jobs = wf["jobs"]
	for name, job in jobs.items():
		if not isinstance(job, dict):
			add("is not a mapping", name)
			continue
		perms = job.get("permissions")
		if not isinstance(perms, dict):
			add("permissions must be a mapping", name)
			perms = {}
		for scope, level in perms.items():
			if level not in ("read", "write", "none"):
				add(f"permission {scope}: {level} is not read, write or none", name)
			if level == "write" and scope not in WRITE_PERMISSIONS.get(name, set()):
				add(f"write permission {scope} is not allowed in this job", name)
		timeout = job.get("timeout-minutes")
		if not isinstance(timeout, int) or not 1 <= timeout <= 360:
			add("timeout-minutes (1 to 360) is required", name)
		runs_on = job.get("runs-on")
		if not isinstance(runs_on, str) or re.search(r"-latest\b", runs_on + slices.get(name, "")):
			add(f"runs-on must be a fixed image label (no -latest), not {runs_on!r}", name)
		for step in as_list(job.get("steps")):
			if not isinstance(step, dict):
				add("a step is not a mapping", name)
				continue
			run = step.get("run")
			if isinstance(run, str) and "${{" in run:
				add(f"expression inside run: {run.strip().splitlines()[0][:50]!r} (pass values through env)", name)
			uses = step.get("uses")
			if uses is not None:
				check_uses(uses, step, name, add)

	# Pins and their version comments, from the raw text.
	for no, line in enumerate(text.split("\n"), 1):
		m = re.match(r"^\s*-?\s*uses:\s*(\S+)(\s*#\s*(\S.*))?$", line)
		if m and not m.group(3):
			add(f"line {no}: uses {m.group(1)} has no version comment")

	# Secrets.
	for name, body in slices.items():
		for ref in re.findall(r"secrets\.([A-Za-z0-9_]+)", body):
			rule = SECRET_JOBS.get(name)
			if ref != "GITHUB_TOKEN" and not (rule and rule.match(ref)):
				add(f"secret {ref} is not allowed here", name)
	outside = set(re.findall(r"secrets\.([A-Za-z0-9_]+)", text)) - {"GITHUB_TOKEN"}
	in_jobs = set()
	for body in slices.values():
		in_jobs |= set(re.findall(r"secrets\.([A-Za-z0-9_]+)", body))
	for ref in outside - in_jobs:
		add(f"secret {ref} outside a job")
	if re.search(r"secrets\[", text):
		add("indexed secrets access is forbidden")

	# Release-only rules.
	releases = [p for p in re.findall(r"gh release (\w+)", text)]
	for sub in releases:
		if sub != "create" and sub != "view":
			add(f"'gh release {sub}' is forbidden: a release is never edited, uploaded to or deleted")
	if "--latest" in text:
		add("--latest is forbidden")
	for no, line in enumerate(text.split("\n"), 1):
		if "gh release create" in line:
			block = text.split("\n")
			joined = " ".join(block[no - 1 : no + 12])
			for flag in ("--draft", "--verify-tag"):
				if flag not in joined:
					add(f"line {no}: gh release create without {flag}")

	if pathlib.PurePath(filename).name == "release.yml":
		lint_release(wf, jobs, text, add)
	elif "publish" in jobs or "attest" in jobs:
		lint_release(wf, jobs, text, add)
	return findings


def check_uses(uses, step, job, add):
	if not isinstance(uses, str):
		add("uses is not a string", job)
		return
	m = re.fullmatch(r"([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-]+)(/[^@\s]+)?@(\S+)", uses)
	if not m:
		add(f"uses {uses!r} is not owner/repo@sha", job)
		return
	repo, _, ref = m.groups()
	if not SHA_RE.match(ref):
		add(f"{repo} is pinned by {ref!r}, not a 40-hex commit SHA", job)
	if repo not in ALLOWED_ACTIONS:
		add(f"action {repo} is not on the allow-list of check_workflows.py", job)
	with_ = step.get("with") if isinstance(step.get("with"), dict) else {}
	if repo == "actions/checkout" and str(with_.get("persist-credentials")).lower() != "false":
		add("actions/checkout needs persist-credentials: false", job)
	if repo == "actions/upload-artifact":
		days = with_.get("retention-days")
		if not isinstance(days, int) or not 1 <= days <= MAX_RETENTION_DAYS:
			add(f"upload-artifact needs retention-days between 1 and {MAX_RETENTION_DAYS}", job)


# ---------------------------------------------------------------------------------------------
# The exact structure of release.yml (EPIC-024 TASK-465).
#
# attest and publish, and every build job, are compared with an expected job built here from
# targets.toml and the fixed texts below: every key, `needs`, `env`, `permissions`, `outputs`,
# `defaults`, step in order, step key, action reference, `with` key and value, and run script
# (a comment or a blank line inside a script counts as a difference; one outside a script does not).
# The workflow-level keys are compared too. A job that is not expected is refused.
#
# This is a text check of what is written, not proof of what GitHub runs. A person who changes both
# release.yml and this file can still pass it, so every change to either file needs a review of both.
# When the workflow changes on purpose, change the expected text here in the same commit.
# ---------------------------------------------------------------------------------------------

PINS = {
	"actions/checkout": ("3d3c42e5aac5ba805825da76410c181273ba90b1", "v7.0.1"),
	"actions/upload-artifact": ("cf430e030ddbb5b0abf93d22962f4752f3646cd9", "v7.0.2"),
	"actions/download-artifact": ("9000827ccba6bdab643e8b6fd33ac0654aef8333", "v8.0.2"),
	"actions/attest-build-provenance": ("4d101475d8b20a2381f78447822ac1eab6504dd8", "v4.2.2"),
}
EXPECTED_JOBS_OTHER = {"attest", "publish"}
ALLOWED_ENV_WRITES = (
	'echo "VERSION=${TAG#v}" >> "$GITHUB_ENV"',
	'echo "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)" >> "$GITHUB_ENV"',
	'echo "MACOSX_DEPLOYMENT_TARGET=$target" >> "$GITHUB_ENV"',
	'echo "PY=$py" >> "$GITHUB_ENV"',
)
BUILD_STEP_KEYS = {"name", "id", "uses", "with", "run", "shell"}


def use(action):
	return f"{action}@{PINS[action][0]}"


def sha_var(target):
	return "SHA_" + target.upper().replace("-", "_")


def asset_of(spec):
	return spec["asset"].replace("{version}", "$VERSION")


def sums_of(target):
	return "dist/build.sha256" if target == "windows-x64" else f"dist/build-{target}.sha256"


def expect_args(targets):
	args = [f'--expect {t}="${sha_var(t)}"' for t in targets]
	return " ".join(args) + ' --expect-file windows-x64/SBOM.cdx.json="$SHA_WINDOWS_X64_SBOM"'


def consumer_env(targets, with_repo):
	env = {"TAG": "${{ github.ref_name }}"}
	if with_repo:
		env["GH_REPO"] = "${{ github.repository }}"
	for t in targets:
		env[sha_var(t)] = "${{ needs." + build_job_name(t) + ".outputs.sha256 }}"
	env["SHA_WINDOWS_X64_SBOM"] = "${{ needs.build.outputs.sbom_sha256 }}"
	return env


def checkout_step():
	return {"uses": use("actions/checkout"), "with": {"fetch-depth": 0, "persist-credentials": "false"}}


def download_steps(targets):
	return [{"uses": use("actions/download-artifact"), "with": {"name": artefact_name(build_job_name(t)), "path": f"incoming/{t}"}} for t in targets]


VERSION_SCRIPT = (
	'git fetch --force origin "refs/tags/$TAG:refs/tags/$TAG"\n'
	'python -I tools/release/check_version.py --tag "$TAG" --git-checks\n'
	'echo "VERSION=${TAG#v}" >> "$GITHUB_ENV"\n'
)


def expected_attest(targets, builds):
	stage = (
		"python -I tools/release/verify_draft.py stage --version \"$VERSION\" --incoming incoming --out dist --subjects-out subjects.txt "
		+ expect_args(targets)
		+ "\n{\n  echo \"subjects<<SUBJECTS_END\"\n  cat subjects.txt\n  echo \"SUBJECTS_END\"\n} >> \"$GITHUB_OUTPUT\"\n"
	)
	return {
		"name": "attest (build provenance)",
		"needs": list(builds),
		"runs-on": "ubuntu-24.04",
		"timeout-minutes": 10,
		"permissions": {"contents": "read", "id-token": "write", "attestations": "write"},
		"env": consumer_env(targets, False),
		"steps": [
			checkout_step(),
			{"name": "Version agreement with the tag", "run": VERSION_SCRIPT},
			*download_steps(targets),
			{"name": "Check each artefact folder, then copy the files by exact name", "id": "stage", "run": stage},
			{
				"name": "Attest the provenance of the six portable archives (not a signature)",
				"uses": use("actions/attest-build-provenance"),
				"with": {"subject-path": "${{ steps.stage.outputs.subjects }}"},
			},
		],
	}


def expected_publish(targets, builds):
	quoted = " ".join(f'"dist/{asset_of(s)}"' for s in targets.values())
	checks = []
	for target, spec in targets.items():
		asset = asset_of(spec)
		if spec["packager"] == "package_windows.py":
			checks.append(f'python -I tools/release/check_content.py "dist/{asset}"')
		elif spec["packager"] == "package_portable.py":
			checks.append(f'python -I tools/release/check_content_portable.py "dist/{asset}" --target {target}')
		else:
			arch = " --arch x86_64" if spec["cpu"] == "x64" else ""
			checks.append(f'python -I tools/release/check_content_macos.py "dist/{asset}"{arch} --require-seal')
	provenance = (
		f"for f in {quoted}; do\n"
		'  gh attestation verify "$f" --repo "$GH_REPO" --signer-workflow "$GH_REPO/.github/workflows/release.yml" --source-ref "refs/tags/$TAG"\n'
		"done\n"
		'echo "PROVENANCE=verified" >> "$GITHUB_ENV"\n'
	)
	assets = "".join(f' \\\n  --asset "{asset_of(s)}"' for s in targets.values())
	token = {"GH_TOKEN": "${{ secrets.GITHUB_TOKEN }}"}
	return {
		"name": "publish (draft only)",
		"needs": [*builds, "attest"],
		"runs-on": "ubuntu-24.04",
		"timeout-minutes": 20,
		"permissions": {"contents": "write"},
		"env": consumer_env(targets, True),
		"steps": [
			checkout_step(),
			{"name": "Re-run the version and content checks", "run": VERSION_SCRIPT},
			*download_steps(targets),
			{
				"name": "Check each artefact folder again, then copy the files by exact name",
				"run": 'python -I tools/release/verify_draft.py stage --version "$VERSION" --incoming incoming --out dist ' + expect_args(targets),
			},
			{"name": "Content check of every archive", "run": "\n".join(checks) + "\n"},
			{"name": "Verify the provenance attestation of every archive", "shell": "bash", "env": dict(token), "run": provenance},
			{
				"name": "Release notes",
				"run": 'python -I tools/release/notes.py --version "$VERSION" --dist dist/ --targets all --provenance "$PROVENANCE" --out dist/RELEASE_NOTES.md',
			},
			{
				"name": "Checksums over the final files",
				"run": (
					f"python -I tools/release/write_checksums.py {quoted} dist/SBOM.cdx.json dist/RELEASE_NOTES.md --out dist/SHA256SUMS\n"
					"python -I tools/release/verify_checksums.py dist/SHA256SUMS\n"
					"cd dist && sha256sum --check SHA256SUMS\n"
				),
			},
			{
				"name": "Create the draft release",
				"env": dict(token),
				"run": (
					'gh release create "$TAG" --draft --verify-tag --title "$TAG" --notes-file dist/RELEASE_NOTES.md \\\n'
					f"  {quoted} dist/SBOM.cdx.json dist/RELEASE_NOTES.md dist/SHA256SUMS\n"
				),
			},
			{
				"name": "The release is a draft with the expected files",
				"env": dict(token),
				"run": (
					'gh release view "$TAG" --json tagName,isDraft,assets > release-view.json\n'
					'python -I tools/release/verify_draft.py release-view.json --tag "$TAG" --version "$VERSION"' + assets + " \\\n"
					"  --asset SBOM.cdx.json --asset RELEASE_NOTES.md --asset SHA256SUMS\n"
				),
			},
		],
	}


BUILD_TIMEOUT = {"windows-arm64": 90}


def expected_build_env(target, spec):
	env = {"TAG": "${{ github.ref_name }}", "RUSTFLAGS": "--remap-path-prefix=${{ github.workspace }}=."}
	if spec["os"] == "linux":
		env["CPU"] = spec["cpu"]
	elif target == "windows-arm64":
		env["PY"] = "python"
	elif spec["os"] == "macos":
		env["PY"] = "python3"
	return env


TPL_CHECKOUT = """      - uses: actions/checkout@@@SHA_CHECKOUT@@
        with:
          fetch-depth: 0
          persist-credentials: false
"""
TPL_TAG = """      - name: Tag, version and changelog agreement, annotated tag on main
        run: |
          # checkout may leave a lightweight ref in place of an annotated tag
          git fetch --force origin "refs/tags/$TAG:refs/tags/$TAG"
          "$PY" -I tools/release/check_version.py --tag "$TAG" --git-checks
          echo "VERSION=${TAG#v}" >> "$GITHUB_ENV"
          echo "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)" >> "$GITHUB_ENV"
"""
TPL_BUILD = """      - name: Build the release binaries
        run: |
          packages="-p reforgeon-cli"
          if [ -d crates/reforgeon-app ]; then packages="$packages -p reforgeon-app"; fi
          cargo build --release --locked $packages
"""
TPL_VERSION = """      - name: Built binaries print the tagged version
        run: |
          app=""
          if [ -f target/release/reforgeon-app@EXT@ ]; then app="--app target/release/reforgeon-app@EXT@"; fi
          "$PY" -I tools/release/check_version.py --tag "$TAG" --bin target/release/reforgeon@EXT@ $app
"""
TPL_STATEMENTS = """      - name: Statements, notices and repository tree
        run: |
          "$PY" -I tools/release/check_statements.py
          "$PY" -I tools/release/check_notices.py
          "$PY" -I tools/release/check_content.py . --kind tree
"""
TPL_WINDOWS_X64 = """      - name: Tag, version and changelog agreement, annotated tag on main
        shell: bash
        run: |
          # checkout may leave a lightweight ref in place of an annotated tag
          git fetch --force origin "refs/tags/$TAG:refs/tags/$TAG"
          python -I tools/release/check_version.py --tag "$TAG" --git-checks
          echo "VERSION=${TAG#v}" >> "$GITHUB_ENV"
          echo "SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)" >> "$GITHUB_ENV"
      - name: Install toolchain from rust-toolchain.toml
        run: rustup toolchain install --profile minimal
      - name: Build the release binaries
        shell: bash
        run: |
          packages="-p reforgeon-cli"
          if [ -d crates/reforgeon-app ]; then packages="$packages -p reforgeon-app"; fi
          cargo build --release --locked $packages
      - name: Built binaries print the tagged version
        shell: bash
        run: |
          app=""
          if [ -f target/release/reforgeon-app.exe ]; then app="--app target/release/reforgeon-app.exe"; fi
          python -I tools/release/check_version.py --tag "$TAG" --bin target/release/reforgeon.exe $app
      - name: Statements, notices and repository tree
        shell: bash
        run: |
          python -I tools/release/check_statements.py
          python -I tools/release/check_notices.py
          python -I tools/release/check_content.py . --kind tree
"""
TPL_WINDOWS_ARM64 = """      - name: Machine
        run: |
          echo "RUNNER_ARCH=$RUNNER_ARCH PROCESSOR_ARCHITECTURE=$PROCESSOR_ARCHITECTURE"
          test "$RUNNER_ARCH" = ARM64
@TAG@      - name: Install toolchain from rust-toolchain.toml
        run: |
          rustup toolchain install --profile minimal
          rustc -vV
          rustc -vV | grep -q '^host: aarch64-pc-windows-msvc'
@BUILD@@VERSION@      - name: PE header says ARM64
        run: python -I tools/release/check_exe.py --kind pe --cpu arm64 target/release/reforgeon.exe target/release/reforgeon-app.exe
@STATEMENTS@"""
TPL_LINUX = """      - name: Machine
        run: |
          uname -m
          cat /etc/os-release
          ldd --version | head -1
          test "$(uname -m)" = @UNAME@
      - name: Python of the image's tool cache
        run: |
          py=$(ls -d /opt/hostedtoolcache/Python/3.14.*/*/bin/python3 | sort -V | tail -1)
          test -x "$py"
          echo "PY=$py" >> "$GITHUB_ENV"
@TAG@      - name: Install toolchain from rust-toolchain.toml
        run: rustup toolchain install --profile minimal
      - name: Install the window-stack packages reforgeon-app links on Linux (EPIC-008)
        run: sudo apt-get update && sudo apt-get install -y --no-install-recommends libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-dev libxcb1-dev libxcursor-dev libxrandr-dev libxi-dev libegl1-mesa-dev libgl1-mesa-dev
@BUILD@@VERSION@      - name: ELF header, libraries it needs, and the glibc floor
        run: |
          "$PY" -I tools/release/check_exe.py --kind elf --cpu "$CPU" target/release/reforgeon target/release/reforgeon-app
          floor=$(tr -d '[:space:]' < tools/release/linux-glibc-minimum.txt)
          for bin in reforgeon reforgeon-app; do
            f="target/release/$bin"
            file "$f"
            echo "== libraries $bin"
            readelf -d "$f" | grep NEEDED || true
            max=$(objdump -T "$f" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/^GLIBC_//' | sort -V | tail -1)
            echo "$bin needs glibc $max at most; the recorded floor is $floor"
            test -n "$max"
            top=$(printf '%s\\n%s\\n' "$max" "$floor" | sort -V | tail -1)
            test "$top" = "$floor"
          done
@STATEMENTS@"""
TPL_MACOS = """      - name: Machine
        run: |
          uname -m
          sw_vers
          xcodebuild -version
          test "$(uname -m)" = @UNAME@
      - name: Deployment target from its one file
        run: |
          target=$(tr -d '[:space:]' < tools/release/macos-deployment-target.txt)
          case "$target" in
            [0-9]*.[0-9]*) ;;
            *) echo "bad deployment target: $target"; exit 1 ;;
          esac
          echo "MACOSX_DEPLOYMENT_TARGET=$target" >> "$GITHUB_ENV"
@TAG@      - name: Install toolchain from rust-toolchain.toml
        run: |
          rustup toolchain install --profile minimal
@HOST@@BUILD@@VERSION@@APPLE@@STATEMENTS@"""
TPL_APPLE_ARM64 = """      - name: Mach-O architecture, minimum macOS and ad-hoc signature (Apple's tools)
        run: |
          for bin in reforgeon reforgeon-app; do
            f="target/release/$bin"
            echo "== $f"
            file "$f"
            file "$f" | grep -q "Mach-O 64-bit executable arm64"
            codesign --verify --strict --verbose=2 "$f"
            codesign -dv "$f" 2> sig.txt || { cat sig.txt; exit 1; }
            cat sig.txt
            grep -q "Signature=adhoc" sig.txt
            minos=$(otool -l "$f" | awk '/LC_BUILD_VERSION/{seen=1} seen && $1=="minos"{print $2; exit}')
            echo "minos=$minos expected=$MACOSX_DEPLOYMENT_TARGET"
            test "$minos" = "$MACOSX_DEPLOYMENT_TARGET"
          done
      - name: Mach-O facts again with the project's own reader
        run: python3 -I tools/release/check_macho.py target/release/reforgeon target/release/reforgeon-app
"""
TPL_APPLE_X64 = """      - name: Mach-O architecture and minimum macOS (Apple tools and the project reader)
        run: |
          for bin in reforgeon reforgeon-app; do
            f="target/release/$bin"
            file "$f"
            file "$f" | grep -q "Mach-O 64-bit executable x86_64"
            minos=$(otool -l "$f" | awk '/LC_BUILD_VERSION/{seen=1} seen && $1=="minos"{print $2; exit}')
            echo "minos=$minos expected=$MACOSX_DEPLOYMENT_TARGET"
            test "$minos" = "$MACOSX_DEPLOYMENT_TARGET"
          done
          python3 -I tools/release/check_macho.py --cpu x86_64 --no-signature-required target/release/reforgeon target/release/reforgeon-app
"""


def expected_build_head(target, spec):
	"""The steps before the SBOM step, parsed from the fixed templates above (checkout included)."""
	checkout = TPL_CHECKOUT.replace("@@SHA_CHECKOUT@@", PINS["actions/checkout"][0])
	if target == "windows-x64":
		text = checkout + TPL_WINDOWS_X64
	else:
		ext = ".exe" if spec["os"] == "windows" else ""
		body = {"windows-arm64": TPL_WINDOWS_ARM64, "linux-x64": TPL_LINUX, "linux-arm64": TPL_LINUX}.get(target, TPL_MACOS)
		uname = {"linux-x64": "x86_64", "linux-arm64": "aarch64", "macos-arm64": "arm64", "macos-x64": "x86_64"}.get(target, "")
		host = "          rustc -vV | grep -q '^host: x86_64-apple-darwin'\n" if target == "macos-x64" else ""
		apple = TPL_APPLE_X64 if target == "macos-x64" else TPL_APPLE_ARM64
		text = checkout + body
		for token, value in (("@TAG@", TPL_TAG), ("@BUILD@", TPL_BUILD), ("@VERSION@", TPL_VERSION), ("@STATEMENTS@", TPL_STATEMENTS), ("@APPLE@", apple), ("@HOST@", host)):
			text = text.replace(token, value)
		text = text.replace("@EXT@", ext).replace("@UNAME@", uname)
	steps = Parser(text).parse()
	return steps if isinstance(steps, list) else []


def expected_build_tail(target, spec):
	"""The last steps of a build job, from the SBOM to the upload."""
	asset = asset_of(spec)
	sums = sums_of(target)
	hash_run = (
		f'sha=$(grep -F "  {asset}" {sums} | cut -d\' \' -f1)\n'
		'test "${#sha}" = 64\n'
		'echo "sha256=$sha" >> "$GITHUB_OUTPUT"\n'
	)
	if target == "windows-x64":
		hash_run += (
			'sbom=$(grep -F "  SBOM.cdx.json" dist/build.sha256 | cut -d\' \' -f1)\n'
			'test "${#sbom}" = 64\n'
			'echo "sbom_sha256=$sbom" >> "$GITHUB_OUTPUT"\n'
		)
	upload = {
		"name": "Upload the build output for the later jobs",
		"uses": use("actions/upload-artifact"),
		"with": {"name": artefact_name(build_job_name(target)), "path": "dist/", "retention-days": 7, "if-no-files-found": "error"},
	}
	hashed = {"name": "Output the SHA-256 of the archive for the later jobs", "id": "hash", "shell": "bash", "run": hash_run}
	if target == "windows-x64":
		return [
			{"name": "SBOM", "shell": "bash", "run": "python -I tools/release/gen_sbom.py --out dist/SBOM.cdx.json"},
			{"name": "Third-party licence texts", "shell": "bash", "run": "python -I tools/release/gen_licenses.py --out dist/THIRD_PARTY_LICENSES.txt"},
			{
				"name": "Package the portable archive and check its content",
				"shell": "bash",
				"run": (
					'python -I tools/release/package_windows.py --version "$VERSION" --target-dir target/release --out dist/\n'
					f'python -I tools/release/check_content.py "dist/{asset}"\n'
				),
			},
			{
				"name": "Record the hashes of what the build produced",
				"shell": "bash",
				"run": (
					f'python -I tools/release/write_checksums.py "dist/{asset}" dist/SBOM.cdx.json --out dist/build.sha256\n'
					"python -I tools/release/verify_checksums.py dist/build.sha256\n"
				),
			},
			hashed,
			upload,
		]
	stage_files = {
		"name": "SBOM and third-party licence texts (inside the archive only, not uploaded)",
		"run": '"$PY" -I tools/release/gen_sbom.py --out stage/SBOM.cdx.json\n"$PY" -I tools/release/gen_licenses.py --out stage/THIRD_PARTY_LICENSES.txt\n',
	}
	files = "--sbom stage/SBOM.cdx.json --licenses stage/THIRD_PARTY_LICENSES.txt"
	if spec["packager"] == "package_portable.py":
		package = {
			"name": "Package the portable archive and check its content",
			"run": (
				f'"$PY" -I tools/release/package_portable.py --target {target} --version "$VERSION" --target-dir target/release --out dist/ {files}\n'
				f'"$PY" -I tools/release/check_content_portable.py "dist/{asset}" --target {target}\n'
			),
		}
	else:
		arch = "--arch x86_64 " if spec["cpu"] == "x64" else ""
		package = {
			"name": "Package the macOS archive (ad hoc signed, not notarised) and check its content",
			"run": (
				f'"$PY" -I tools/release/package_macos.py --version "$VERSION" {arch}--target-dir target/release --out dist/ {files} --adhoc-sign\n'
				f'"$PY" -I tools/release/check_content_macos.py "dist/{asset}" {arch}--require-seal\n'
			),
		}
	record = {
		"name": "Record the hash of what the build produced",
		"run": f'"$PY" -I tools/release/write_checksums.py "dist/{asset}" --out dist/build-{target}.sha256\n"$PY" -I tools/release/verify_checksums.py dist/build-{target}.sha256\n',
	}
	return [stage_files, package, record, hashed, upload]


def differences(expected, actual, path, limit=4):
	"""Where `actual` differs from `expected` (dicts by key, lists in order), at most `limit` places."""
	found = []

	def walk(e, a, where):
		if len(found) >= limit:
			return
		if isinstance(e, dict) and isinstance(a, dict):
			for key in sorted(set(e) | set(a), key=str):
				if key not in a:
					found.append(f"{where}.{key}: expected {e[key]!r}, missing")
				elif key not in e:
					found.append(f"{where}.{key}: not expected, found {a[key]!r}")
				else:
					walk(e[key], a[key], f"{where}.{key}")
		elif isinstance(e, list) and isinstance(a, list):
			for i in range(max(len(e), len(a))):
				if i >= len(a):
					found.append(f"{where}[{i}]: expected {str(e[i])[:60]!r}, missing")
				elif i >= len(e):
					found.append(f"{where}[{i}]: not expected, found {str(a[i])[:60]!r}")
				else:
					walk(e[i], a[i], f"{where}[{i}]")
		elif e != a or type(e) is not type(a):
			found.append(f"{where}: expected {str(e)[:70]!r}, found {str(a)[:70]!r}")

	walk(expected, actual, path)
	return found


def lint_exact(wf, jobs, text, add):
	try:
		targets = load_targets()
	except (OSError, tomllib.TOMLDecodeError, KeyError):
		return
	builds = [build_job_name(t) for t in targets]
	expected_top = {
		"name": "Release",
		"on": {"push": {"tags": ["v*.*.*"]}},
		"permissions": {"contents": "read"},
		"concurrency": {"group": "release-${{ github.ref }}", "cancel-in-progress": "false"},
		"env": {"CARGO_TERM_COLOR": "always"},
	}
	actual_top = {k: v for k, v in wf.items() if k != "jobs"}
	if "on" not in actual_top and True in actual_top:
		actual_top["on"] = actual_top.pop(True)
	for place in differences(expected_top, actual_top, "workflow"):
		add(f"the workflow {EXACT_WORDS}: {place}")
	for name in jobs:
		if name not in builds and name not in EXPECTED_JOBS_OTHER and name != "sign":
			add(f"job {name} is not expected: release.yml has the six build jobs, attest and publish", name)
	for name, expected in (("attest", expected_attest(targets, builds)), ("publish", expected_publish(targets, builds))):
		job = jobs.get(name)
		if isinstance(job, dict):
			for place in differences(expected, job, name):
				add(f"{name} {EXACT_WORDS}: {place}", name)
	for target, spec in targets.items():
		name = build_job_name(target)
		job = jobs.get(name)
		if isinstance(job, dict):
			lint_exact_build(name, target, spec, job, add)
	allowed = {ref: comment for ref, (_, comment) in PINS.items()}
	for no, line in enumerate(text.split("\n"), 1):
		m = re.match(r"^\s*(?:-\s+)?uses:\s*(\S+?)@(\S+)\s*(?:#\s*(.*?))?\s*$", line)
		if m:
			action, sha, comment = m.groups()
			if action not in PINS or sha != PINS[action][0] or comment != allowed[action]:
				add(f"line {no}: the pin comment or reference of {action} {EXACT_WORDS} pin {PINS.get(action, ('?', '?'))[1]}")
	if re.search(r"GITHUB_PATH", text):
		add("release.yml must not write to GITHUB_PATH")


def lint_exact_build(name, target, spec, job, add):
	allowed_keys = {"name", "runs-on", "timeout-minutes", "permissions", "env", "outputs", "steps"} | ({"defaults"} if target == "windows-arm64" else set())
	for key in sorted(set(job) - allowed_keys):
		add(f"{name} has the key {key}, which a build job does not have", name)
	if (job.get("env") or {}) != expected_build_env(target, spec):
		add(f"{name} env {EXACT_WORDS}: expected {expected_build_env(target, spec)!r}", name)
	if job.get("timeout-minutes") != BUILD_TIMEOUT.get(target, 60):
		add(f"{name} timeout-minutes {EXACT_WORDS}", name)
	if job.get("name") != f"build ({target} portable)":
		add(f"{name} name {EXACT_WORDS}", name)
	if target == "windows-arm64" and job.get("defaults") != {"run": {"shell": "bash"}}:
		add(f"{name} defaults {EXACT_WORDS}", name)
	outputs = {"sha256": "${{ steps.hash.outputs.sha256 }}"}
	if target == "windows-x64":
		outputs["sbom_sha256"] = "${{ steps.hash.outputs.sbom_sha256 }}"
	if job.get("outputs") != outputs:
		add(f"{name} outputs {EXACT_WORDS}: expected {outputs!r}", name)
	steps = [s for s in as_list(job.get("steps"))]
	if not all(isinstance(s, dict) for s in steps):
		add(f"{name} has a step that is not a mapping", name)
		return
	for i, step in enumerate(steps):
		extra = set(step) - BUILD_STEP_KEYS
		if extra:
			add(f"{name} step {i} has the keys {sorted(extra)}, which a build step does not have", name)
	expected = expected_build_head(target, spec) + expected_build_tail(target, spec)
	for place in differences(expected, steps, f"{name}.steps"):
		add(f"{name} {EXACT_WORDS}: {place}", name)
	if any(isinstance(s.get("run"), str) and "GITHUB_OUTPUT" in s["run"] for s in steps[:-1] if s.get("id") != "hash"):
		add(f"{name} writes to GITHUB_OUTPUT outside the hash step", name)


EXACT_WORDS = "differs from the expected job"


# The files besides the archive that verify_draft.py stage copies (its COPIED_EXTRA); a test keeps them equal.
STAGE_EXTRA_FILES = {"windows-x64": ("SBOM.cdx.json",)}
UNVERIFIED_INSTALLER_WORDS = ("setup.exe", "build_installer", "verify_installer", "reforgeon.iss", "innosetup", "ISCC")


def load_targets():
	"""The six release targets of EPIC-024 (tools/release/targets.toml)."""
	return tomllib.loads((HERE / "targets.toml").read_text(encoding="utf-8"))["targets"]


def build_job_name(target):
	return "build" if target == "windows-x64" else f"build-{target}"


def artefact_name(job):
	return "release-build-windows-x64" if job == "build" else "release-build-" + job.removeprefix("build-")


def normalise_version(text):
	return text.replace("${TAG#v}", "$VERSION").replace("${VERSION}", "$VERSION")


def job_runs(job):
	"""All `run:` texts of a job, joined, with the version spelled `$VERSION`."""
	if not isinstance(job, dict):
		return ""
	runs = [s["run"] for s in as_list(job.get("steps")) if isinstance(s, dict) and isinstance(s.get("run"), str)]
	return normalise_version("\n".join(runs))


def command_of(runs, marker):
	"""The command that holds `marker`, with its backslash-continued lines joined."""
	lines = runs.split("\n")
	for i, line in enumerate(lines):
		if marker in line:
			parts = [line.rstrip()]
			while parts[-1].endswith("\\") and i + 1 < len(lines):
				i += 1
				parts.append(lines[i].rstrip())
			return " ".join(p.rstrip("\\").strip() for p in parts)
	return ""


def step_with(job, uses_prefix):
	for step in as_list(job.get("steps")) if isinstance(job, dict) else []:
		if isinstance(step, dict) and isinstance(step.get("uses"), str) and step["uses"].startswith(uses_prefix):
			return step.get("with") if isinstance(step.get("with"), dict) else {}
	return None


def lint_release(wf, jobs, text, add):
	# The per-user installer has never been run by a person (TASK-326): it must not
	# become a release asset until that test passed and the owner removes this rule.
	for word in UNVERIFIED_INSTALLER_WORDS:
		if word.lower() in text.lower():
			add(f"the release workflow mentions {word!r}: an unverified installer must not become a release asset")
	on = triggers(wf)
	if set(on) != {"push"} or not isinstance(on.get("push"), dict) or set(on["push"]) != {"tags"}:
		add("release.yml may trigger only on push of tags")
	else:
		tags = as_list(on["push"]["tags"])
		if tags != ["v*.*.*"]:
			add(f"release tags must be exactly v*.*.*, got {tags}")
	publish = jobs.get("publish")
	if not isinstance(publish, dict):
		add("a job named publish is required")
	else:
		perms = publish.get("permissions") or {}
		if perms.get("contents") != "write":
			add("publish needs contents: write", "publish")
		if "gh release create" not in text:
			add("publish must create the release with gh release create", "publish")
	for name, job in jobs.items():
		perms = (job.get("permissions") or {}) if isinstance(job, dict) else {}
		if name != "publish" and perms.get("contents") == "write":
			add("contents: write appears outside publish", name)
		if name != "attest":
			for scope in ("id-token", "attestations"):
				if perms.get(scope) == "write":
					add(f"{scope}: write appears outside attest", name)
		if isinstance(job, dict) and "if" in job:
			add(f"{name} must not have a condition: a failed required job must stop the release", name)
	if re.search(r"continue-on-error", text):
		add("continue-on-error is forbidden: a failed required job must stop the release")
	attest = jobs.get("attest")
	if isinstance(attest, dict):
		if "gh attestation verify" not in text:
			add("publish must verify the attestation with gh attestation verify", "publish")
		perms = attest.get("permissions") or {}
		if perms != {"contents": "read", "id-token": "write", "attestations": "write"}:
			add("attest permissions must be exactly contents: read, id-token: write, attestations: write", "attest")
	for name, job in jobs.items():
		for step in as_list(job.get("steps")) if isinstance(job, dict) else []:
			uses = step.get("uses") if isinstance(step, dict) else None
			if isinstance(uses, str) and uses.startswith("actions/attest-build-provenance@") and name != "attest":
				add("actions/attest-build-provenance is allowed in the attest job only", name)
			if isinstance(uses, str) and uses.split("@")[0] in ("Swatinem/rust-cache", "actions/cache"):
				add("no cache may be restored in a release workflow", name)
	lint_targets(jobs, text, add)
	lint_exact(wf, jobs, text, add)
	if re.search(r"update-manifest-(?!windows-x64\b)[A-Za-z0-9]", text) or re.search(r"gen_update_manifest\.py[^\n]*--platform\s+(?!windows-x64\b)\S", text):
		add("update manifest of another platform: only Windows x64 may be offered to the updater (EPIC-023)")


def lint_targets(jobs, text, add):
	"""One build job per target of targets.toml, and a publish that re-checks every one (EPIC-024 TASK-465)."""
	try:
		targets = load_targets()
	except (OSError, tomllib.TOMLDecodeError, KeyError) as err:
		add(f"cannot read targets.toml: {err}")
		return
	by_job = {build_job_name(t): t for t in targets}
	slices = job_slices(text)
	for name in jobs:
		if (name == "build" or name.startswith("build-")) and name not in by_job:
			add(f"build job {name} is not a target of targets.toml", name)
	artefacts = {}
	for job_name, target in by_job.items():
		job = jobs.get(job_name)
		if not isinstance(job, dict):
			add(f"build job {job_name} is missing")
			continue
		spec = targets[target]
		asset = spec["asset"].replace("{version}", "$VERSION")
		runs = job_runs(job)
		if job.get("runs-on") != spec["runner"]:
			add(f"{job_name} must run on {spec['runner']} (targets.toml), not {job.get('runs-on')!r}", job_name)
		if (job.get("permissions") or {}) != {"contents": "read"}:
			add(f"{job_name} permissions must be exactly contents: read", job_name)
		if "secrets." in slices.get(job_name, ""):
			add(f"{job_name} must not use secrets", job_name)
		want = artefact_name(job_name)
		uploads = [s for s in as_list(job.get("steps")) if isinstance(s, dict) and str(s.get("uses", "")).startswith("actions/upload-artifact@")]
		names = [(s.get("with") or {}).get("name") for s in uploads if isinstance(s.get("with"), dict)]
		if names != [want]:
			add(f"{job_name} must upload the artefact {want}, once", job_name)
		for n in names:
			artefacts[n] = artefacts.get(n, 0) + 1
		for tool in ('check_version.py --tag "$TAG" --git-checks', 'check_version.py --tag "$TAG" --bin'):
			if tool not in runs:
				add(f"{job_name} does not run check_version.py", job_name)
		for tool in ("write_checksums.py", "verify_checksums.py"):
			if tool not in runs:
				add(f"{job_name} does not run {tool}", job_name)
		packager = spec["packager"]
		if packager == "package_windows.py":
			need_pack, need_check = "package_windows.py", f'check_content.py "dist/{asset}"'
		elif packager == "package_portable.py":
			need_pack, need_check = f"package_portable.py --target {target}", f'check_content_portable.py "dist/{asset}" --target {target}'
		else:
			arch = " --arch x86_64" if spec["cpu"] == "x64" else ""
			need_pack, need_check = "package_macos.py", f'check_content_macos.py "dist/{asset}"{arch}'
		if need_pack not in runs:
			add(f"{job_name} does not run {packager}", job_name)
		if need_check.split(" --")[0] not in runs:
			add(f"{job_name} does not run {need_check.split(' ')[0]}", job_name)
		if packager == "package_macos.py":
			pack_cmd = command_of(runs, "package_macos.py")
			check_cmd = command_of(runs, "check_content_macos.py")
			if "--adhoc-sign" not in pack_cmd:
				add(f"{job_name} must package with --adhoc-sign", job_name)
			if "--require-seal" not in check_cmd:
				add(f"{job_name} must check with --require-seal", job_name)
			if spec["cpu"] == "x64":
				if "--arch x86_64" not in pack_cmd:
					add(f"{job_name} must package with --arch x86_64", job_name)
				if "--arch x86_64" not in check_cmd:
					add(f"{job_name} must check with --arch x86_64", job_name)
			if "check_macho.py" not in runs:
				add(f"{job_name} does not run check_macho.py", job_name)
		if spec["os"] == "linux":
			if "check_exe.py --kind elf" not in runs:
				add(f"{job_name} does not run check_exe.py --kind elf", job_name)
			if "linux-glibc-minimum.txt" not in runs:
				add(f"{job_name} does not check the glibc floor", job_name)
		if target == "windows-arm64" and "check_exe.py --kind pe --cpu arm64" not in runs:
			add(f"{job_name} does not run check_exe.py --kind pe --cpu arm64", job_name)
		outputs = job.get("outputs") if isinstance(job.get("outputs"), dict) else {}
		hashed = [s for s in as_list(job.get("steps")) if isinstance(s, dict) and s.get("id") == "hash"]
		hash_run = run_text(hashed[0]) if len(hashed) == 1 else ""
		if outputs.get("sha256") != "${{ steps.hash.outputs.sha256 }}" or 'echo "sha256=$sha" >> "$GITHUB_OUTPUT"' not in hash_run:
			add(f"{job_name} must output the SHA-256 of its archive (outputs.sha256 from the step with id hash)", job_name)
		if job_name == "build" and (outputs.get("sbom_sha256") != "${{ steps.hash.outputs.sbom_sha256 }}" or 'echo "sbom_sha256=$sbom" >> "$GITHUB_OUTPUT"' not in hash_run):
			add("build must output the SHA-256 of SBOM.cdx.json (outputs.sbom_sha256 from the step with id hash)", job_name)
		if re.search(r"RELEASE_NOTES\.md|SHA256SUMS", slices.get(job_name, "")):
			add(f"{job_name} must not create RELEASE_NOTES.md or SHA256SUMS: only publish makes them, after its checks", job_name)
		if job_name == "build":
			if "gen_sbom.py --out dist/SBOM.cdx.json" not in runs:
				add("build must write dist/SBOM.cdx.json", job_name)
			if "dist/SBOM.cdx.json" not in command_of(runs, "write_checksums.py"):
				add("build must record the hash of dist/SBOM.cdx.json", job_name)
		else:
			if re.search(r"gen_sbom\.py --out dist/", runs):
				add(f"{job_name} must not put the SBOM in dist/ (the stage step refuses any file besides the archive and its checksum file)", job_name)
			if re.search(r"gen_licenses\.py --out dist/", runs):
				add(f"{job_name} must not put the licence texts in dist/ (the stage step refuses any file besides the archive and its checksum file)", job_name)
	for name, count in artefacts.items():
		if count > 1:
			add(f"artefact name {name} is used by {count} jobs")
	lint_consumers(jobs, targets, by_job, add)


def run_text(step):
	return normalise_version(step["run"]) if isinstance(step.get("run"), str) else ""


def lint_consumers(jobs, targets, by_job, add):
	"""attest and publish: one download per artefact, the stage step, exact paths, no fallback (EPIC-024 TASK-465)."""
	artefacts = {artefact_name(job_name): target for job_name, target in by_job.items()}
	for consumer in ("attest", "publish"):
		job = jobs.get(consumer)
		if not isinstance(job, dict):
			continue
		for job_name in sorted(by_job) + (["attest"] if consumer == "publish" else []):
			if job_name not in as_list(job.get("needs")):
				add(f"{consumer} must need {job_name}", consumer)
		steps = [s for s in as_list(job.get("steps")) if isinstance(s, dict)]
		stage_idx = next((i for i, s in enumerate(steps) if "verify_draft.py stage" in run_text(s)), None)
		seen = {}
		for i, step in enumerate(steps):
			if not str(step.get("uses", "")).startswith("actions/download-artifact@"):
				continue
			with_ = step.get("with") if isinstance(step.get("with"), dict) else {}
			if "pattern" in with_ or "merge-multiple" in with_:
				add(f"{consumer} must not download with a pattern or merge-multiple: each artefact is downloaded by its exact name into its own folder", consumer)
			name = with_.get("name")
			if name is None:
				continue
			if name not in artefacts:
				add(f"{consumer} downloads {name}, which no build job uploads", consumer)
				continue
			seen[name] = seen.get(name, 0) + 1
			if with_.get("path") != f"incoming/{artefacts[name]}":
				add(f"{consumer} must download {name} into incoming/{artefacts[name]}", consumer)
			if stage_idx is not None and i > stage_idx:
				add(f"{consumer} downloads {name} after the stage step", consumer)
		for name in artefacts:
			if seen.get(name, 0) == 0:
				add(f"{consumer} does not download {name}", consumer)
			elif seen[name] > 1:
				add(f"{consumer} downloads {name} twice", consumer)
		if stage_idx is None:
			add(f"{consumer} must run verify_draft.py stage before it uses any downloaded file", consumer)
			continue
		cmd = command_of(run_text(steps[stage_idx]), "verify_draft.py stage")
		if '--version "$VERSION"' not in cmd:
			add(f"{consumer} stage step must be given --version", consumer)
		if not re.search(r"--incoming incoming(\s|$)", cmd):
			add(f"{consumer} stage step must read --incoming incoming", consumer)
		if not re.search(r"--out dist(\s|$)", cmd):
			add(f"{consumer} stage step must write --out dist", consumer)
		if consumer == "attest" and "--subjects-out " not in cmd:
			add("attest stage step must write --subjects-out", consumer)
		env = job.get("env") if isinstance(job.get("env"), dict) else {}
		checks = [(f"--expect {target}", target, by_job_name(target), "sha256") for target in targets]
		checks += [(f"--expect-file {target}/{name}", f"{target}/{name}", by_job_name(target), "sbom_sha256") for target, names in STAGE_EXTRA_FILES.items() for name in names]
		for flag, label, source, output in checks:
			m = re.search(re.escape(flag) + r'="\$([A-Z0-9_]+)"', cmd)
			if not m:
				add(f"{consumer} stage step must check the job output of {label}", consumer)
			elif env.get(m.group(1)) != "${{ needs." + source + ".outputs." + output + " }}":
				add(f"{consumer} must take the SHA-256 of {label} from needs.{source}.outputs.{output}", consumer)
		runs = "\n".join(run_text(s) for s in steps)
		if re.search(r"(^|[\s;&|])(cp|mv|rsync|ditto|install|ln)\s", runs):
			add(f"{consumer} copies files outside verify_draft.py stage", consumer)
		for step in steps[:stage_idx]:
			if re.search(r"\bdist\b", run_text(step) + str(step.get("with", ""))):
				add(f"{consumer} uses dist/ before the stage step", consumer)
		if "||" in runs or re.search(r"(?m)^\s*(set\s+\+e|set\s+\+o\s+errexit)", runs):
			add(f"{consumer} must not hide a failure with ||, set +e or a fallback", consumer)
	attest = jobs.get("attest")
	if isinstance(attest, dict):
		steps = [s for s in as_list(attest.get("steps")) if isinstance(s, dict)]
		stage_idx = next((i for i, s in enumerate(steps) if "verify_draft.py stage" in run_text(s)), None)
		stage_id = steps[stage_idx].get("id") if stage_idx is not None else None
		for i, step in enumerate(steps):
			if str(step.get("uses", "")).startswith("actions/attest-build-provenance@"):
				subject = str((step.get("with") or {}).get("subject-path", ""))
				if "*" in subject:
					add("attestation subject-path must not contain a wildcard: it lists the six exact paths", "attest")
				want = "${{ steps." + str(stage_id) + ".outputs.subjects }}"
				if not stage_id or subject != want or i < stage_idx:
					add("attestation subject-path must be the subjects output of the stage step", "attest")
	lint_publish(jobs, targets, add)


def by_job_name(target):
	return build_job_name(target)


def lint_publish(jobs, targets, add):
	publish = jobs.get("publish")
	if not isinstance(publish, dict):
		return
	steps = [s for s in as_list(publish.get("steps")) if isinstance(s, dict)]
	runs = job_runs(publish)
	for target, spec in targets.items():
		asset = spec["asset"].replace("{version}", "$VERSION")
		if spec["packager"] == "package_windows.py":
			check = f'check_content.py "dist/{asset}"'
		elif spec["packager"] == "package_portable.py":
			check = f'check_content_portable.py "dist/{asset}" --target {target}'
		else:
			check = f'check_content_macos.py "dist/{asset}"' + (" --arch x86_64" if spec["cpu"] == "x64" else "") + " --require-seal"
		if not re.search(re.escape(check) + r"(\s|$)", runs):
			add(f"publish does not run the content check of {asset}", "publish")
	loop = next((ln for ln in runs.split("\n") if ln.lstrip().startswith("for f in ")), "")
	for target, spec in targets.items():
		asset = spec["asset"].replace("{version}", "$VERSION")
		if f'"dist/{asset}"' not in loop:
			add(f"publish does not verify the attestation of {asset}", "publish")
	prov_idx = next((i for i, s in enumerate(steps) if "gh attestation verify" in run_text(s)), None)
	env = publish.get("env") if isinstance(publish.get("env"), dict) else {}
	if env.get("TAG") != "${{ github.ref_name }}":
		add("publish must set TAG from github.ref_name", "publish")
	if prov_idx is None:
		add("publish has no provenance step that runs gh attestation verify", "publish")
	if prov_idx is not None:
		step = steps[prov_idx]
		prov = run_text(step)
		if step.get("shell") != "bash":
			add("publish must run the provenance step with shell: bash (bash -eo pipefail)", "publish")
		if re.search(r"\|\||(?m:^\s*if\b)|\bif\s+gh\b|;\s*then\b|set\s+\+e|set\s+\+o\s+errexit", prov):
			add("publish must not hide a failed provenance check: no ||, if, set +e or fallback", "publish")
		cmd = command_of(prov, "gh attestation verify")
		if '--repo "$GH_REPO"' not in cmd:
			add('publish must pass --repo "$GH_REPO" to gh attestation verify', "publish")
		if '--signer-workflow "$GH_REPO/.github/workflows/release.yml"' not in cmd:
			add('publish must pass --signer-workflow "$GH_REPO/.github/workflows/release.yml" to gh attestation verify', "publish")
		if '--source-ref "refs/tags/$TAG"' not in cmd:
			add('publish must pass --source-ref "refs/tags/$TAG" to gh attestation verify', "publish")
		tag_idx = next((i for i, s in enumerate(steps) if 'check_version.py --tag "$TAG" --git-checks' in run_text(s)), None)
		if tag_idx is None or tag_idx > prov_idx:
			add("publish must check the tag before the provenance check", "publish")
		last_check = prov.rfind("gh attestation verify")
		assignments = [m.start() for m in re.finditer(r"PROVENANCE=verified\b", prov)]
		if not assignments:
			add("publish must set PROVENANCE=verified after the provenance check", "publish")
		elif len(assignments) > 1:
			add("PROVENANCE must be set once", "publish")
		elif assignments[0] < last_check:
			add("PROVENANCE must be set only after every attestation check", "publish")
	for m in re.finditer(r"PROVENANCE=(\S+)", runs):
		if m.group(1).strip("\"'") != "verified":
			add("PROVENANCE must be verified, never none: a failed check stops the release", "publish")
	if re.search(r"PROVENANCE=(?!verified\b)|--provenance\s+none", runs):
		add("release.yml must not use the provenance value none: a failed check stops the release", "publish")
	sums_cmd = command_of(runs, "--out dist/SHA256SUMS")
	create_cmd = command_of(runs, "gh release create")
	draft_cmd = command_of(runs, "verify_draft.py release-view.json")
	for target, spec in targets.items():
		asset = spec["asset"].replace("{version}", "$VERSION")
		if f'"dist/{asset}"' not in sums_cmd:
			add(f"SHA256SUMS does not cover {asset}", "publish")
		if f'"dist/{asset}"' not in create_cmd:
			add(f"gh release create does not upload {asset}", "publish")
		if f'--asset "{asset}"' not in draft_cmd:
			add(f"verify_draft does not expect {asset}", "publish")
	for fixed in ("SBOM.cdx.json", "RELEASE_NOTES.md", "SHA256SUMS"):
		if fixed != "SHA256SUMS" and not re.search(rf"dist/{re.escape(fixed)}(\s|$)", sums_cmd):
			add(f"SHA256SUMS does not cover {fixed}", "publish")
		if not re.search(rf"(?<!--notes-file )dist/{re.escape(fixed)}(\s|$)", create_cmd):
			add(f"gh release create does not upload {fixed}", "publish")
		if f"--asset {fixed}" not in draft_cmd:
			add(f"verify_draft does not expect {fixed}", "publish")
	if '--version "$VERSION"' not in draft_cmd:
		add("verify_draft must be given --version", "publish")
	notes_cmd = command_of(runs, "notes.py")
	if "--targets all" not in notes_cmd:
		add("notes.py must be given --targets all", "publish")
	if '--provenance "$PROVENANCE"' not in notes_cmd:
		add('notes.py must be given --provenance "$PROVENANCE"', "publish")


def main(argv=None):
	parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
	parser.add_argument("files", nargs="+", type=pathlib.Path)
	try:
		args = parser.parse_args(argv)
	except SystemExit as err:
		return 2 if err.code else 0
	findings = []
	for path in args.files:
		try:
			text = path.read_text(encoding="utf-8")
		except OSError as err:
			findings.append(f"{path}: cannot read: {err}")
			continue
		findings += lint(text, path.name)
	for f in findings:
		print(f, file=sys.stderr)
	if not findings:
		print("check_workflows: " + ", ".join(p.name for p in args.files) + " passed (a text lint, not a YAML validator)")
	return 1 if findings else 0


if __name__ == "__main__":
	sys.exit(main())
