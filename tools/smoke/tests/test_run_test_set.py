"""Tests of tools/smoke/run_test_set.py with a fake `reforgeon` program (fake_reforgeon.py).

Everything here is synthetic: no disc image exists, no real data directory is touched, and the
fake prints JSON built from the structure of the real program at eb92756 (see the fake's header).
"""

import contextlib
import importlib.util
import io
import json
import os
import pathlib
import re
import sys
import tempfile
import time
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
SMOKE_DIR = HERE.parent
REPO_ROOT = SMOKE_DIR.parent.parent
FAKE = HERE / "fake_reforgeon.py"
GOLDEN_DIR = REPO_ROOT / "crates" / "reforgeon-cli" / "tests" / "golden"

SPEC = importlib.util.spec_from_file_location("run_test_set", SMOKE_DIR / "run_test_set.py")
rts = importlib.util.module_from_spec(SPEC)
sys.modules["run_test_set"] = rts
SPEC.loader.exec_module(rts)

PROGRAM = [sys.executable, "-I", str(FAKE)]
FORBIDDEN_TEXT = [
	re.compile(r"[A-Za-z]:[\\/]"),
	re.compile(r"/(home|Users|tmp|var)/"),
	re.compile(r"\\"),
	re.compile(r"\.(iso|chd|bin|elf)\b", re.IGNORECASE),
	re.compile(r"[0-9a-fA-F]{16,}"),
	re.compile(r"[\x00-\x08\x0b-\x1f\x7f]"),
	re.compile(r"someone|SECRETHOST|MARKER", re.IGNORECASE),
]
HOSTILE = "C:\\Users\\someone\\games\\MARKER.iso /home/someone/MARKER " + "ab" * 32 + " \x1b[2J\x00\r"


def pid_alive(pid):
	if os.name == "nt":
		import ctypes

		handle = ctypes.windll.kernel32.OpenProcess(0x1000, False, pid)
		if not handle:
			return False
		code = ctypes.c_ulong()
		ctypes.windll.kernel32.GetExitCodeProcess(handle, ctypes.byref(code))
		ctypes.windll.kernel32.CloseHandle(handle)
		return code.value == 259
	try:
		os.kill(pid, 0)
	except OSError:
		return False
	return True


class Harness(unittest.TestCase):
	def setUp(self):
		self.tmp = tempfile.TemporaryDirectory()
		self.addCleanup(self.tmp.cleanup)
		root = pathlib.Path(self.tmp.name)
		self.root = root
		self.out = root / "MARKER_OUT"
		self.data = root / "MARKER_DATA"
		self.images = [str(root / "MARKER_SECRET_DIR" / "MARKER_ONE.iso"), str(root / "MARKER_SECRET_DIR" / "MARKER_TWO.iso")]
		self.log = root / "calls.log"
		self.state = root / "state"
		self.state.mkdir()
		env = {"SMOKE_FAKE_LOG": str(self.log), "SMOKE_FAKE_STATE": str(self.state),
			"SMOKE_FAKE_SCENARIO": str(root / "scenario.json")}
		patcher = mock.patch.dict(os.environ, env)
		patcher.start()
		self.addCleanup(patcher.stop)
		self.scenario({})

	def scenario(self, commands):
		(self.root / "scenario.json").write_text(json.dumps({"commands": commands}), encoding="utf-8")
		for item in self.state.glob("*.count"):
			item.unlink()

	def run_script(self, images=None, extra=None, data=True, out=True, program=PROGRAM):
		argv = []
		if data:
			argv += ["--data-dir", str(self.data)]
		if out:
			argv += ["--out", str(self.out)]
		argv += ["--step-seconds", "20", "--build-seconds", "20", "--run-seconds", "1"]
		argv += extra or []
		argv += self.images if images is None else images
		stdout, stderr = io.StringIO(), io.StringIO()
		with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
			code = rts.main(argv, program_argv=program)
		return code, stdout.getvalue(), stderr.getvalue()

	def records(self):
		return [json.loads(p.read_text(encoding="utf-8")) for p in sorted(self.out.glob("title-*.json"))]

	def calls(self):
		if not self.log.exists():
			return []
		return [json.loads(line) for line in self.log.read_text(encoding="utf-8").splitlines()]

	def assert_clean(self, *texts):
		for text in texts:
			for pattern in FORBIDDEN_TEXT:
				self.assertIsNone(pattern.search(text), (pattern.pattern, text[:300]))
			for marker in (str(self.root), self.tmp.name):
				self.assertNotIn(marker, text)

	def step(self, record, name):
		return next(s for s in record["steps"] if s["name"] == name)


