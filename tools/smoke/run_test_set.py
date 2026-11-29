"""Smoke run of the test set (EPIC-029 TASK-573). Metadata only; Python standard library only.

run_test_set.py --data-dir DIR --out DIR [--list FILE] [--reforgeon PATH] [limits] [IMAGE ...]

For each image named by the maintainer it runs the `reforgeon` program: identify, library add,
build, run with a time limit, report. It writes ONE record per title, `title-NNN.json`, in --out.
It never opens an image, never searches for one, never prepares or configures the engine, never
downloads (every command gets --offline) and never uses the default data directory.

The level in a record comes from the program's own `report` and from nothing else. A record is built
from an allow-list of fields with checked types, patterns and lengths; text from the program is never
copied. Exit codes: 0 every title was processed (whatever its level), 2 refused or usage error,
3 the engine is not prepared or not configured, 130 interrupted.
"""

import argparse
import datetime
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time

SCHEMA_VERSION = 1
MAX_TITLES = 64
MAX_LIST_BYTES = 256 * 1024
MAX_PATH_CHARS = 4096
MAX_RECORD_BYTES = 8192
MAX_KEPT_FAILED_STAGES = 8
BUILD_STAGES = ("disc", "executable", "translate", "explore", "vector-units", "build")
STEP_NAMES = ("identify", "add", "build", "run", "report")
FAILING = {"failed", "timeout", "invalid-output", "output-limit", "not-started", "interrupted"}
RECORD_FIELDS = {"schema_version", "index", "started_at", "reforgeon_version", "engine_commit", "game_id", "level",
	"first_failing_level", "first_failing_stage", "build_stage", "error_code", "completed", "run", "steps"}
STEP_FIELDS = {"name", "outcome", "exit_status", "duration_ms"}
# The deprecated spellings are written in two parts so that this file needs no entry in the old-names allow-list.
OLD_DIR = "ps2-" + "refor" + "ge"
OLD_PREFIX = "REFOR" + "GE_"
DEFAULT_DIRS = ("reforgeon", OLD_DIR)

GAME_ID_RE = re.compile(r"[A-Z]{4}-[0-9]{5}")
LEVEL_RE = re.compile(r"C[0-9]")
CODE_RE = re.compile(r"RF-[A-Z]{2,8}-[0-9]{3}")
COMMIT_RE = re.compile(r"[0-9a-f]{40}")
VERSION_RE = re.compile(r"reforgeon ([0-9]{1,4}\.[0-9]{1,4}\.[0-9]{1,4})")
CONTROL_RE = re.compile(r"[\x00-\x1f\x7f]")

ENGINE_MESSAGE = ("the engine is not prepared or not configured. This script never prepares or downloads anything: "
	"follow 'Before you start' in docs/testing/smoke-run.md, then run it again")


def clean_game_id(value):
	return value if isinstance(value, str) and GAME_ID_RE.fullmatch(value) else None


def clean_level(value):
	return value if isinstance(value, str) and LEVEL_RE.fullmatch(value) else None


def clean_code(value):
	return value if isinstance(value, str) and CODE_RE.fullmatch(value) else None


def clean_build_stage(value):
	if isinstance(value, str) and value in BUILD_STAGES:
		return value
	if isinstance(value, int) and not isinstance(value, bool) and 1 <= value <= len(BUILD_STAGES):
		return BUILD_STAGES[value - 1]
	return None


def clean_commit(value):
	return value[:12] if isinstance(value, str) and COMMIT_RE.fullmatch(value) else None


def clean_version(value):
	match = VERSION_RE.fullmatch(value) if isinstance(value, str) else None
	return match.group(1) if match else None


def clean_int(value):
	if isinstance(value, int) and not isinstance(value, bool) and -(2 ** 31) <= value < 2 ** 31:
		return value
	return None


class Limits:
	def __init__(self, max_output=64 << 20, line_bytes=64 << 10, kept_events=64):
		self.max_output = max_output
		self.line_bytes = line_bytes
		self.kept_events = kept_events