class Success(Harness):
	def test_one_title_runs_every_command_with_the_required_flags(self):
		code, out, err = self.run_script(images=self.images[:1])
		self.assertEqual(code, 0, err)
		(record,) = self.records()
		self.assertEqual(record["game_id"], "SLUS-21672")
		self.assertEqual(record["level"], "C3")
		self.assertEqual(record["first_failing_level"], "C4")
		self.assertIsNone(record["first_failing_stage"])
		self.assertEqual(record["engine_commit"], "a1b2c3d4e5f6")
		self.assertEqual(record["reforgeon_version"], "0.7.0")
		self.assertTrue(record["completed"])
		self.assertEqual([s["name"] for s in record["steps"]], ["identify", "add", "build", "run", "report"])
		self.assertTrue(all(s["outcome"] == "ok" for s in record["steps"]), record["steps"])
		calls = self.calls()
		commands = calls
		self.assertEqual(commands[0], ["--version"])
		for argv in commands[1:]:
			self.assertEqual(argv[:4], ["--json", "--offline", "--data-dir", str(self.data)], argv)
		tails = [argv[4:] for argv in commands[1:]]
		self.assertEqual(tails[0], ["engine", "status"])
		self.assertEqual(tails[1][0], "identify")
		self.assertEqual(tails[2][:2], ["library", "add"])
		self.assertEqual([t[0] for t in tails[3:]], ["build", "run", "report"])
		self.assertEqual(tails[3], ["build", "SLUS-21672"])
		self.assert_clean(out, err, json.dumps(record))

	def test_two_titles_make_two_records_and_the_screen_has_no_path(self):
		code, out, err = self.run_script()
		self.assertEqual(code, 0)
		self.assertEqual(len(self.records()), 2)
		self.assertEqual(sorted(p.name for p in self.out.iterdir()), ["title-001.json", "title-002.json"])
		self.assert_clean(out, err)

	def test_the_run_stops_at_the_time_limit_and_that_is_not_a_failure(self):
		self.scenario({"run": {"sleep": 30}})
		code, out, err = self.run_script(images=self.images[:1])
		(record,) = self.records()
		self.assertEqual(self.step(record, "run")["outcome"], "limit-reached")
		self.assertEqual(record["run"]["ended_by"], "limit")
		self.assertEqual(record["run"]["limit_seconds"], 1)
		self.assertIsNone(record["first_failing_stage"])
		self.assertEqual(self.step(record, "report")["outcome"], "ok")

	def test_a_game_that_exits_early_with_success_is_recorded_as_exited(self):
		code, _, _ = self.run_script(images=self.images[:1])
		(record,) = self.records()
		self.assertEqual(record["run"]["ended_by"], "exited")

	def test_exit_statuses_and_durations_are_integers(self):
		self.run_script(images=self.images[:1])
		(record,) = self.records()
		for step in record["steps"]:
			self.assertIsInstance(step["duration_ms"], int)
			self.assertEqual(step["exit_status"], 0)


class ScanCanFail(Harness):
	def test_the_forbidden_content_scan_catches_what_it_is_meant_to_catch(self):
		for text in ["C:\\Users\\u\\x", "/home/u/x", "see " + "ab" * 16, "disc.iso", "esc \x1b[2J", "MARKER", self.tmp.name]:
			with self.subTest(text=text[:12]):
				with self.assertRaises(AssertionError):
					self.assert_clean(text)
		self.assert_clean("title 1 of 2: game SLUS-21672, level C3, first failing stage none")


class Failures(Harness):
	STAGES = [("identify", "identify", ["add", "build", "run", "report"]), ("library-add", "add", ["build", "run", "report"]),
		("build", "build", ["run"]), ("run", "run", []), ("report", "report", [])]

	def test_every_stage_failing_is_recorded_and_the_next_title_still_runs(self):
		for key, stage, skipped in self.STAGES:
			with self.subTest(stage=stage):
				if self.out.exists():
					self.out = self.root / ("MARKER_OUT_" + stage)
				self.scenario({key: [{"mode": "fail", "code": "RF-ENGINE-004", "exit": 21, "stage": "translate"}, {}]})
				code, out, err = self.run_script()
				self.assertEqual(code, 0, err)
				first, second = self.records()
				self.assertEqual(first["first_failing_stage"], stage)
				self.assertEqual(first["error_code"], "RF-ENGINE-004")
				self.assertEqual(self.step(first, stage)["outcome"], "failed")
				self.assertEqual(self.step(first, stage)["exit_status"], 21)
				for name in skipped:
					self.assertEqual(self.step(first, name)["outcome"], "skipped", (stage, name))
				self.assertIsNone(second["first_failing_stage"], stage)
				self.assertTrue(second["completed"])
				if stage == "build":
					self.assertEqual(first["build_stage"], "translate")
					self.assertEqual(self.step(first, "report")["outcome"], "ok")
				self.assert_clean(out, err, json.dumps(first))

	def test_the_report_is_still_asked_after_a_failed_run_and_is_the_only_source_of_the_level(self):
		self.scenario({"run": {"mode": "fail", "code": "RF-ENGINE-006", "exit": 22}, "report": {"fields": {"level": "C2"}}})
		self.run_script(images=self.images[:1])
		(record,) = self.records()
		self.assertEqual(record["level"], "C2")
		self.assertEqual(record["first_failing_stage"], "run")
		self.scenario({"run": {"mode": "fail", "exit": 22}, "report": {"mode": "fail", "exit": 1}})
		self.out = self.root / "OUT2"
		self.run_script(images=self.images[:1])
		(record,) = self.records()
		self.assertIsNone(record["level"], "no report, no level: the script never invents one")

	def test_a_build_timeout_is_recorded_and_the_child_is_killed(self):
		pidfile = self.root / "child.pid"
		self.scenario({"build": [{"sleep": 60, "pidfile": str(pidfile)}, {}]})
		started = time.monotonic()
		code, out, err = self.run_script(extra=["--build-seconds", "1"])
		self.assertLess(time.monotonic() - started, 30)
		first, second = self.records()
		self.assertEqual(first["first_failing_stage"], "build")
		self.assertEqual(self.step(first, "build")["outcome"], "timeout")
		self.assertIsNone(self.step(first, "build")["exit_status"], "a killed child has no exit status")
		self.assertIsNone(second["first_failing_stage"])
		pid = int(pidfile.read_text())
		deadline = time.monotonic() + 5
		while pid_alive(pid) and time.monotonic() < deadline:
			time.sleep(0.1)
		self.assertFalse(pid_alive(pid), "the timed-out child must be dead")

	def test_a_program_that_cannot_start_stops_early(self):
		code, out, err = self.run_script(program=[str(self.root / "MARKER_NO_SUCH_PROGRAM")])
		self.assertEqual(code, 2)
		self.assertFalse(self.out.exists())
		self.assert_clean(out, err)