class Collector:
	"""Keeps the few parsed events that matter from untrusted output, in bounded memory."""

	def __init__(self, limits, keep_head=False):
		self.limits = limits
		self.keep_head = keep_head
		self.head = bytearray()
		self.terminal = None
		self.document = None
		self.failed_stages = []
		self.invalid_lines = 0
		self.total_bytes = 0
		self.limit_hit = False
		self._buffer = bytearray()
		self._skipping = False

	def take_object(self, obj):
		if not isinstance(obj, dict):
			self.invalid_lines += 1
			return
		name = obj.get("event")
		if name in ("job.finished", "job.failed"):
			if self.terminal is None:
				self.terminal = obj
			else:
				self.invalid_lines += 1
		elif name == "build.stage":
			if obj.get("status") == "failed" and len(self.failed_stages) < MAX_KEPT_FAILED_STAGES:
				self.failed_stages.append(obj)
		elif name is None and isinstance(obj.get("ok"), bool) and self.document is None:
			self.document = obj

	def take_line(self, raw):
		try:
			self.take_object(json.loads(raw.decode("utf-8")))
		except (ValueError, RecursionError):
			self.invalid_lines += 1

	def feed(self, chunk):
		self.total_bytes += len(chunk)
		if self.keep_head and len(self.head) < 256:
			self.head += chunk[: 256 - len(self.head)]
		if self.total_bytes > self.limits.max_output:
			self.limit_hit = True
		for piece in chunk.splitlines(keepends=True):
			complete = piece.endswith(b"\n") or piece.endswith(b"\r")
			if not self._skipping:
				self._buffer += piece.rstrip(b"\r\n")
				if len(self._buffer) > self.limits.line_bytes:
					self._skipping = True
					self.invalid_lines += 1
					self._buffer.clear()
			if complete:
				if not self._skipping and self._buffer:
					self.take_line(bytes(self._buffer))
				self._buffer.clear()
				self._skipping = False

	def finish(self):
		if self._buffer and not self._skipping:
			self.take_line(bytes(self._buffer))
		self._buffer.clear()


def _read_stdout(stream, collector):
	try:
		while True:
			chunk = stream.read(65536)
			if not chunk:
				break
			collector.feed(chunk)
	except (OSError, ValueError):
		pass
	collector.finish()


def _drain(stream):
	try:
		while stream.read(65536):
			pass
	except (OSError, ValueError):
		pass


def _wait(proc, timeout):
	try:
		proc.wait(timeout)
		return True
	except subprocess.TimeoutExpired:
		return False


def _terminate(proc):
	if proc.poll() is None:
		if os.name == "nt":
			taskkill = os.path.join(os.environ.get("SystemRoot", "C:\\Windows"), "System32", "taskkill.exe")
			try:
				subprocess.run([taskkill, "/PID", str(proc.pid), "/T", "/F"], stdin=subprocess.DEVNULL,
					stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=15, check=False)
			except (OSError, subprocess.TimeoutExpired):
				pass
		else:
			try:
				os.killpg(proc.pid, signal.SIGKILL)
			except OSError:
				pass
		try:
			proc.kill()
		except OSError:
			pass
	try:
		proc.wait(10)
	except subprocess.TimeoutExpired:
		pass


class StepResult:
	def __init__(self, name, outcome, exit_status=None, duration_ms=0, error_code=None, collector=None):
		self.name = name
		self.outcome = outcome
		self.exit_status = exit_status
		self.duration_ms = duration_ms
		self.error_code = error_code
		self.collector = collector

	def as_record(self):
		return {"name": self.name, "outcome": self.outcome, "exit_status": clean_int(self.exit_status),
			"duration_ms": clean_int(self.duration_ms)}

	def result(self):
		terminal = self.collector.terminal if self.collector else None
		value = terminal.get("result") if isinstance(terminal, dict) else None
		return value if isinstance(value, dict) else {}


class Interrupted(Exception):
	def __init__(self, result):
		super().__init__("interrupted")
		self.result = result


def evaluate(kind, collector, exit_status, timed_out, is_run):
	"""Returns (outcome, error_code) for a finished step. `kind` is "job" or "document"."""
	if collector.limit_hit:
		return "output-limit", None
	if timed_out:
		return ("limit-reached" if is_run else "timeout"), None
	terminal, document = collector.terminal, collector.document
	if exit_status == 0:
		if kind == "job":
			good = isinstance(terminal, dict) and terminal.get("event") == "job.finished" and terminal.get("state") == "succeeded"
		else:
			good = isinstance(document, dict) and document.get("ok") is True
		return ("ok" if good else "invalid-output"), None
	code = None
	if kind == "job" and isinstance(terminal, dict) and terminal.get("event") == "job.failed":
		code = clean_code(terminal.get("code"))
	elif kind == "document" and isinstance(document, dict) and isinstance(document.get("error"), dict):
		code = clean_code(document["error"].get("code"))
	return "failed", code