class BadOutput(Harness):
	def check_invalid(self, behaviour, outcome, key="identify", extra=None):
		self.scenario({key: behaviour})
		code, out, err = self.run_script(images=self.images[:1], extra=extra)
		self.assertEqual(code, 0, err)
		(record,) = self.records()
		self.assertEqual(record["first_failing_stage"], "identify" if key == "identify" else key)
		return record

	def test_not_json_is_invalid_output(self):
		record = self.check_invalid({"mode": "raw", "lines": ["not json", "{broken", "\x1b[2J"]}, "invalid-output")
		self.assertEqual(self.step(record, "identify")["outcome"], "invalid-output")

	def test_exit_zero_without_a_terminal_event_is_invalid_output(self):
		record = self.check_invalid({"mode": "raw", "lines": ['{"event":"job.started"}']}, "invalid-output")
		self.assertEqual(self.step(record, "identify")["outcome"], "invalid-output")

	def test_empty_output_is_invalid_output(self):
		record = self.check_invalid({"mode": "raw", "lines": []}, "invalid-output")
		self.assertEqual(self.step(record, "identify")["outcome"], "invalid-output")

	def test_a_line_over_the_line_limit_is_dropped_not_stored(self):
		record = self.check_invalid({"mode": "longline", "bytes": 300000}, "invalid-output")
		self.assertEqual(self.step(record, "identify")["outcome"], "invalid-output")

	def test_output_beyond_the_total_limit_stops_the_child(self):
		record = self.check_invalid({"mode": "flood", "bytes": 50 << 20}, "output-limit", extra=["--max-output-mib", "1"])
		self.assertEqual(self.step(record, "identify")["outcome"], "output-limit")

	def test_a_failure_exit_without_a_failure_event_has_no_error_code(self):
		record = self.check_invalid({"mode": "raw", "lines": ["x"], "exit": 7}, "failed")
		self.assertEqual(self.step(record, "identify")["outcome"], "failed")
		self.assertEqual(self.step(record, "identify")["exit_status"], 7)
		self.assertIsNone(record["error_code"])

	def test_stderr_is_never_stored_or_shown(self):
		self.scenario({"identify": {"mode": "raw", "lines": ["x"], "exit": 1, "stderr": "error: " + HOSTILE}})
		code, out, err = self.run_script(images=self.images[:1])
		self.assert_clean(out, err, json.dumps(self.records()))


class Hostile(Harness):
	def test_hostile_strings_in_every_field_never_reach_a_record_or_the_screen(self):
		hostile_result = {"game_id": HOSTILE, "level": HOSTILE, "first_failing": {"level": HOSTILE, "reason": HOSTILE},
			"build_id": HOSTILE, "paths": {"json": HOSTILE}, "failed_stage": HOSTILE, "outcome": HOSTILE}
		self.scenario({
			"version": {"text": "reforgeon " + HOSTILE},
			"engine-status": {"fields": {"engine": {"commit": HOSTILE + "a" * 40, "kind": HOSTILE}}},
			"identify": {"fields": {"game_id": HOSTILE, "volume_id": HOSTILE}},
			"library-add": {"fields": {"entry": {"game_id": HOSTILE}}},
			"build": {"fields": hostile_result},
			"run": {"fields": hostile_result},
			"report": {"fields": hostile_result},
		})
		code, out, err = self.run_script()
		self.assertEqual(code, 3 if not self.records() else 0, err)
		for record in self.records():
			self.assertIsNone(record["game_id"])
			self.assertIsNone(record["level"])
			self.assertIsNone(record["first_failing_level"])
			self.assertIsNone(record["reforgeon_version"])
			self.assert_clean(json.dumps(record))
		self.assert_clean(out, err)

	def test_hostile_failure_text_cannot_enter_the_record(self):
		self.scenario({"build": {"mode": "fail", "code": HOSTILE, "message": HOSTILE, "stage": HOSTILE, "exit": 21}})
		code, out, err = self.run_script(images=self.images[:1])
		(record,) = self.records()
		self.assertIsNone(record["error_code"])
		self.assertIsNone(record["build_stage"])
		self.assertEqual(record["first_failing_stage"], "build")
		self.assert_clean(out, err, json.dumps(record))

	def test_the_whole_output_has_no_forbidden_content_with_valid_and_hostile_fields_mixed(self):
		self.scenario({
			"build": [{"mode": "fail", "code": "RF-ENGINE-004", "message": HOSTILE, "stage": "translate", "exit": 21}, {}],
			"report": {"fields": {"first_failing": {"level": "C4", "reason": HOSTILE}}},
			"run": [{"mode": "raw", "lines": [HOSTILE, json.dumps({"event": "job.failed", "code": HOSTILE})], "exit": 1, "stderr": HOSTILE}, {}],
		})
		code, out, err = self.run_script()
		combined = out + err + "".join(p.read_text(encoding="utf-8") for p in self.out.iterdir())
		self.assert_clean(combined)
		for record in self.records():
			self.assertEqual(set(record), rts.RECORD_FIELDS)
			self.assertLess(len(json.dumps(record)), rts.MAX_RECORD_BYTES)

	def test_the_record_has_only_the_allow_listed_fields_and_step_fields(self):
		self.run_script(images=self.images[:1])
		(record,) = self.records()
		self.assertEqual(set(record), rts.RECORD_FIELDS)
		for step in record["steps"]:
			self.assertEqual(set(step), rts.STEP_FIELDS)


class Interruption(Harness):
	def test_ctrl_c_kills_the_child_keeps_finished_records_and_marks_the_interrupted_one(self):
		pidfile = self.root / "run.pid"
		self.scenario({"build": [{}, {"sleep": 60, "pidfile": str(pidfile)}]})
		real_wait = rts._wait
		state = {"hit": False}

		def interrupting_wait(proc, timeout):
			if pidfile.exists() and not state["hit"]:
				state["hit"] = True
				raise KeyboardInterrupt
			return real_wait(proc, timeout)

		with mock.patch.object(rts, "_wait", interrupting_wait):
			code, out, err = self.run_script(extra=["--build-seconds", "30"])
		self.assertEqual(code, 130)
		first, second = self.records()
		self.assertTrue(first["completed"])
		self.assertFalse(second["completed"])
		self.assertEqual(self.step(second, "build")["outcome"], "interrupted")
		self.assertEqual(second["first_failing_stage"], "build")
		pid = int(pidfile.read_text())
		deadline = time.monotonic() + 5
		while pid_alive(pid) and time.monotonic() < deadline:
			time.sleep(0.1)
		self.assertFalse(pid_alive(pid))
		self.assert_clean(out, err)


class MissingEngine(Harness):
	def test_an_engine_that_is_not_prepared_stops_early_with_no_record_and_no_other_command(self):
		self.scenario({"engine-status": {"fields": {"state": "not-prepared"}}})
		code, out, err = self.run_script()
		self.assertEqual(code, 3)
		self.assertFalse(self.out.exists())
		self.assertEqual(len(self.calls()), 2, "the version and the engine status only")
		self.assertIn("not prepared", out + err)
		self.assertIn("smoke-run.md", out + err)
		self.assert_clean(out, err)

	def test_an_engine_that_is_not_configured_stops_early(self):
		self.scenario({"engine-status": {"mode": "fail", "code": "RF-ENGINE-008", "exit": 20}})
		code, out, err = self.run_script()
		self.assertEqual(code, 3)
		self.assertFalse(self.out.exists())
		self.assertEqual(len(self.calls()), 2)

	def test_tools_not_ok_stops_early(self):
		self.scenario({"engine-status": {"fields": {"tools_ok": False}}})
		self.assertEqual(self.run_script()[0], 3)

	def test_nothing_is_downloaded_the_script_never_prepares_or_configures(self):
		self.run_script()
		for argv in self.calls():
			joined = " ".join(argv)
			self.assertNotIn("prepare", joined)
			self.assertNotIn("config", joined)
			if "--json" in argv:
				self.assertIn("--offline", argv)