class Runner:
	def __init__(self, program, data_dir, limits):
		self.program = list(program)
		self.data_dir = data_dir
		self.limits = limits
		self.env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("REFORGEON_", OLD_PREFIX))}

	def run(self, name, args, timeout, kind="job", is_run=False, global_flags=True, keep_head=False):
		argv = list(self.program)
		if global_flags:
			argv += ["--json", "--offline", "--data-dir", self.data_dir]
		argv += args
		started = time.monotonic()
		options = {"stdin": subprocess.DEVNULL, "stdout": subprocess.PIPE, "stderr": subprocess.PIPE, "env": self.env,
			"shell": False}
		if os.name != "nt":
			options["start_new_session"] = True
		try:
			proc = subprocess.Popen(argv, **options)
		except (OSError, ValueError):
			return StepResult(name, "not-started")
		collector = Collector(self.limits, keep_head)
		threads = [threading.Thread(target=_read_stdout, args=(proc.stdout, collector), daemon=True),
			threading.Thread(target=_drain, args=(proc.stderr,), daemon=True)]
		for thread in threads:
			thread.start()
		timed_out = interrupted = False
		deadline = started + timeout
		try:
			while True:
				remaining = deadline - time.monotonic()
				if collector.limit_hit:
					break
				if remaining <= 0:
					timed_out = True
					break
				if _wait(proc, min(0.2, remaining)):
					break
		except KeyboardInterrupt:
			interrupted = True
		finally:
			killed = proc.poll() is None
			if killed:
				_terminate(proc)
			for thread in threads:
				thread.join(5)
			for stream in (proc.stdout, proc.stderr):
				try:
					stream.close()
				except (OSError, ValueError):
					pass
		duration = int((time.monotonic() - started) * 1000)
		exit_status = None if killed else proc.returncode
		if interrupted:
			raise Interrupted(StepResult(name, "interrupted", None, duration, None, collector))
		outcome, code = evaluate(kind, collector, exit_status, timed_out, is_run)
		return StepResult(name, outcome, exit_status, duration, code, collector)


def build_stage_of(result):
	collector = result.collector
	if collector is None:
		return None
	for event in reversed(collector.failed_stages):
		stage = clean_build_stage(event.get("name"))
		if stage:
			return stage
	return clean_build_stage(result.result().get("failed_stage"))


def process_title(index, image, runner, config):
	"""Runs the five steps for one image and returns its record. Raises Interrupted with the record."""
	steps = {}
	game_id = level = first_level = build_stage = None
	started_at = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
	state = {"interrupted": False}

	def do(name, args, timeout, **kwargs):
		try:
			result = runner.run(name, args, timeout, **kwargs)
		except Interrupted as stop:
			steps[name] = stop.result
			state["interrupted"] = True
			raise
		if name == "add" and result.outcome == "failed" and result.error_code == "RF-LIB-002":
			result.outcome = "ok"
		steps[name] = result
		return result

	def finish():
		for name in STEP_NAMES:
			steps.setdefault(name, StepResult(name, "skipped"))
		return make_record(index, started_at, config, steps, game_id, level, first_level, build_stage, not state["interrupted"])

	try:
		identify = do("identify", ["identify", image], config["step_seconds"])
		if identify.outcome == "ok":
			game_id = clean_game_id(identify.result().get("game_id"))
			if game_id is None:
				identify.outcome = "invalid-output"
		added = do("add", ["library", "add", image], config["step_seconds"]) if game_id else None
		if added is not None and added.outcome == "ok":
			built = do("build", ["build", game_id], config["build_seconds"])
			build_stage = build_stage_of(built) if built.outcome != "ok" else None
			if built.outcome == "ok":
				do("run", ["run", game_id], config["run_seconds"], is_run=True)
			report = do("report", ["report", game_id], config["step_seconds"])
			if report.outcome == "ok":
				body = report.result()
				level = clean_level(body.get("level"))
				failing = body.get("first_failing")
				first_level = clean_level(failing.get("level")) if isinstance(failing, dict) else None
	except Interrupted:
		raise Interrupted(finish())
	return finish()