class Refusals(Harness):
	def refused(self, code_expected=2, **kwargs):
		code, out, err = self.run_script(**kwargs)
		self.assertEqual(code, code_expected, (out, err))
		self.assertEqual(self.calls(), [], "nothing was started")
		self.assert_clean(out, err)
		return out + err

	def test_no_data_dir_is_refused(self):
		self.refused(data=False)

	def test_the_default_data_directories_are_refused(self):
		base = self.root / "home"
		env = {"LOCALAPPDATA": str(base / "local"), "HOME": str(base / "home"), "XDG_DATA_HOME": str(base / "xdg")}
		candidates = [base / "local" / "reforgeon", base / "local" / rts.OLD_DIR, base / "home" / ".local" / "share" / "reforgeon",
			base / "xdg" / "reforgeon", base / "home" / "Library" / "Application Support" / rts.OLD_DIR]
		with mock.patch.dict(os.environ, env):
			for candidate in candidates:
				self.data = candidate
				self.refused()

	def test_an_existing_non_empty_out_folder_is_refused_and_nothing_is_overwritten(self):
		self.out.mkdir()
		(self.out / "title-001.json").write_text("keep", encoding="utf-8")
		self.refused()
		self.assertEqual((self.out / "title-001.json").read_text(encoding="utf-8"), "keep")

	def test_an_out_that_is_a_file_is_refused(self):
		self.out.write_text("x", encoding="utf-8")
		self.refused()

	def test_no_out_is_refused(self):
		self.refused(out=False)

	def test_no_images_is_refused(self):
		self.refused(images=[])

	def test_an_image_that_looks_like_an_option_is_refused(self):
		self.refused(images=["--data-dir"])

	def test_an_empty_run_limit_is_refused(self):
		self.refused(extra=["--run-seconds", "0"])

	def test_usage_errors_do_not_echo_the_arguments(self):
		stdout, stderr = io.StringIO(), io.StringIO()
		with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
			code = rts.main(["--bogus", "MARKER_VALUE", "--data-dir", "MARKER_D"], program_argv=PROGRAM)
		self.assertEqual(code, 2)
		self.assert_clean(stdout.getvalue(), stderr.getvalue())
		self.assertNotIn("bogus", stderr.getvalue())

	def test_the_title_does_not_need_to_exist_the_script_never_opens_an_image(self):
		code, _, _ = self.run_script(images=self.images[:1])
		self.assertEqual(code, 0)
		self.assertFalse(pathlib.Path(self.images[0]).exists())


class ListFile(Harness):
	def listed(self, text, expect=0):
		path = self.root / "titles.txt"
		path.write_bytes(text if isinstance(text, bytes) else text.encode("utf-8"))
		code, out, err = self.run_script(images=[], extra=["--list", str(path)])
		self.assertEqual(code, expect, (out, err))
		self.assert_clean(out, err)
		return code

	def test_comments_and_blank_lines_are_skipped(self):
		self.listed("# local list\n\n%s\n  \n%s\n" % tuple(self.images))
		self.assertEqual(len(self.records()), 2)

	def test_control_characters_and_options_are_refused_without_echo(self):
		self.listed("good\x00bad\n", expect=2)
		self.listed("--json\n", expect=2)
		self.listed(b"\xff\xfe\n", expect=2)

	def test_a_huge_list_is_refused(self):
		self.listed("\n".join(["x" * 10] * (rts.MAX_TITLES + 1)), expect=2)
		self.listed("x" * (rts.MAX_LIST_BYTES + 1), expect=2)

	def test_a_missing_list_file_is_refused(self):
		code, out, err = self.run_script(images=[], extra=["--list", str(self.root / "MARKER_none.txt")])
		self.assertEqual(code, 2)
		self.assert_clean(out, err)


class FakeMatchesTheRealProgram(unittest.TestCase):
	"""The fake's documents are checked against the goldens of the real program (eb92756)."""

	@staticmethod
	def golden_lines(name):
		text = (GOLDEN_DIR / name).read_text(encoding="utf-8")
		body = text.split("--- stdout ---\n", 1)[1].split("--- stderr ---", 1)[0]
		body = re.sub(r"<MS>", "0", body)
		return [json.loads(line) for line in body.splitlines() if line.strip()]

	@staticmethod
	def fake_lines(key):
		sys.path.insert(0, str(HERE))
		try:
			import fake_reforgeon as fake
		finally:
			sys.path.pop(0)
		buffer = io.StringIO()
		with contextlib.redirect_stdout(buffer):
			fake.ok_output(key, {})
		return [json.loads(line) for line in buffer.getvalue().splitlines()]

	def test_event_names_and_the_terminal_keys_match_the_goldens(self):
		for key, golden in [("identify", "identify.json.txt"), ("library-add", "library-add.json.txt"),
				("build", "build.json.txt"), ("run", "run.json.txt"), ("report", "report.json.txt")]:
			with self.subTest(key=key):
				real, fake = self.golden_lines(golden), self.fake_lines(key)
				self.assertEqual({e["event"] for e in fake}, {e["event"] for e in real})
				self.assertEqual(set(fake[-1]), set(real[-1]))
				self.assertEqual(set(fake[-1]["result"]) - set(real[-1]["result"]) - {"schema_version"}, set())

	def test_engine_status_matches_the_golden(self):
		real = self.golden_lines("engine-status-after.json.txt")[0]
		fake = self.fake_lines("engine-status")[0]
		self.assertEqual(set(fake), set(real))
		self.assertEqual(set(fake["data"]), set(real["data"]))
		self.assertEqual(set(fake["data"]["engine"]), set(real["data"]["engine"]))

	def test_the_parser_reads_the_real_goldens(self):
		collector = rts.Collector(rts.Limits())
		for event in self.golden_lines("build.json.txt"):
			collector.take_object(event)
		self.assertEqual(collector.terminal["state"], "succeeded")
		collector = rts.Collector(rts.Limits())
		for event in self.golden_lines("report.json.txt"):
			collector.take_object(event)
		self.assertEqual(rts.clean_level(collector.terminal["result"]["level"]), "C3")
		self.assertEqual(rts.clean_level(collector.terminal["result"]["first_failing"]["level"]), "C4")


class Validators(unittest.TestCase):
	def test_game_id_level_code_stage_and_commit_patterns(self):
		self.assertEqual(rts.clean_game_id("SLUS-21672"), "SLUS-21672")
		for bad in ["slus-21672", "SLUS-2167", "SLUS-21672\n", "SLUS-21672 ", 5, None, "C:\\x"]:
			self.assertIsNone(rts.clean_game_id(bad))
		self.assertEqual(rts.clean_level("C0"), "C0")
		for bad in ["C10", "c3", "C3\n", "level", 3]:
			self.assertIsNone(rts.clean_level(bad))
		self.assertEqual(rts.clean_code("RF-ENGINE-004"), "RF-ENGINE-004")
		for bad in ["RF-ENGINE-4", "rf-engine-004", "RF-ENGINE-004\n", "x" * 40]:
			self.assertIsNone(rts.clean_code(bad))
		self.assertEqual(rts.clean_build_stage("translate"), "translate")
		self.assertEqual(rts.clean_build_stage(3), "translate")
		for bad in ["Translate", "../x", 0, 7, True, None]:
			self.assertIsNone(rts.clean_build_stage(bad))
		self.assertEqual(rts.clean_commit("a" * 40), "a" * 12)
		for bad in ["a" * 39, "g" * 40, "A" * 40, None, 5]:
			self.assertIsNone(rts.clean_commit(bad))
		self.assertEqual(rts.clean_version("reforgeon 0.7.0"), "0.7.0")
		for bad in ["reforgeon 0.7", "other 0.7.0", "reforgeon 0.7.0 extra"]:
			self.assertIsNone(rts.clean_version(bad))
		self.assertIsNone(rts.clean_int(True))
		self.assertIsNone(rts.clean_int(2 ** 40))
		self.assertEqual(rts.clean_int(-1), -1)


if __name__ == "__main__":
	unittest.main()