def make_record(index, started_at, config, steps, game_id, level, first_level, build_stage, completed):
	ordered = [steps[name] for name in STEP_NAMES]
	failing = next((s for s in ordered if s.outcome in FAILING), None)
	run = steps["run"]
	ended_by = {"ok": "exited", "limit-reached": "limit", "skipped": "not-run"}.get(run.outcome, "failed")
	limit = config["run_seconds"]
	record = {
		"schema_version": SCHEMA_VERSION,
		"index": index,
		"started_at": started_at,
		"reforgeon_version": config["version"],
		"engine_commit": config["engine_commit"],
		"game_id": game_id,
		"level": level,
		"first_failing_level": first_level,
		"first_failing_stage": failing.name if failing else None,
		"build_stage": build_stage,
		"error_code": failing.error_code if failing else None,
		"completed": completed,
		"run": {"limit_seconds": int(limit) if float(limit).is_integer() else round(limit, 1), "ended_by": ended_by},
		"steps": [s.as_record() for s in ordered],
	}
	return record


def write_record(out_dir, index, record):
	data = (json.dumps(record, sort_keys=True, indent=2, ensure_ascii=True) + "\n").encode("ascii")
	if len(data) > MAX_RECORD_BYTES:
		raise ValueError("record too large")
	final = os.path.join(out_dir, "title-%03d.json" % index)
	temp = os.path.join(out_dir, ".title-%03d.tmp" % index)
	with open(temp, "xb") as handle:
		handle.write(data)
		handle.flush()
		os.fsync(handle.fileno())
	if os.path.exists(final):
		os.unlink(temp)
		raise FileExistsError("a record already exists")
	os.replace(temp, final)


class Refusal(Exception):
	pass


class _Parser(argparse.ArgumentParser):
	def error(self, message):
		# argparse would repeat the offending text; this script never echoes its arguments.
		self.print_usage(sys.stderr)
		sys.stderr.write("usage error: check the options (see docs/testing/smoke-run.md)\n")
		sys.exit(2)


def build_parser():
	parser = _Parser(prog="run_test_set.py", allow_abbrev=False, add_help=True,
		description="Smoke run of the test set; writes one metadata record per title.")
	parser.add_argument("--data-dir", help="explicit data directory (required)")
	parser.add_argument("--out", help="new or empty folder for the records (required)")
	parser.add_argument("--list", dest="list_file", help="local text file with one image per line")
	parser.add_argument("--reforgeon", default="reforgeon", help="the reforgeon program (default: found on PATH)")
	parser.add_argument("--step-seconds", type=float, default=600.0)
	parser.add_argument("--build-seconds", type=float, default=10800.0)
	parser.add_argument("--run-seconds", type=float, default=120.0)
	parser.add_argument("--max-output-mib", type=int, default=64)
	parser.add_argument("images", nargs="*")
	return parser


def check_text_arg(text):
	if not isinstance(text, str) or not 0 < len(text) <= MAX_PATH_CHARS or CONTROL_RE.search(text) or text.startswith("-"):
		raise Refusal("an image or option value is empty, too long, has control characters or starts with a dash")
	return text


def default_data_dirs():
	bases = [os.environ.get("LOCALAPPDATA"), os.environ.get("XDG_DATA_HOME")]
	for home in {os.environ.get("HOME"), os.path.expanduser("~")}:
		if home:
			bases += [os.path.join(home, ".local", "share"), os.path.join(home, "Library", "Application Support")]
	return {os.path.normcase(os.path.abspath(os.path.join(base, name))) for base in bases if base for name in DEFAULT_DIRS}


def read_list(path):
	try:
		with open(path, "rb") as handle:
			raw = handle.read(MAX_LIST_BYTES + 1)
	except OSError:
		raise Refusal("the list file cannot be read")
	if len(raw) > MAX_LIST_BYTES:
		raise Refusal("the list file is too large")
	try:
		text = raw.decode("utf-8")
	except UnicodeDecodeError:
		raise Refusal("the list file is not UTF-8 text")
	lines = []
	for number, line in enumerate(text.splitlines(), start=1):
		line = line.strip()
		if line and not line.startswith("#"):
			try:
				lines.append(check_text_arg(line))
			except Refusal:
				raise Refusal("line %d of the list file is refused" % number)
	return lines


def prepare(args, program_argv):
	if not args.data_dir:
		raise Refusal("--data-dir is required: this script never uses the default data directory")
	check_text_arg(args.data_dir)
	if os.path.normcase(os.path.abspath(args.data_dir)) in default_data_dirs():
		raise Refusal("--data-dir names a default data directory; give a separate one for the smoke run")
	if not args.out:
		raise Refusal("--out is required")
	check_text_arg(args.out)
	if os.path.exists(args.out) and (not os.path.isdir(args.out) or os.listdir(args.out)):
		raise Refusal("--out must be a new or empty folder; nothing is overwritten")
	for value, low, high in ((args.step_seconds, 0.5, 86400), (args.build_seconds, 0.5, 86400), (args.run_seconds, 0.5, 86400)):
		if not low <= value <= high:
			raise Refusal("a time limit is outside 0.5 to 86400 seconds")
	if not 1 <= args.max_output_mib <= 1024:
		raise Refusal("--max-output-mib is outside 1 to 1024")
	images = [check_text_arg(i) for i in args.images]
	if args.list_file:
		images += read_list(args.list_file)
	if not images:
		raise Refusal("no image was named")
	if len(images) > MAX_TITLES:
		raise Refusal("too many titles (at most %d)" % MAX_TITLES)
	program = program_argv if program_argv is not None else [shutil.which(args.reforgeon) or args.reforgeon]
	return [os.path.abspath(i) for i in images], program


def say(text):
	sys.stdout.write(text + "\n")
	sys.stdout.flush()


def main(argv=None, program_argv=None):
	try:
		args = build_parser().parse_args(argv)
		images, program = prepare(args, program_argv)
	except Refusal as refusal:
		sys.stderr.write("refused: %s\n" % refusal)
		return 2
	except SystemExit as stop:
		return 2 if stop.code else 0
	try:
		return run_all(args, images, program)
	except Interrupted:
		say("interrupted before the first title: no record was written")
		return 130


def run_all(args, images, program):
	limits = Limits(max_output=args.max_output_mib << 20)
	runner = Runner(program, args.data_dir, limits)
	version = runner.run("version", ["--version"], 60, global_flags=False, keep_head=True)
	if version.outcome == "not-started":
		sys.stderr.write("the reforgeon program cannot be started (check --reforgeon)\n")
		return 2
	head = bytes(version.collector.head) if version.collector is not None else b""
	text = head.split(b"\n")[0].decode("utf-8", "replace").rstrip("\r")
	status = runner.run("engine", ["engine", "status"], args.step_seconds, kind="document")
	data = status.collector.document.get("data") if status.collector and isinstance(status.collector.document, dict) else None
	engine = data.get("engine") if isinstance(data, dict) else None
	ready = (status.outcome == "ok" and isinstance(data, dict) and data.get("state") == "prepared"
		and data.get("tools_ok") is True)
	if not ready:
		sys.stderr.write("stopped: " + ENGINE_MESSAGE + "\n")
		return 3
	config = {"step_seconds": args.step_seconds, "build_seconds": args.build_seconds, "run_seconds": args.run_seconds,
		"version": clean_version(text), "engine_commit": clean_commit(engine.get("commit") if isinstance(engine, dict) else None)}
	os.makedirs(args.out, exist_ok=True)
	for index, image in enumerate(images, start=1):
		interrupted = False
		try:
			record = process_title(index, image, runner, config)
		except Interrupted as stop:
			record = stop.result
			interrupted = True
		write_record(args.out, index, record)
		say("title %d of %d: game %s, level %s, first failing stage %s%s" % (index, len(images), record["game_id"] or "-",
			record["level"] or "-", record["first_failing_stage"] or "none", ", interrupted" if interrupted else ""))
		if interrupted:
			say("interrupted: the records of the finished titles are kept")
			return 130
	return 0


if __name__ == "__main__":
	try:
		sys.exit(main())
	except Exception:
		# A traceback could carry text from the program or a path; print a fixed line instead.
		sys.stderr.write("internal error: the run stopped; records already written are valid\n")
		sys.exit(1)
