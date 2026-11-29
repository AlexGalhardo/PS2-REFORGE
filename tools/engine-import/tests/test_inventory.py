import hashlib
import io
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
import unittest.mock
from contextlib import redirect_stderr, redirect_stdout

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import helpers  # noqa: E402

inv = helpers.load("inventory")

BSD = (
	"// Redistribution and use in source and binary forms, with or without\n"
	"// modification, are permitted provided that the following conditions are met:\n"
)
MIT = "// Permission is hereby granted, free of charge, to any person obtaining a copy\n"
GNU = "// This program is free software; see the GNU General Public License for details.\n"
NOTICES_HEAD = "# Third-party notices\n\n| Component | Licence | Holder | What | Where |\n| --- | --- | --- | --- | --- |\n"


def row(name, licence, where):
	return f"| {name} | {licence} | someone | something | {where} |\n"


class Case(unittest.TestCase):
	def setUp(self):
		self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="inv-"))
		self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
		self.repo = helpers.Repo(self.tmp)

	def scan(self, base, candidate=None, **kw):
		candidate = candidate or base
		if "notices" not in kw:
			present = subprocess.run(["git", "-C", str(self.repo.path), "cat-file", "-e", f"{candidate}:{inv.DEFAULT_NOTICES}"],
				capture_output=True).returncode == 0
			kw["notices"] = inv.DEFAULT_NOTICES if present else None
		return inv.scan(self.repo.path, base, candidate, **kw)

	def entry(self, result, path, scope="candidate"):
		found = [e for e in result.entries if path in e.paths and e.scope == scope]
		self.assertEqual(len(found), 1, f"{path}: {len(found)} entries")
		return found[0]

	def reasons(self, entry):
		return {r for r, _ in entry.unresolved}


class CoverageOfBlobs(Case):
	def test_every_blob_once_with_all_its_paths(self):
		self.repo.write("a/one.txt", "same\n")
		self.repo.write("b/two.txt", "same\n")
		self.repo.write("c.txt", "other\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(len(result.entries), 2)
		shared = self.entry(result, "a/one.txt")
		self.assertEqual(shared.paths, {"a/one.txt", "b/two.txt"})
		self.assertEqual(len({e.blob for e in result.entries}), len(result.entries))

	def test_deleted_file_in_history_is_listed_as_history(self):
		self.repo.write("keep.txt", "keep\n")
		self.repo.write("gone.txt", "gone\n")
		first = self.repo.commit()
		self.repo.remove("gone.txt")
		head = self.repo.commit()
		result = self.scan(first, head)
		gone = self.entry(result, "gone.txt", "history")
		self.assertEqual(gone.status, "history")
		self.assertEqual(self.entry(result, "keep.txt").scope, "candidate")

	def test_old_versions_of_a_path_each_get_an_entry(self):
		self.repo.write("f.txt", "v1\n")
		self.repo.commit()
		self.repo.write("f.txt", "v2\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(len([e for e in result.entries if "f.txt" in e.paths]), 2)
		self.assertEqual(len([e for e in result.entries if e.scope == "candidate"]), 1)

	def test_merged_branch_blobs_are_found(self):
		self.repo.write("base.txt", "base\n")
		base = self.repo.commit()
		self.repo.branch("side")
		self.repo.write("side/only.txt", "side\n")
		self.repo.commit()
		self.repo.write("side/deleted.txt", "temp\n")
		self.repo.commit()
		self.repo.remove("side/deleted.txt")
		self.repo.commit()
		self.repo.checkout("main")
		self.repo.write("main.txt", "main\n")
		self.repo.commit()
		head = self.repo.merge("side")
		result = self.scan(base, head)
		self.assertEqual(self.entry(result, "side/only.txt").scope, "candidate")
		self.assertEqual(self.entry(result, "side/deleted.txt", "history").status, "history")

	def test_report_ids_are_unique_prefixes(self):
		for i in range(30):
			self.repo.write(f"f{i}.txt", f"content {i}\n")
		head = self.repo.commit()
		text = inv.render(self.scan(head))
		ids = [line.split("|")[1].strip(" `") for line in text.splitlines() if line.startswith("| `")]
		self.assertEqual(len(ids), 30)
		self.assertEqual(len(set(ids)), 30)


class Licences(Case):
	def test_plain_file_has_no_marker(self):
		self.repo.write("LICENSE", "MIT License\n\n" + MIT)
		self.repo.write("src/a.cpp", "int main() {}\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(self.entry(result, "src/a.cpp").status, "no-marker")
		self.assertEqual(self.entry(result, "LICENSE").status, "licence-document")

	def test_third_party_licence_without_notice_is_unresolved(self):
		self.repo.write("lib/t.cpp", BSD)
		head = self.repo.commit()
		entry = self.entry(self.scan(head), "lib/t.cpp")
		self.assertEqual(entry.status, "unresolved")
		self.assertEqual(self.reasons(entry), {"notice-missing"})

	def test_third_party_licence_with_notice_row_is_credited(self):
		self.repo.write("lib/t.cpp", BSD)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Lib", "BSD 2-clause", "`lib/t.cpp`"))
		head = self.repo.commit()
		self.assertEqual(self.entry(self.scan(head), "lib/t.cpp").status, "third-party-credited")

	def test_directory_token_covers_files_below_it(self):
		self.repo.write("lib/deep/t.cpp", BSD)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Lib", "BSD 2-clause", "`lib/deep/`"))
		head = self.repo.commit()
		self.assertEqual(self.entry(self.scan(head), "lib/deep/t.cpp").status, "third-party-credited")

	def test_directory_token_does_not_cover_a_sibling_with_the_same_prefix(self):
		self.repo.write("lib/deep/keep.txt", "x\n")
		self.repo.write("lib/deeper.cpp", BSD)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Lib", "BSD 2-clause", "`lib/deep/`"))
		head = self.repo.commit()
		self.assertEqual(self.reasons(self.entry(self.scan(head), "lib/deeper.cpp")), {"notice-missing"})

	def test_two_licence_families_in_one_file_are_ambiguous(self):
		self.repo.write("mix.cpp", BSD + MIT)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Mix", "BSD and MIT", "`mix.cpp`"))
		head = self.repo.commit()
		self.assertEqual(self.reasons(self.entry(self.scan(head), "mix.cpp")), {"ambiguous-licence"})

	def test_copyleft_text_is_unresolved_even_when_credited(self):
		self.repo.write("g.cpp", GNU)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("G", "GPL", "`g.cpp`"))
		head = self.repo.commit()
		self.assertEqual(self.reasons(self.entry(self.scan(head), "g.cpp")), {"copyleft-text", "refused-terms-row"})

	def test_spdx_tag_is_read(self):
		self.repo.write("s.cpp", "// SPDX-License-Identifier: GPL-2.0-or-later\n")
		self.repo.write("t.cpp", "// SPDX-License-Identifier: Zlib\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(self.reasons(self.entry(result, "s.cpp")), {"copyleft-text"})
		self.assertEqual(self.reasons(self.entry(result, "t.cpp")), {"notice-missing"})

	def test_bare_gpl_word_is_a_review_flag_not_a_block(self):
		self.repo.write("n.py", "# no GPL code was used here\n")
		head = self.repo.commit()
		entry = self.entry(self.scan(head), "n.py")
		self.assertEqual(entry.status, "no-marker")
		self.assertIn("gpl-word", entry.flags)

	def test_naming_a_licence_is_a_review_flag(self):
		self.repo.write("n.cpp", "// follows a card module (Academic Free License 2.0)\n")
		head = self.repo.commit()
		entry = self.entry(self.scan(head), "n.cpp")
		self.assertEqual(entry.status, "no-marker")
		self.assertIn("names-a-licence", entry.flags)

	def test_row_that_says_to_be_confirmed_blocks_the_files_it_covers(self):
		self.repo.write("card.cpp", "int x;\n")
		self.repo.write("ok.cpp", "int y;\n")
		self.repo.write(
			"THIRD_PARTY_NOTICES.md",
			NOTICES_HEAD + row("Card", "Public domain; licence to be confirmed", "`card.cpp`")
			+ row("Ok", "BSD 2-clause", "`ok.cpp`"),
		)
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(self.reasons(self.entry(result, "card.cpp")), {"licence-unconfirmed"})
		self.assertEqual(self.entry(result, "ok.cpp").status, "third-party-credited")

	def test_afl_row_without_other_doubt_blocks(self):
		self.repo.write("iop.cpp", "int z;\n")
		self.repo.write(
			"THIRD_PARTY_NOTICES.md",
			NOTICES_HEAD + row("sdk", "Academic Free License 2.0", "`iop.cpp`"),
		)
		head = self.repo.commit()
		entry = self.entry(self.scan(head), "iop.cpp")
		self.assertEqual(entry.status, "unresolved")
		self.assertEqual(self.reasons(entry), {"refused-terms-row"})
		self.assertIn("afl-row", entry.flags)

	def test_notices_file_is_not_scanned_for_markers(self):
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + "\n" + BSD + MIT + GNU)
		head = self.repo.commit()
		checked = self.repo.git("rev-parse", "HEAD:THIRD_PARTY_NOTICES.md")
		result = self.scan(head, checked_notices=checked)
		self.assertEqual(self.entry(result, "THIRD_PARTY_NOTICES.md").status, "licence-document")

	def test_unconfirmed_row_in_history_only_blocks_history_methods(self):
		self.repo.write("card.cpp", "v1\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Card", "licence to be confirmed", "`card.cpp`"))
		first = self.repo.commit()
		self.repo.write("card.cpp", "v2\n")
		head = self.repo.commit()
		old = self.entry(self.scan(first, head), "card.cpp", "history")
		self.assertEqual(old.status, "history")
		self.assertEqual(self.reasons(old), {"licence-unconfirmed"})


class PathsAndContent(Case):
	def test_old_patch_in_history_blocks_history_methods_only(self):
		self.repo.write("docs/urban-reign/AE4BEBD3.pnach", "patch\n")
		self.repo.write("docs/urban-reign/README.md", "readme\n")
		self.repo.write("keep.txt", "keep\n")
		first = self.repo.commit()
		self.repo.remove("docs/urban-reign/AE4BEBD3.pnach")
		self.repo.remove("docs/urban-reign/README.md")
		head = self.repo.commit()
		result = self.scan(first, head)
		patch = self.entry(result, "docs/urban-reign/AE4BEBD3.pnach", "history")
		self.assertEqual(self.reasons(patch), {"disallowed-path"})
		self.assertEqual(result.blocking("candidate"), [])
		self.assertEqual(len(result.blocking("history")), 2)

	def test_disallowed_path_in_the_candidate_blocks_every_method(self):
		self.repo.write("x/game.pnach", "patch\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(self.reasons(self.entry(result, "x/game.pnach")), {"disallowed-path"})
		self.assertEqual(len(result.blocking("candidate")), 1)

	def test_custom_deny_pattern(self):
		self.repo.write("secret/a.txt", "a\n")
		head = self.repo.commit()
		result = self.scan(head, deny=[r"^secret/"])
		self.assertEqual(self.reasons(self.entry(result, "secret/a.txt")), {"disallowed-path"})

	def test_hidden_paths_are_flagged_for_review(self):
		self.repo.write(".github/workflows/ci.yml", "on: push\n")
		self.repo.write(".gitignore", "x\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertIn("hidden-path", self.entry(result, ".github/workflows/ci.yml").flags)
		self.assertEqual(self.entry(result, ".github/workflows/ci.yml").status, "no-marker")

	def test_unsafe_path_shapes(self):
		for path in ("a/../b", ".git/config", "a\\b", "/abs", "x/./y", "a//b", "C:/x"):
			self.assertTrue(inv.unsafe_path(path), path)
		for path in ("a/b.txt", ".github/x", "dir/..name"):
			self.assertFalse(inv.unsafe_path(path), path)

	def test_case_colliding_paths_are_unresolved(self):
		self.repo.write("Dir/File.txt", "one\n")
		self.repo.commit()
		other = self.repo.git("hash-object", "-w", "--stdin", input="two\n")
		self.repo.git("update-index", "--add", "--cacheinfo", f"100644,{other},dir/file.txt")
		self.repo.git("commit", "-q", "-m", "case")
		result = self.scan(self.repo.git("rev-parse", "HEAD"))
		self.assertEqual(self.reasons(self.entry(result, "dir/file.txt")), {"case-collision"})
		self.assertEqual(self.reasons(self.entry(result, "Dir/File.txt")), {"case-collision"})

	def test_binary_content_is_unresolved(self):
		self.repo.write("blob.bin", b"MZ\x00\x01\x02")
		head = self.repo.commit()
		self.assertEqual(self.reasons(self.entry(self.scan(head), "blob.bin")), {"binary-content"})

	def test_symlink_and_gitlink_are_unresolved(self):
		target = self.repo.git("hash-object", "-w", "--stdin", input="target")
		self.repo.git("update-index", "--add", "--cacheinfo", f"120000,{target},link")
		self.repo.git("update-index", "--add", "--cacheinfo", "160000," + "1" * 40 + ",sub")
		self.repo.git("commit", "-q", "-m", "special")
		result = self.scan(self.repo.git("rev-parse", "HEAD"))
		link = self.entry(result, "link")
		self.assertEqual(self.reasons(link), {"symlink"})
		self.assertEqual(result.gitlinks, ["sub"])
		self.assertEqual(len(result.blocking("candidate")), 2)

	def test_executable_bit_is_a_review_flag(self):
		blob = self.repo.git("hash-object", "-w", "--stdin", input="echo\n")
		self.repo.git("update-index", "--add", "--cacheinfo", f"100755,{blob},run.sh")
		self.repo.git("commit", "-q", "-m", "x")
		entry = self.entry(self.scan(self.repo.git("rev-parse", "HEAD")), "run.sh")
		self.assertIn("executable", entry.flags)

	def test_game_named_paths_and_serials_are_reported(self):
		self.repo.write("scripts/gt4_core.py", "x = 1\n")
		self.repo.write("scripts/other.py", "# serial SLUS-21672 appears here\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertIn("game-named-path", self.entry(result, "scripts/gt4_core.py").flags)
		self.assertIn("serial-in-content", self.entry(result, "scripts/other.py").flags)
		self.assertEqual(result.game_specific(), ["scripts/gt4_core.py", "scripts/other.py"])

	def test_large_file_is_a_review_flag(self):
		self.repo.write("big.txt", "x" * 2048)
		head = self.repo.commit()
		with unittest.mock.patch.object(inv, "LARGE", 1024):
			self.assertIn("large", self.entry(self.scan(head), "big.txt").flags)

	def test_report_has_no_content_email_or_local_path(self):
		secret_mail = "someone.private@mailbox.example"
		secret_path = "C:\\Users\\privateperson\\work"
		self.repo.write("a.txt", f"contact {secret_mail}\nfrom {secret_path}\n/home/privateperson/x\n")
		head = self.repo.commit(author="Some Author")
		result = self.scan(head)
		entry = self.entry(result, "a.txt")
		self.assertIn("email-text", entry.flags)
		self.assertIn("local-path", entry.flags)
		text = inv.render(result)
		for forbidden in (secret_mail, "privateperson", "mailbox", "Some Author", "example.invalid"):
			self.assertNotIn(forbidden, text)

	def test_report_is_deterministic(self):
		self.repo.write("a.txt", "a\n")
		self.repo.write("b/c.txt", "c\n")
		head = self.repo.commit()
		self.assertEqual(inv.render(self.scan(head)), inv.render(self.scan(head)))

	def test_cr_and_invalid_utf8_content_is_handled(self):
		self.repo.write("w.txt", b"line\r\n\xe2\x82\xac\r\n")
		self.repo.write("bad.txt", b"\xff\xfe text\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(self.entry(result, "w.txt").status, "no-marker")
		self.assertEqual(self.entry(result, "bad.txt").status, "no-marker")


def run_cli(*args):
	out, err = io.StringIO(), io.StringIO()
	with redirect_stdout(out), redirect_stderr(err):
		try:
			code = inv.main(list(args))
		except SystemExit as stop:
			code = stop.code
	return code, out.getvalue(), err.getvalue()


class CommandLine(Case):
	def run_main(self, *args):
		return run_cli(*args)

	def test_clean_repository_exits_zero_and_writes_the_report(self):
		self.repo.write("a.cpp", "int a;\n")
		head = self.repo.commit()
		report = self.tmp / "report.md"
		code, _, _ = self.run_main("--repo", str(self.repo.path), "--base", head, "--candidate", head, "--report", str(report), "--no-notices")
		self.assertEqual(code, 0)
		text = report.read_text(encoding="utf-8")
		self.assertIn("Engine licence inventory", text)
		self.assertNotIn(str(self.tmp), text)

	def test_unresolved_candidate_file_exits_one(self):
		self.repo.write("lib/t.cpp", BSD)
		head = self.repo.commit()
		report = self.tmp / "report.md"
		code, _, _ = self.run_main("--repo", str(self.repo.path), "--base", head, "--candidate", head, "--report", str(report), "--no-notices")
		self.assertEqual(code, 1)
		self.assertTrue(report.exists())

	def test_history_only_problem_exits_zero_unless_history_blocks(self):
		self.repo.write("x/game.pnach", "p\n")
		first = self.repo.commit()
		self.repo.remove("x/game.pnach")
		head = self.repo.commit()
		args = ("--repo", str(self.repo.path), "--base", first, "--candidate", head, "--no-notices")
		code, _, _ = self.run_main(*args, "--report", str(self.tmp / "r1.md"))
		self.assertEqual(code, 0)
		code, _, _ = self.run_main(*args, "--report", str(self.tmp / "r2.md"), "--history-blocks")
		self.assertEqual(code, 1)

	def test_bad_revision_is_a_usage_error(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		code, _, err = self.run_main("--repo", str(self.repo.path), "--base", "nosuchrev", "--candidate", head,
			"--report", str(self.tmp / "r.md"))
		self.assertEqual(code, 2)
		self.assertIn("nosuchrev", err)

	def test_missing_repository_is_a_usage_error(self):
		code, _, _ = self.run_main("--repo", str(self.tmp / "nope"), "--base", "a", "--candidate", "b",
			"--report", str(self.tmp / "r.md"))
		self.assertEqual(code, 2)

	def test_existing_report_is_not_overwritten(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		report = self.tmp / "r.md"
		report.write_text("keep", encoding="utf-8")
		code, _, _ = self.run_main("--repo", str(self.repo.path), "--base", head, "--candidate", head, "--report", str(report))
		self.assertEqual(code, 2)
		self.assertEqual(report.read_text(encoding="utf-8"), "keep")


def with_row(*rows):
	return NOTICES_HEAD + "".join(rows)


class PlumbingMixin:
	def add_plumbing(self, mode, path, content):
		blob = self.repo.git("hash-object", "-w", "--stdin", input=content)
		self.repo.git("-c", "core.protectNTFS=false", "update-index", "--add", "--cacheinfo", f"{mode},{blob},{path}")
		return blob


class HistoryReasons(PlumbingMixin, Case):
	"""Finding 1: a blob in the tree is also checked against every old path and mode."""

	def test_renamed_denied_file_is_blocking_for_history(self):
		self.repo.write("x/game.pnach", "same content\n")
		first = self.repo.commit()
		self.repo.git("mv", "x/game.pnach", "x/game.txt")
		head = self.repo.commit()
		result = self.scan(first, head)
		entry = self.entry(result, "x/game.txt")
		self.assertEqual(entry.status, "no-marker")
		self.assertEqual(result.blocking("candidate"), [])
		self.assertEqual([e.blob for e in result.blocking("history")], [entry.blob])
		self.assertEqual({r for r, _ in entry.history_unresolved}, {"disallowed-path"})

	def test_old_unsafe_path_of_a_current_blob_is_blocking_for_history(self):
		self.add_plumbing("100644", "old\\name.txt", "data\n")
		self.repo.git("commit", "-q", "-m", "one")
		first = self.repo.git("rev-parse", "HEAD")
		self.repo.git("-c", "core.protectNTFS=false", "update-index", "-z", "--index-info",
			input="0 " + "0" * 40 + "\told\\name.txt\0")
		self.add_plumbing("100644", "new.txt", "data\n")
		self.repo.git("commit", "-q", "-m", "two")
		result = self.scan(first, self.repo.git("rev-parse", "HEAD"))
		self.assertEqual(result.blocking("candidate"), [])
		self.assertEqual(len(result.blocking("history")), 1)

	def test_old_symlink_mode_of_a_current_blob_is_blocking_for_history(self):
		self.add_plumbing("120000", "ln", "target")
		self.repo.git("commit", "-q", "-m", "one")
		first = self.repo.git("rev-parse", "HEAD")
		self.repo.git("rm", "-q", "--cached", "ln")
		self.add_plumbing("100644", "plain.txt", "target")
		self.repo.git("commit", "-q", "-m", "two")
		result = self.scan(first, self.repo.git("rev-parse", "HEAD"))
		self.assertEqual(result.blocking("candidate"), [])
		self.assertEqual(len(result.blocking("history")), 1)

	def test_report_lists_the_history_reason_of_a_current_blob(self):
		self.repo.write("x/game.pnach", "same content\n")
		first = self.repo.commit()
		self.repo.git("mv", "x/game.pnach", "x/game.txt")
		head = self.repo.commit()
		text = inv.render(self.scan(first, head))
		section = text.split("## Blocking items that exist only in history")[1].split("## Review flags")[0]
		self.assertIn("disallowed-path", section)
		self.assertIn("x/game.pnach", section)


class HistoricalSubmodules(PlumbingMixin, Case):
	"""Finding 2."""

	def test_added_then_removed_submodule_is_blocking_for_history(self):
		self.repo.write("keep.txt", "k\n")
		self.repo.commit()
		self.repo.git("update-index", "--add", "--cacheinfo", "160000," + "2" * 40 + ",vendor/sub")
		self.repo.git("commit", "-q", "-m", "sub")
		first = self.repo.git("rev-parse", "HEAD")
		self.repo.git("rm", "-q", "--cached", "vendor/sub")
		self.repo.git("commit", "-q", "-m", "gone")
		result = self.scan(first, self.repo.git("rev-parse", "HEAD"))
		self.assertEqual(result.blocking("candidate"), [])
		items = result.blocking("history")
		self.assertEqual(len(items), 1)
		self.assertEqual({r for r, _ in items[0].unresolved}, {"gitlink"})
		self.assertEqual(result.history_gitlinks, ["vendor/sub"])
		self.assertIn("Submodule entries in history: 1", inv.render(result))

	def test_historical_submodule_gets_the_path_checks(self):
		self.repo.git("update-index", "--add", "--cacheinfo", "160000," + "3" * 40 + ",docs/urban-reign/sub")
		self.repo.git("commit", "-q", "-m", "sub")
		first = self.repo.git("rev-parse", "HEAD")
		self.repo.git("rm", "-q", "--cached", "docs/urban-reign/sub")
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		result = self.scan(first, head)
		reasons = {r for r, _ in result.blocking("history")[0].unresolved}
		self.assertEqual(reasons, {"gitlink", "disallowed-path"})

	def test_submodule_still_in_the_tree_is_not_listed_twice(self):
		self.repo.git("update-index", "--add", "--cacheinfo", "160000," + "4" * 40 + ",sub")
		self.repo.git("commit", "-q", "-m", "sub")
		result = self.scan(self.repo.git("rev-parse", "HEAD"))
		self.assertEqual(len(result.blocking("candidate")), 1)
		self.assertEqual(result.blocking("history"), [])


class ExemptionByName(Case):
	"""Finding 3."""

	def test_source_file_named_like_a_licence_is_not_a_document(self):
		self.repo.write("src/license.c", BSD)
		self.repo.write("src/notice.py", GNU)
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(self.reasons(self.entry(result, "src/license.c")), {"notice-missing"})
		self.assertEqual(self.reasons(self.entry(result, "src/notice.py")), {"copyleft-text"})

	def test_known_document_names_stay_documents(self):
		for name in ("LICENSE", "license.txt", "COPYING", "NOTICE.md", "authors.rst", "sub/LICENSE"):
			self.repo.write(name, "MIT License\n\n" + MIT + f"unique {name}\n")
		head = self.repo.commit()
		for e in self.scan(head).entries:
			self.assertEqual(e.status, "licence-document", e.paths)

	def test_copyleft_text_in_a_licence_file_blocks(self):
		self.repo.write("COPYING", GNU)
		head = self.repo.commit()
		self.assertEqual(self.reasons(self.entry(self.scan(head), "COPYING")), {"copyleft-text"})

	def test_reviewed_notices_file_is_the_only_copyleft_exception(self):
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + "\n" + GNU)
		self.repo.write("docs/THIRD_PARTY_NOTICES.md", NOTICES_HEAD + "\n" + GNU + "other\n")
		head = self.repo.commit()
		checked = self.repo.git("rev-parse", "HEAD:THIRD_PARTY_NOTICES.md")
		result = inv.scan(self.repo.path, head, head, notices="THIRD_PARTY_NOTICES.md", checked_notices=checked)
		self.assertEqual(self.entry(result, "THIRD_PARTY_NOTICES.md").status, "licence-document")
		self.assertEqual(self.reasons(self.entry(result, "docs/THIRD_PARTY_NOTICES.md")), {"copyleft-text"})

	def test_privacy_and_serial_checks_run_on_documents(self):
		self.repo.write("LICENSE", "contact a.b@mailbox.example\nC:\\Users\\someone\\x\nSLUS-21672\n")
		head = self.repo.commit()
		entry = self.entry(self.scan(head), "LICENSE")
		self.assertTrue({"email-text", "local-path", "serial-in-content"} <= entry.flags)

	def test_binary_document_is_still_unresolved(self):
		self.repo.write("LICENSE", b"MIT\x00License")
		head = self.repo.commit()
		self.assertEqual(self.reasons(self.entry(self.scan(head), "LICENSE")), {"binary-content"})

	def test_nul_byte_after_the_first_8000_bytes_is_binary(self):
		self.repo.write("late.bin", b"a" * 9000 + b"\x00tail")
		head = self.repo.commit()
		self.assertEqual(self.reasons(self.entry(self.scan(head), "late.bin")), {"binary-content"})


class LicenceParsing(Case):
	"""Finding 4."""

	def spdx(self, expression, tail=""):
		self.repo.write("f.cpp", f"// SPDX-License-Identifier: {expression}{tail}\n")
		head = self.repo.commit()
		return self.entry(self.scan(head), "f.cpp")

	def test_copyleft_anywhere_in_the_expression_blocks(self):
		for n, expression in enumerate((
			"MIT AND GPL-2.0-only", "(MIT OR GPL-3.0-only)", "MIT OR (Apache-2.0 AND LGPL-2.1-or-later)",
			"GPL-2.0-only WITH Classpath-exception-2.0", "AGPL-3.0-only", "mit and gpl-2.0-only",
		)):
			self.repo.write(f"f{n}.cpp", f"// SPDX-License-Identifier: {expression}\n")
		head = self.repo.commit()
		for e in self.scan(head).entries:
			self.assertEqual(self.reasons(e), {"copyleft-text"}, e.paths)

	def test_expression_that_cannot_be_parsed_blocks(self):
		expressions = ("MIT WITH", "(MIT", "MIT AND", "@@bad", "MIT GPL-2.0-only", "()", "")
		for n, expression in enumerate(expressions):
			self.repo.write(f"f{n}.cpp", f"// SPDX-License-Identifier: {expression}\n")
		result = self.scan(self.repo.commit())
		for n, expression in enumerate(expressions):
			expected = {"unparseable-licence"} | ({"copyleft-text"} if "GPL" in expression else set())
			self.assertEqual(self.reasons(self.entry(result, f"f{n}.cpp")), expected, expression)

	def test_comment_terminators_are_not_part_of_the_expression(self):
		self.assertEqual(self.reasons(self.spdx("Zlib", " */")), {"notice-missing"})

	def test_two_permissive_choices_are_ambiguous(self):
		self.assertEqual(self.reasons(self.spdx("MIT OR Apache-2.0")), {"ambiguous-licence"})

	def test_prose_that_wraps_over_comment_lines_is_found(self):
		self.repo.write("a.cpp", "/*\n * This program is licensed under the GNU General\n * Public License, version 2.\n */\n")
		self.repo.write("b.cpp", "# Redistribution and use in source and\n#   binary forms, with or without\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(self.reasons(self.entry(result, "a.cpp")), {"copyleft-text"})
		self.assertEqual(self.reasons(self.entry(result, "b.cpp")), {"notice-missing"})


class NoticesAreRequired(Case):
	"""Finding 5."""

	def test_missing_notices_file_is_an_input_error(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		with self.assertRaises(inv.InputError):
			inv.scan(self.repo.path, head, head)

	def test_notices_path_that_is_not_a_file_is_an_input_error(self):
		self.repo.write("THIRD_PARTY_NOTICES.md/inner.txt", "x\n")
		head = self.repo.commit()
		with self.assertRaises(inv.InputError):
			inv.scan(self.repo.path, head, head)

	def test_explicit_option_allows_a_repository_without_notices(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		self.assertEqual(inv.scan(self.repo.path, head, head, notices=None).blocking("candidate"), [])

	def test_command_line_exit_two_without_notices_and_zero_with_the_option(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		args = ("--repo", str(self.repo.path), "--base", head, "--candidate", head)
		code, _, err = run_cli(*args, "--report", str(self.tmp / "a.md"))
		self.assertEqual(code, 2)
		self.assertIn("notices", err)
		code, _, _ = run_cli(*args, "--report", str(self.tmp / "b.md"), "--no-notices")
		self.assertEqual(code, 0)

	def test_unconfirmed_row_that_matches_no_path_blocks(self):
		self.repo.write("a.cpp", "x\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", with_row(row("Ghost", "licence to be confirmed", "`gone/file.cpp`")))
		head = self.repo.commit()
		result = self.scan(head)
		items = result.blocking("candidate")
		self.assertEqual(len(items), 1)
		self.assertEqual({r for r, _ in items[0].unresolved}, {"licence-unconfirmed-row"})
		text = inv.render(result)
		self.assertIn("notices line 5", text)
		self.assertNotIn("Ghost", text)

	def test_unconfirmed_row_that_covers_only_deleted_files_blocks(self):
		self.repo.write("old.cpp", "x\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", with_row(row("Old", "licence to be confirmed", "`old.cpp`")))
		first = self.repo.commit()
		self.repo.remove("old.cpp")
		head = self.repo.commit()
		self.assertEqual(len(self.scan(first, head).blocking("candidate")), 1)


class PrivateDataInOutput(Case):
	"""Finding 6."""

	LEAKS = ("someone.private", "mailbox", "privateperson")

	def build(self):
		self.repo.write("contact/someone.private@mailbox.example.txt", "one\n")
		self.repo.write("data/home/privateperson/notes.txt", "two\n")
		self.repo.write("gone/Users/privateperson/old@mailbox.example.txt", "three\n")
		first = self.repo.commit()
		self.repo.remove("gone/Users/privateperson/old@mailbox.example.txt")
		return first, self.repo.commit()

	def test_paths_are_redacted_in_the_report_and_flagged(self):
		first, head = self.build()
		result = self.scan(first, head)
		text = inv.render(result)
		for leak in self.LEAKS:
			self.assertNotIn(leak, text)
		for e in result.entries:
			self.assertIn("redacted-path", e.flags)
		self.assertGreaterEqual(len(text.split("redacted-path")) - 1, 3)

	def test_screen_and_error_output_hold_no_private_data(self):
		first, head = self.build()
		report = self.tmp / "r.md"
		code, out, err = run_cli("--repo", str(self.repo.path), "--base", first, "--candidate", head,
			"--report", str(report), "--no-notices")
		for leak in self.LEAKS:
			self.assertNotIn(leak, out + err + report.read_text(encoding="utf-8"))
		code, out, err = run_cli("--repo", str(self.repo.path), "--base", "nosuch@mailbox.example", "--candidate", head,
			"--report", str(self.tmp / "r2.md"), "--no-notices")
		self.assertEqual(code, 2)
		self.assertNotIn("mailbox", out + err)

	def test_blocking_row_for_a_private_path_is_identified_by_blob(self):
		self.repo.write("data/home/privateperson/game.pnach", "patch\n")
		head = self.repo.commit()
		result = self.scan(head)
		text = inv.render(result)
		self.assertNotIn("privateperson", text)
		self.assertIn(self.entry(result, "data/home/privateperson/game.pnach").blob[:12], text)


class CommandLineErrors(Case):
	def test_invalid_pattern_and_unwritable_report_are_usage_errors(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		base = ("--repo", str(self.repo.path), "--base", head, "--candidate", head, "--no-notices")
		code, _, _ = run_cli(*base, "--report", str(self.tmp / "a.md"), "--deny", "(")
		self.assertEqual(code, 2)
		code, _, _ = run_cli(*base, "--report", str(self.tmp / "missing-dir" / "a.md"))
		self.assertEqual(code, 2)


class NothingPrivateIsWritten(PlumbingMixin, Case):
	"""Finding 7: each value is cleaned on its own, before it is joined, cut, printed or stored."""

	def report_of(self, head):
		return inv.render(self.scan(head))

	def test_user_directories_and_addresses_of_any_shape(self):
		for n, path in enumerate((
			"data/home/zebra quagga/a.txt", "x/Users/zebra quagga/b.txt", "x/USERS/zebra.quagga/c.txt",
			"mail/privé@mailbox.example", "mail/zebra@mailbox", "mail/zebra%40mailbox.example",
			"x/Documents and Settings/zebra quagga/d.txt", "mail/zebra＠mailbox.example",
		)):
			self.add_plumbing("100644", path, f"content {n}\n")
		self.repo.git("commit", "-q", "-m", "c")
		text = self.report_of(self.repo.git("rev-parse", "HEAD"))
		for leak in ("zeb", "quagga", "mailbox"):
			self.assertNotIn(leak, text.lower())

	def test_several_paths_of_one_blob_are_cleaned_one_by_one(self):
		for path in ("a/home", "b/private person/x.txt", "c/Users/private person"):
			self.add_plumbing("100644", path, "same\n")
		self.repo.git("commit", "-q", "-m", "c")
		text = self.report_of(self.repo.git("rev-parse", "HEAD"))
		self.assertIn("b/private person/x.txt", text, "an ordinary directory is not a user directory")
		self.assertNotIn("Users/private", text)

	def test_a_notices_row_is_named_by_its_line_and_not_by_its_text(self):
		self.repo.write("card.cpp", "int x;\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Private Person", "licence to be confirmed", "`card.cpp`"))
		text = self.report_of(self.repo.commit())
		self.assertNotIn("Private Person", text)
		self.assertIn("notices line 5", text)

	def test_an_spdx_identifier_is_not_copied(self):
		self.repo.write("a.cpp", "// SPDX-License-Identifier: LicenseRef-Private-Person\n")
		text = self.report_of(self.repo.commit())
		self.assertIn("notice-missing", text)
		self.assertNotIn("private-person", text.lower())

	def test_characters_that_are_markup_only_in_some_places_are_shown_as_codes(self):
		u, t, d = (chr(92) + "u{%x}" % ord(c) for c in "_~.")
		for path, shown in (
			("a/__init__.py", f"a/{u}{u}init{u}{u}.py"), ("_x_", f"{u}x{u}"), ("~~x~~", f"{t}{t}x{t}{t}"),
			("www.example.invalid", f"www{d}example.invalid"), ("a/WWW.x", f"a/WWW{d}x"),
			("snake_case_2.py", "snake_case_2.py"), ("a.b/c-d+e=f", "a.b/c-d+e=f"),
		):
			self.assertEqual(inv.clean(path), shown)

	def test_a_path_cannot_add_markup_to_the_report(self):
		for n, path in enumerate(("a`b.txt", "<img src=x>.txt", "[t](u).txt", "a\u202eb.txt", "a, b.txt")):
			self.add_plumbing("100644", path, f"{n}\n")
		self.repo.git("commit", "-q", "-m", "c")
		text = self.report_of(self.repo.git("rev-parse", "HEAD"))
		for bad in ("a`b", "<img", "[t]", "\u202e", "a, b"):
			self.assertNotIn(bad, text)

	def test_no_error_repeats_an_argument_or_the_output_of_git(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		base = ["--repo", str(self.repo.path), "--base", head, "--candidate", head, "--report", str(self.tmp / "r.md")]
		for extra in (
			["--no-notices", "--deny", "(private person"], ["--private-person"], ["--notices", "home/private person/n.md"],
		):
			code, out, err = run_cli(*base, *extra)
			self.assertEqual(code, 2, extra)
			self.assertNotIn("private", (out + err).lower(), extra)
		gone = self.tmp / "private person"
		(gone / ".git" / "objects").mkdir(parents=True)
		code, out, err = run_cli("--repo", str(gone), "--base", head, "--candidate", head,
			"--report", str(self.tmp / "r.md"), "--no-notices")
		self.assertEqual(code, 2)
		self.assertNotIn("private", (out + err).lower())

	def test_an_unexpected_error_is_an_error_without_details(self):
		original = inv.scan
		self.addCleanup(setattr, inv, "scan", original)

		def broken(*args, **kw):
			raise ValueError("private person")

		inv.scan = broken
		code, out, err = run_cli("--repo", str(self.repo.path), "--base", "a" * 40, "--candidate", "a" * 40,
			"--report", str(self.tmp / "r.md"), "--no-notices")
		self.assertEqual(code, 2)
		self.assertNotIn("private", out + err)


class TheRepositoryChoosesNothing(PlumbingMixin, Case):
	"""Finding 8: no setting, file or program of the scanned repository or the caller counts."""

	def two_commits(self):
		self.repo.write("x/game.pnach", "patch\n")
		first = self.repo.commit()
		self.repo.remove("x/game.pnach")
		self.repo.write("keep.txt", "keep\n")
		return first, self.repo.commit()

	def test_submodule_settings_do_not_hide_a_submodule(self):
		self.repo.write("a.txt", "a\n")
		self.repo.git("update-index", "--add", "--cacheinfo", "160000," + "2" * 40 + ",vendor/sub")
		self.repo.git("commit", "-q", "-m", "sub")
		first = self.repo.git("rev-parse", "HEAD")
		self.repo.git("rm", "-q", "--cached", "vendor/sub")
		self.repo.git("commit", "-q", "-m", "gone")
		self.repo.git("config", "diff.ignoreSubmodules", "all")
		result = self.scan(first, self.repo.git("rev-parse", "HEAD"))
		self.assertEqual(result.history_gitlinks, ["vendor/sub"])

	def test_no_program_of_the_repository_runs(self):
		marker = self.tmp / "ran"
		program = self.tmp / "program.sh"
		program.write_text(f"#!/bin/sh\necho ran > '{marker.as_posix()}'\n", encoding="utf-8", newline="\n")
		program.chmod(0o755)
		self.repo.write("a.txt", "a\n")
		self.repo.commit()
		raw = self.repo.git("cat-file", "commit", "HEAD") + "\n"
		head, _, message = raw.partition("\n\n")
		signed = head + "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n x\n -----END PGP SIGNATURE-----\n\n" + message
		sha = self.repo.git("hash-object", "-w", "-t", "commit", "--stdin",
			input=signed.encode("utf-8"), text=False).decode().strip()
		for key, value in (
			("log.showSignature", "true"), ("gpg.program", program.as_posix()), ("core.fsmonitor", program.as_posix()),
			("diff.external", program.as_posix()), ("core.pager", program.as_posix()),
			("core.sshCommand", program.as_posix()), ("core.hooksPath", self.tmp.as_posix()),
		):
			self.repo.git("config", key, value)
		self.scan(sha)
		self.assertFalse(marker.exists(), "a program that the repository chose was started")

	def test_a_replacement_object_is_not_used(self):
		self.repo.write("a.cpp", GNU)
		head = self.repo.commit()
		harmless = self.repo.git("hash-object", "-w", "--stdin", input="int a;\n")
		self.repo.git("replace", self.repo.git("rev-parse", "HEAD:a.cpp"), harmless)
		self.assertEqual(self.reasons(self.entry(self.scan(head), "a.cpp")), {"copyleft-text"})

	def test_a_shallow_file_and_grafts_do_not_cut_the_history(self):
		for name in ("shallow", "info/grafts"):
			first, head = self.two_commits()
			target = self.repo.path / ".git" / name
			target.parent.mkdir(exist_ok=True)
			target.write_text(head + "\n", encoding="ascii", newline="\n")
			result = inv.scan(self.repo.path, head, head, notices=None)
			self.assertIn("x/game.pnach", {p for e in result.entries for p in e.paths}, name)
			target.unlink()

	def test_an_incomplete_history_is_an_error(self):
		first, head = self.two_commits()
		(self.repo.path / ".git" / "objects" / first[:2] / first[2:]).chmod(0o644)
		(self.repo.path / ".git" / "objects" / first[:2] / first[2:]).unlink()
		with self.assertRaises(inv.InputError):
			inv.scan(self.repo.path, head, head, notices=None)

	def test_an_object_whose_content_does_not_match_its_id_is_an_error(self):
		self.repo.write("a.cpp", GNU)
		self.repo.write("b.cpp", "int b;\n")
		head = self.repo.commit()
		objects = self.repo.path / ".git" / "objects"
		bad, good = (self.repo.git("rev-parse", "HEAD:" + name) for name in ("a.cpp", "b.cpp"))
		target = objects / bad[:2] / bad[2:]
		target.chmod(0o644)
		target.write_bytes((objects / good[:2] / good[2:]).read_bytes())
		with self.assertRaises(inv.InputError):
			inv.scan(self.repo.path, head, head, notices=None)

	def test_the_environment_of_the_caller_does_not_choose_the_repository(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		other = helpers.Repo(self.tmp)
		other.write("b.txt", "b\n")
		other.commit()
		git_dir = str(other.path / ".git")
		with unittest.mock.patch.dict(os.environ, {
			"GIT_DIR": git_dir, "GIT_OBJECT_DIRECTORY": git_dir + "/objects",
			"GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "diff.ignoreSubmodules", "GIT_CONFIG_VALUE_0": "all",
		}):
			result = inv.scan(self.repo.path, head, head, notices=None)
		self.assertEqual({p for e in result.entries for p in e.paths}, {"a.txt"})

	def test_objects_from_another_place_are_refused(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		info = self.repo.path / ".git" / "objects" / "info"
		info.mkdir(exist_ok=True)
		for name in ("alternates", "http-alternates"):
			(info / name).write_text("/elsewhere\n", encoding="ascii")
			with self.assertRaises(inv.InputError):
				inv.scan(self.repo.path, head, head, notices=None)
			(info / name).unlink()

	def test_a_git_file_that_points_elsewhere_is_refused(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		pointer = self.tmp / "pointer"
		pointer.mkdir()
		(pointer / ".git").write_text(f"gitdir: {self.repo.path.as_posix()}/.git\n", encoding="utf-8")
		with self.assertRaises(inv.InputError):
			inv.scan(pointer, head, head, notices=None)

	def test_a_linked_directory_of_objects_is_refused(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		objects = self.repo.path / ".git" / "objects"
		moved = self.tmp / "moved"
		objects.rename(moved)
		self.assertTrue(helpers.link_directory(moved, objects))
		try:
			with self.assertRaises(inv.InputError):
				inv.scan(self.repo.path, head, head, notices=None)
		finally:
			helpers.unlink_directory(objects)
		self.assertTrue(moved.is_dir(), "only the link was removed")

	def test_git_is_never_taken_from_the_repository_or_a_relative_directory(self):
		name = "git.exe" if os.name == "nt" else "git"
		fake = self.repo.path / name
		fake.write_bytes(b"not a program")
		fake.chmod(0o755)
		previous = os.getcwd()
		os.chdir(self.repo.path)
		self.addCleanup(os.chdir, previous)
		path = os.pathsep.join([".", "", str(self.repo.path), os.environ["PATH"]])
		with unittest.mock.patch.dict(os.environ, {"PATH": path}):
			found = inv.find_git(self.repo.path)
		self.assertTrue(found.is_absolute())
		self.assertFalse(found.resolve().is_relative_to(self.repo.path.resolve()))

	def test_the_report_is_never_written_into_the_repository(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		for target in (self.repo.path / "r.md", self.repo.path / ".git" / "r.md"):
			code, _, _ = run_cli("--repo", str(self.repo.path), "--base", head, "--candidate", head,
				"--report", str(target), "--no-notices")
			self.assertEqual(code, 2)
			self.assertFalse(target.exists())


class CheckedNotices(Case):
	"""Finding 9: the exception is for one blob that a person checked."""

	def test_without_a_check_the_notices_file_blocks(self):
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + "\n" + GNU)
		head = self.repo.commit()
		self.assertEqual(self.reasons(self.entry(self.scan(head), "THIRD_PARTY_NOTICES.md")), {"copyleft-text"})

	def test_the_check_does_not_cover_later_content_or_another_file(self):
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + "\n" + GNU)
		first = self.repo.commit()
		checked = self.repo.git("rev-parse", "HEAD:THIRD_PARTY_NOTICES.md")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + "\n" + GNU + "changed\n")
		self.repo.write("src/copy.md", NOTICES_HEAD + "\n" + GNU)
		head = self.repo.commit()
		result = self.scan(first, head, checked_notices=checked)
		changed = [e for e in result.entries if "THIRD_PARTY_NOTICES.md" in e.tree_paths]
		self.assertEqual([self.reasons(e) for e in changed], [{"copyleft-text"}])
		copy = self.entry(result, "src/copy.md")
		self.assertEqual(copy.blob, checked)
		self.assertIn("copyleft-text", self.reasons(copy), "the checked content under another path")
		self.assertIn(checked, inv.render(result))

	def test_the_check_needs_a_full_id(self):
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + "\n" + GNU)
		head = self.repo.commit()
		checked = self.repo.git("rev-parse", "HEAD:THIRD_PARTY_NOTICES.md")
		with self.assertRaises(inv.InputError):
			self.scan(head, checked_notices=checked[:12])


class EveryPathIsChecked(PlumbingMixin, Case):
	"""Finding 10: one path never hides a problem on another path of the same content."""

	def test_a_credited_path_does_not_hide_an_uncredited_copy(self):
		self.repo.write("lib/t.cpp", BSD)
		self.repo.write("src/copy.cpp", BSD)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Lib", "BSD 2-clause", "`lib/t.cpp`"))
		entry = self.entry(self.scan(self.repo.commit()), "src/copy.cpp")
		self.assertEqual(entry.status, "unresolved")
		self.assertEqual(self.reasons(entry), {"notice-missing"})

	def test_a_licence_document_does_not_hide_a_source_file(self):
		self.repo.write("LICENSE", BSD)
		self.repo.write("src/copy.cpp", BSD)
		self.assertEqual(self.reasons(self.entry(self.scan(self.repo.commit()), "src/copy.cpp")), {"notice-missing"})

	def test_an_old_uncredited_path_blocks_the_history(self):
		self.repo.write("src/old.cpp", BSD)
		first = self.repo.commit()
		self.repo.remove("src/old.cpp")
		self.repo.write("lib/t.cpp", BSD)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Lib", "BSD 2-clause", "`lib/t.cpp`"))
		result = self.scan(first, self.repo.commit())
		entry = self.entry(result, "lib/t.cpp")
		self.assertEqual((entry.status, entry.unresolved), ("third-party-credited", []))
		self.assertEqual({r for r, _ in entry.history_unresolved}, {"notice-missing"})

	def test_an_old_path_under_an_unconfirmed_row_blocks_the_history(self):
		self.repo.write("card/old.cpp", "int x;\n")
		first = self.repo.commit()
		self.repo.remove("card/old.cpp")
		self.repo.write("new.cpp", "int x;\n")
		self.repo.write("card/other.cpp", "int y;\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Card", "licence to be confirmed", "`card/`"))
		entry = self.entry(self.scan(first, self.repo.commit()), "new.cpp")
		self.assertEqual(entry.unresolved, [])
		self.assertEqual({r for r, _ in entry.history_unresolved}, {"licence-unconfirmed"})

	def test_directories_that_differ_only_by_case_or_unicode_form_collide(self):
		for n, path in enumerate(("Dir/a.txt", "dir/b.txt", "café.txt", "café.txt")):
			self.add_plumbing("100644", path, f"{n}\n")
		self.repo.git("commit", "-q", "-m", "c")
		for e in self.scan(self.repo.git("rev-parse", "HEAD")).entries:
			self.assertEqual(self.reasons(e), {"case-collision"}, e.paths)

	def test_an_old_collision_blocks_the_history(self):
		self.add_plumbing("100644", "A.txt", "one\n")
		self.add_plumbing("100644", "a.txt", "two\n")
		self.repo.git("commit", "-q", "-m", "one")
		first = self.repo.git("rev-parse", "HEAD")
		self.repo.git("rm", "-q", "--cached", "A.txt")
		self.repo.git("commit", "-q", "-m", "two")
		result = self.scan(first, self.repo.git("rev-parse", "HEAD"))
		self.assertEqual(result.blocking("candidate"), [])
		self.assertEqual(len(result.blocking("history")), 2)

	def test_more_unsafe_path_shapes(self):
		for path in (".GIT/config", "a/git~1/x", "a/b ", "a/b./c", "a/con.txt", "a/b:c", "a/b\nc", "a/b\udcff"):
			self.assertTrue(inv.unsafe_path(path), repr(path))


class WhatHidesALicence(Case):
	def test_a_row_credits_only_the_licence_it_names(self):
		self.repo.write("lib/t.cpp", MIT)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Lib", "BSD 2-clause", "`lib/`"))
		self.assertEqual(self.reasons(self.entry(self.scan(self.repo.commit()), "lib/t.cpp")), {"notice-missing"})

	def test_a_row_with_terms_that_the_rules_refuse_blocks(self):
		rows = ""
		terms = ("Academic Free License 2.0", "AFL-2.1", "GPL-2.0-only", "LGPLv3", "free for non-commercial use", "no licence")
		for n, text in enumerate(terms):
			self.repo.write(f"f{n}.cpp", f"int z{n};\n")
			rows += row(f"c{n}", text, f"`f{n}.cpp`")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + rows)
		result = self.scan(self.repo.commit())
		for n, text in enumerate(terms):
			self.assertEqual(self.reasons(self.entry(result, f"f{n}.cpp")), {"refused-terms-row"}, text)

	def test_a_missing_licence_file_is_not_a_statement_about_the_terms(self):
		self.repo.write("card.cpp", "int x;\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row(
			"Card", "Public domain in the headers. The repository has no licence file. Licence to be confirmed", "`card.cpp`"))
		result = self.scan(self.repo.commit())
		self.assertEqual(self.reasons(self.entry(result, "card.cpp")), {"licence-unconfirmed"})

	def test_the_report_counts_refused_rows_only_when_they_name_paths(self):
		self.repo.write("a.cpp", "int x;\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD
			+ row("Sdk", "Academic Free License 2.0", "`a.cpp`") + row("A download", "GPL 2.0", "not in the tree"))
		self.assertIn("1 that name paths have terms", inv.render(self.scan(self.repo.commit())))

	def test_a_row_that_does_not_know_the_origin_is_unconfirmed(self):
		rows = ""
		texts = ("whether code was copied is not recorded", "origin unknown", "the licence is unclear", "not confirmed yet")
		for n, text in enumerate(texts):
			self.repo.write(f"f{n}.cpp", f"int z{n};\n")
			rows += row(f"c{n}", "BSD 2-clause, " + text, f"`f{n}.cpp`")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + rows)
		result = self.scan(self.repo.commit())
		for n, text in enumerate(texts):
			self.assertEqual(self.reasons(self.entry(result, f"f{n}.cpp")), {"licence-unconfirmed"}, text)

	def test_short_copyleft_statements_and_other_licences_block(self):
		cases = {
			"// Licensed under the GPLv2 or later\n": "copyleft-text",
			"// released under the terms of the LGPL\n": "copyleft-text",
			"// This file is GPL-3.0-or-later\n": "copyleft-text",
			"// This Source Code Form is subject to the Mozilla Public License\n": "other-terms",
			"// Creative Commons Attribution-ShareAlike\n": "other-terms",
			"// for non-commercial use only\n": "other-terms",
			"// spdx-license-identifier: GPL-2.0\n": "copyleft-text",
			"// This program is under the GNU\u00a0General\u00a0Public License\n": "copyleft-text",
		}
		for n, text in enumerate(cases):
			self.repo.write(f"f{n}.cpp", text + f"int z{n};\n")
		result = self.scan(self.repo.commit())
		for n, (text, reason) in enumerate(cases.items()):
			self.assertEqual(self.reasons(self.entry(result, f"f{n}.cpp")), {reason}, text)

	def test_a_copyright_line_and_a_nested_licence_file_are_review_flags(self):
		self.repo.write("a.cpp", "// Copyright (c) 2009 Someone\n")
		self.repo.write("LICENSE", MIT)
		self.repo.write("vendor/LICENSE", MIT + "other\n")
		result = self.scan(self.repo.commit())
		self.assertIn("copyright-text", self.entry(result, "a.cpp").flags)
		self.assertIn("nested-licence-file", self.entry(result, "vendor/LICENSE").flags)
		self.assertNotIn("nested-licence-file", self.entry(result, "LICENSE").flags)

	def test_the_boot_file_form_of_a_serial_is_found(self):
		self.repo.write("a.cpp", "// SLUS_216.72\n")
		self.assertIn("serial-in-content", self.entry(self.scan(self.repo.commit()), "a.cpp").flags)

	def test_long_lines_do_not_stop_the_scan(self):
		self.repo.write("a.txt", b" " * 400_000 + b"x\n")
		self.repo.write("b.txt", b"a" * 400_000 + b"\n")
		head = self.repo.commit()
		started = time.monotonic()
		self.scan(head)
		self.assertLess(time.monotonic() - started, 20)


class WhatTheReportSays(PlumbingMixin, Case):
	def test_no_marker_is_not_called_project_code(self):
		self.repo.write("a.cpp", "int a;\n")
		result = self.scan(self.repo.commit())
		self.assertEqual(self.entry(result, "a.cpp").status, "no-marker")
		text = inv.render(result)
		self.assertIn("It does not show where the content comes from", text)
		self.assertNotRegex(text, r"(?i)\b(clean|approved|safe to import)\b")

	def test_content_that_cannot_be_read_makes_the_scope_incomplete(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		self.assertIn("Scope: complete", inv.render(self.scan(head)))
		self.repo.git("update-index", "--add", "--cacheinfo", "160000," + "2" * 40 + ",sub")
		self.repo.git("commit", "-q", "-m", "sub")
		first = self.repo.git("rev-parse", "HEAD")
		self.repo.git("rm", "-q", "--cached", "sub")
		self.repo.git("commit", "-q", "-m", "gone")
		head = self.repo.git("rev-parse", "HEAD")
		self.assertIn("Scope: INCOMPLETE", inv.render(self.scan(first, head)))
		code, _, _ = run_cli("--repo", str(self.repo.path), "--base", first, "--candidate", head,
			"--report", str(self.tmp / "r.md"), "--no-notices")
		self.assertEqual(code, 1, "an incomplete result is never a pass")

	def test_the_report_names_the_tool_the_rules_and_the_relation_of_the_commits(self):
		self.repo.write("a.txt", "a\n")
		first = self.repo.commit()
		self.repo.write("b.txt", "b\n")
		head = self.repo.commit()
		text = inv.render(self.scan(first, head))
		tool = (helpers.TOOL_DIR / "inventory.py").read_bytes().replace(b"\r\n", b"\n")
		self.assertIn(hashlib.sha256(tool).hexdigest(), text)
		self.assertIn("The base is an ancestor of the candidate: yes", text)
		self.assertIn("The base is an ancestor of the candidate: no", inv.render(self.scan(head, first)))

	def test_more_denied_paths_do_not_replace_the_fixed_ones(self):
		self.repo.write("x/game.pnach", "p\n")
		result = self.scan(self.repo.commit(), deny=[r"^other/"])
		self.assertEqual(self.reasons(self.entry(result, "x/game.pnach")), {"disallowed-path"})

	def test_an_unusual_file_mode_blocks(self):
		blob = self.repo.git("hash-object", "-w", "--stdin", input="x\n")
		raw = b"100664 odd.txt\0" + bytes.fromhex(blob)
		tree = self.repo.git("hash-object", "-w", "-t", "tree", "--literally", "--stdin", input=raw, text=False).decode().strip()
		head = self.repo.git("commit-tree", "-m", "c", tree)
		self.assertEqual(self.reasons(self.entry(self.scan(head), "odd.txt")), {"unusual-mode"})

	def test_too_many_paths_stop_the_scan(self):
		blob = self.repo.git("hash-object", "-w", "--stdin", input="x\n")
		kind, sha = b"100644", blob
		for _ in range(30):
			entries = b"".join(kind + b" " + name + b"\0" + bytes.fromhex(sha) for name in (b"a", b"b"))
			sha = self.repo.git("hash-object", "-w", "-t", "tree", "--stdin", input=entries, text=False).decode().strip()
			kind = b"40000"
		head = self.repo.git("commit-tree", "-m", "c", sha)
		original = getattr(inv, "MAX_PATHS", None)
		self.assertIsNotNone(original, "there is no limit")
		self.addCleanup(setattr, inv, "MAX_PATHS", original)
		inv.MAX_PATHS = 1000
		with self.assertRaises(inv.InputError):
			inv.scan(self.repo.path, head, head, notices=None)


class IsolationInDepth(PlumbingMixin, Case):
	"""Findings 7 and 8: each protection has a test that notices when it is gone."""

	def test_the_configuration_of_the_repository_is_not_even_read(self):
		self.repo.write("a.txt", "a\n")
		head = self.repo.commit()
		(self.repo.path / ".git" / "config").write_text("[this is not valid\n", encoding="ascii")
		self.assertEqual(len(inv.scan(self.repo.path, head, head, notices=None).entries), 1)

	def test_the_caller_cannot_add_objects_from_another_place(self):
		other = helpers.Repo(self.tmp)
		other.write("b.txt", "b\n")
		elsewhere = other.commit()
		self.repo.write("a.txt", "a\n")
		self.repo.commit()
		with unittest.mock.patch.dict(os.environ, {
			"GIT_ALTERNATE_OBJECT_DIRECTORIES": str(other.path / ".git" / "objects"),
		}):
			with self.assertRaises(inv.InputError):
				inv.scan(self.repo.path, elsewhere, elsewhere, notices=None)

	def test_a_path_is_cleaned_before_it_is_joined_to_another_one(self):
		for path in ("a.txt", "home/zebra"):
			self.add_plumbing("100644", path, "same\n")
		self.repo.git("commit", "-q", "-m", "c")
		self.assertNotIn("zebra", inv.render(self.scan(self.repo.git("rev-parse", "HEAD"))))


class NoticesTables(Case):
	"""Finding 11: rows are read as GitHub shows them, and anything else stops the run."""

	AFL = "Academic Free License 2.0"

	def scan_notices(self, text, files=("a.cpp",)):
		for n, name in enumerate(files):
			self.repo.write(name, f"int a{n};\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", text)
		return self.scan(self.repo.commit())

	def test_every_form_of_a_row_that_github_shows_is_read(self):
		head = "# Notices\n\n| Component | Licence | Where |\n| --- | :---: | ---: |\n"
		for n, text in enumerate((
			head + f"| sdk | {self.AFL} | `a.cpp` |\n",
			head + f"   | sdk | {self.AFL} | `a.cpp` |   \n",
			head + f"sdk | {self.AFL} | `a.cpp`\n",
			head + f"| a \\| b | {self.AFL} | `a.cpp` |\n",
			head + f"| | {self.AFL} | `a.cpp` |\n",
			head + f"|| {self.AFL} | `a.cpp` |\n",
			f"Where | What | Licence\n---|---|---\n`a.cpp` | x | {self.AFL}\n",
			head.replace("\n", "\r\n") + f"| sdk | {self.AFL} | `a.cpp` |\r\n",
			head + f"| sdk | {self.AFL}\u2028 | `a.cpp` |\n",
			head + f"| sdk\x0c | {self.AFL} | `a.cpp` |\n",
		)):
			result = self.scan_notices(text)
			self.assertEqual(self.reasons(self.entry(result, "a.cpp")), {"refused-terms-row"}, f"{n}: {text!r}")

	def test_the_licence_comes_from_the_column_with_that_header(self):
		self.repo.write("lib/t.cpp", BSD)
		result = self.scan_notices(
			"| Licence | Component | Where |\n| --- | --- | --- |\n| BSD 2-clause | MIT helper | `lib/t.cpp` |\n")
		self.assertEqual(self.entry(result, "lib/t.cpp").status, "third-party-credited")
		self.repo.write("lib/t.cpp", BSD + "// changed\n")
		result = self.scan_notices(
			"| Component | Licence | Where |\n| --- | --- | --- |\n| BSD 2-clause helper | MIT | `lib/t.cpp` |\n")
		changed = [e for e in result.entries if "lib/t.cpp" in e.tree_paths]
		self.assertEqual([self.reasons(e) for e in changed], [{"notice-missing"}])

	def test_refused_terms_are_found_in_any_cell_and_behind_markup(self):
		for text in (
			"| sdk | BSD, see the notes | Academic Free License | `a.cpp` |", "| sdk | **A**FL 2.0 | x | `a.cpp` |",
			"| sdk | Academic&nbsp;Free License | x | `a.cpp` |", "| sdk | &#65;FL-2.0 | x | `a.cpp` |",
			"| sdk | Academic\u200b Free License | x | `a.cpp` |", "| sdk | Academic <b>Free</b> License | x | `a.cpp` |",
			"| sdk | A\\FL-2.0 | x | `a.cpp` |", "| sdk | [Academic Free License](https://example.invalid) | x | `a.cpp` |",
		):
			result = self.scan_notices("| Component | Licence | Notes | Where |\n| --- | --- | --- | --- |\n" + text + "\n")
			self.assertIn("refused-terms-row", self.reasons(self.entry(result, "a.cpp")), text)
			self.assertIn("afl-row", self.entry(result, "a.cpp").flags, text)

	def test_a_table_that_cannot_be_read_stops_the_run(self):
		head = "| Component | Licence | Where |\n| --- | --- | --- |\n"
		good = f"| sdk | {self.AFL} | `a.cpp` |\n"
		for n, text in enumerate((
			head + f"| sdk | {self.AFL} |\n",
			head + f"| sdk | BSD | x | {self.AFL} `a.cpp` |\n",
			head + "| sdk | x | y ||\n",
			"| Component | Licence | Where |\n| --- | --- |\n" + good,
			"| Component | Licence | Where |\n" + good,
			"| Component | Terms | Where |\n| --- | --- | --- |\n" + good,
			"| Licence | Licence | Where |\n| --- | --- | --- |\n" + good,
			head + "    " + good,
			head + "\t" + good,
			"> " + head.replace("\n", "\n> ") + good,
			"- " + good,
			head + good + "text without a blank line before it\n",
			"```\n" + head + good + "```\n",
			"~~~~\n```\n" + head + good + "~~~~\n",
			"<!--\n" + head + good + "-->\n",
			"<div>\n\n" + head + good + "</div>\n",
			"text\n\n" + good,
			head + "| sdk | BSD | `a.cpp |\n",
			head + "| sdk | BSD | \\`a.cpp` |\n",
			head + "> x | y | z\n",
			head + "- x | y | z\n",
			"# T\ntext " + head + good,
			"Licence\n:--\nAFL `a.cpp`\n",
			"```\nnot closed\n",
			"````\n```\n" + head + good,
			"``` a`b\n",
			"text a | b\n",
		)):
			with self.assertRaisesRegex(inv.InputError, "^notices line [0-9]+: ", msg=f"{n}: {text!r}"):
				self.scan_notices(text)

	def test_a_table_that_a_list_can_hide_stops_the_run(self):
		table = "  | Component | Licence | Where |@  | --- | --- | --- |@  | Lib | BSD | `a.cpp` |@"
		for text in (
			"- <!--@@" + table, "- ```@@" + table, "- x@@" + table,
			"- x@@  ```@@```@@" + table.replace("  |", "|"), "```@x@  ```@@" + table.replace("  |", "|"),
		):
			with self.assertRaisesRegex(inv.InputError, "^notices line [0-9]+: ", msg=text):
				self.scan_notices(text.replace("@", chr(10)))

	def test_a_whole_table_in_html_or_after_other_text_stops_the_run(self):
		table = NOTICES_HEAD[NOTICES_HEAD.index("|"):] + row("Lib", "BSD", "`a.cpp`")
		self.assertEqual(self.scan_notices(table).row_entries, [])
		for before, message in (
			("<!--@@", "HTML can hide"), ("   <script>@@", "HTML can hide"), ("text@", "a table cannot be read"),
		):
			with self.assertRaisesRegex(inv.InputError, message):
				self.scan_notices(before.replace("@", chr(10)) + table + chr(10) + "end" + chr(10))

	def test_a_row_with_html_credits_nothing(self):
		for n, (licence, where) in enumerate((
			("MIT <!-- BSD -->", "`t.cpp`"), ("<b title=BSD>MIT</b>", "`t.cpp`"), ("BSD", "<!-- `t.cpp` -->"),
		)):
			self.repo.write("t.cpp", f"{BSD}// {n}")
			self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("Lib", licence, where))
			result = self.scan(self.repo.commit())
			found = [self.reasons(e) for e in result.entries if "t.cpp" in e.tree_paths]
			self.assertEqual(found, [{"notice-missing"}], licence)

	def test_a_denied_folder_is_denied_in_any_case(self):
		self.repo.write("Docs/Urban-Reign/x.txt", "x")
		result = self.scan(self.repo.commit())
		self.assertEqual(self.reasons(result.entries[0]), {"disallowed-path"})

	def test_notices_that_are_not_utf8_or_too_large_stop_the_run(self):
		for data, message in ((b"a \xff\n", "not valid UTF-8"), (b"x" * ((1 << 20) + 1), "larger than the limit")):
			with self.assertRaisesRegex(inv.InputError, message):
				self.scan_notices(data)

	def test_licence_text_in_a_code_block_is_not_a_table(self):
		result = self.scan_notices(NOTICES_HEAD + row("Lib", "BSD 2-clause", "`a.cpp`") + "\n## Text\n\n```tex\n# text\n\n-- --\n```\n")
		self.assertEqual(self.entry(result, "a.cpp").status, "third-party-credited")

	def test_an_existing_notices_file_cannot_be_left_out(self):
		self.repo.write("a.cpp", "int a;\n")
		self.repo.write("other.md", NOTICES_HEAD + row("Lib", "BSD 2-clause", "`a.cpp`"))
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("sdk", self.AFL, "`a.cpp`"))
		head = self.repo.commit()
		for notices in (None, "other.md"):
			with self.assertRaisesRegex(inv.InputError, "cannot be left out"):
				inv.scan(self.repo.path, head, head, notices=notices)


class RowsThatDoNotResolve(Case):
	"""Finding 12: a name that is not found never makes a row weaker."""

	def row_reasons(self, licence, where, other=""):
		self.repo.write("a.cpp", "int a;\n")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("sdk", licence, where) + other)
		result = self.scan(self.repo.commit())
		self.last = result
		return {r for e in result.row_entries for r, _ in e.unresolved}

	def test_a_refused_row_blocks_for_every_name_that_is_not_found(self):
		for where in (
			"`gone.cpp`", "`a.cpp`, `gone.cpp`", "`a.cpp`, `src/*.cpp`", "`./a.cpp`", "`A.cpp`", "`a.cpp` `with space.cpp`",
			"``a.cpp`` and `b/c`", "src/gone.cpp", "`a.cpp` and src/gone.cpp", "`a.cpp` and gone.cpp", "`a.cpp`, src\\gone.cpp",
			"[a file](src/gone.cpp)", "<code>src/gone.cpp</code>", "src&#47;gone.cpp", ".hidden", "lib.7z",
		):
			self.assertEqual(self.row_reasons("AFL 2.0", where), {"refused-terms-row-unresolved"}, where)
			self.assertTrue(self.last.blocking("candidate"), where)
			self.assertIn("refused or unconfirmed rows with names that are not in the tree: 1", inv.render(self.last))
			self.assertIn("notices line 5", inv.render(self.last).split("## Blocking items that exist")[0], where)

	def test_a_plain_word_that_is_a_directory_blocks_the_row_and_covers_nothing(self):
		self.repo.write("runtime/b.cpp", "int b;\n")
		self.assertEqual(self.row_reasons("AFL 2.0", "all of runtime"), {"refused-terms-row-unresolved"})
		self.assertEqual(self.reasons(self.entry(self.last, "runtime/b.cpp")), set())

	def test_a_path_without_a_code_span_is_covered_only_when_that_blocks(self):
		self.repo.write("lib/t.cpp", BSD)
		self.assertEqual(self.row_reasons("AFL 2.0 and BSD", "lib/t.cpp"), set())
		self.assertIn("refused-terms-row", self.reasons(self.entry(self.last, "lib/t.cpp")))
		self.assertEqual(self.row_reasons("BSD", "lib/t.cpp"), set())
		self.assertEqual(self.reasons(self.entry(self.last, "lib/t.cpp")), {"notice-missing"})

	def test_refused_or_unconfirmed_terms_outside_the_tables_block(self):
		for n, (text, lines) in enumerate((
			("\nThe file a.cpp is under the Academic\nFree License.\n", [7]),
			("\n## Files under GPL 2.0\n", [7]), ("\n```\nAFL 2.0\n```\n", [8]),
			("\nThe source of a.cpp is unknown.\n\nMore text.\n", [7]), ("\nOnly MIT text.\n", []),
		)):
			self.row_reasons("BSD", "`a.cpp`", other=text)
			self.assertEqual([e.unresolved for e in self.last.row_entries],
				[[("notices-text-unchecked", f"notices line {line}")] for line in lines], text)
			checked = self.repo.git("rev-parse", "HEAD:THIRD_PARTY_NOTICES.md")
			head = self.repo.git("rev-parse", "HEAD")
			self.assertEqual(self.scan(head, checked_notices=checked).row_entries, [], "a person checked it")

	def test_a_checked_notices_file_does_not_confirm_its_rows(self):
		self.row_reasons("AFL 2.0", "`gone.cpp`", row("x", "to be confirmed", "none"))
		checked, head = self.repo.git("rev-parse", "HEAD:THIRD_PARTY_NOTICES.md"), self.repo.git("rev-parse", "HEAD")
		self.assertEqual(len(self.scan(head, checked_notices=checked).row_entries), 2)

	def test_a_row_that_is_not_confirmed_has_the_same_rule(self):
		for where in ("`a.cpp`, `gone.cpp`", "`a.cpp` and src/gone.cpp", "nothing is named"):
			self.assertEqual(self.row_reasons("licence to be confirmed", where), {"licence-unconfirmed-row"}, where)

	def test_a_refused_row_that_names_only_deleted_files_blocks(self):
		self.repo.write("old.cpp", "x\n")
		first = self.repo.commit()
		self.repo.remove("old.cpp")
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("sdk", "AFL 2.0", "`old.cpp`"))
		result = self.scan(first, self.repo.commit())
		self.assertEqual({r for e in result.row_entries for r, _ in e.unresolved}, {"refused-terms-row-unresolved"})

	def test_rows_that_resolve_or_name_nothing_are_not_reported_as_unresolved(self):
		self.assertEqual(self.row_reasons("AFL 2.0", "`a.cpp`"), set())
		self.assertEqual(self.reasons(self.entry(self.last, "a.cpp")), {"refused-terms-row"})
		self.assertEqual(self.row_reasons("some parts are GPL 2.0", "a download of version 2.0"), set())
		self.assertEqual(self.row_reasons("BSD 2-clause", "`a.cpp`, `gone.cpp`"), set())


class DocumentsAreChecked(Case):
	"""Finding 13: the name of a document hides no terms."""

	def test_other_terms_in_every_kind_of_document_block(self):
		text = "subject to the Mozilla Public License\n"
		self.repo.write("LICENSE", "1 " + text)
		self.repo.write("vendor/LICENSE.txt", "2 " + text)
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + "\n3 " + text)
		result = self.scan(self.repo.commit())
		for path in ("LICENSE", "vendor/LICENSE.txt", "THIRD_PARTY_NOTICES.md"):
			self.assertEqual(self.reasons(self.entry(result, path)), {"other-terms"}, path)

	def test_a_grant_under_refused_terms_blocks_in_a_document_too(self):
		for n, text in enumerate(("Licensed under the Academic Free License version 2.0\n", "SPDX-License-Identifier: AFL-2.0\n")):
			for name in ("LICENSE", "src.cpp"):
				self.repo.write(f"d{n}/{name}", f"{name}\n{text}")
		for e in self.scan(self.repo.commit()).entries:
			self.assertIn("refused-terms-text", self.reasons(e), e.paths)

	def test_an_unknown_identifier_in_a_document_blocks(self):
		self.repo.write("LICENSE", "SPDX-License-Identifier: CC-BY-NC-4.0\n")
		self.repo.write("COPYING", "SPDX-License-Identifier: MIT OR Zlib\n")
		result = self.scan(self.repo.commit())
		self.assertEqual(self.reasons(self.entry(result, "LICENSE")), {"unknown-licence"})
		self.assertEqual(self.entry(result, "COPYING").status, "licence-document")

	def test_only_the_checked_notices_blob_is_an_exception(self):
		self.repo.write("THIRD_PARTY_NOTICES.md",
			NOTICES_HEAD + "\nMozilla Public License\nLicensed under the Academic Free License\n")
		head = self.repo.commit()
		path = "THIRD_PARTY_NOTICES.md"
		self.assertEqual(self.reasons(self.entry(self.scan(head), path)), {"other-terms", "refused-terms-text"})
		checked = self.repo.git("rev-parse", f"HEAD:{path}")
		self.assertEqual(self.entry(self.scan(head, checked_notices=checked), path).status, "licence-document")

	def test_an_old_collision_of_a_current_submodule_blocks_the_history(self):
		self.repo.git("update-index", "--add", "--cacheinfo", "160000," + "2" * 40 + ",sub")
		blob = self.repo.git("hash-object", "-w", "--stdin", input="x\n")
		self.repo.git("update-index", "--add", "--cacheinfo", f"100644,{blob},SUB")
		self.repo.git("commit", "-q", "-m", "one")
		first = self.repo.git("rev-parse", "HEAD")
		self.repo.git("rm", "-q", "--cached", "SUB")
		self.repo.git("commit", "-q", "-m", "two")
		result = self.scan(first, self.repo.git("rev-parse", "HEAD"))
		old = {r for e in result.history_gitlink_entries for r, _ in e.history_unresolved}
		self.assertIn("case-collision", old)


class Limits(PlumbingMixin, Case):
	"""Finding 14: a limit is checked before anything is stored, and it always stops the run."""

	def commit_tree(self, depth=1, name=b"d"):
		sha, mode = self.repo.git("hash-object", "-w", "--stdin", input="x\n"), b"100644"
		for _ in range(depth):
			data = mode + b" " + name + b"\0" + bytes.fromhex(sha)
			sha = self.repo.git("hash-object", "-w", "--literally", "-t", "tree", "--stdin", input=data, text=False).decode().strip()
			mode = b"40000"
		return self.repo.git("commit-tree", "-m", "c", sha)

	def stops(self, head, message, **limits):
		for name, value in limits.items():
			self.assertTrue(hasattr(inv, name), f"there is no {name}")
		with unittest.mock.patch.multiple(inv, **limits) if limits else unittest.mock.patch.dict({}):
			with self.assertRaisesRegex(inv.InputError, message):
				inv.scan(self.repo.path, head, head, notices=None)

	def test_a_long_name_stops_the_run(self):
		self.stops(self.commit_tree(name=b"n" * 5000), "longer name")

	def test_a_long_path_stops_the_run(self):
		self.stops(self.commit_tree(depth=30, name=b"n" * 200), "path is longer")

	def test_a_deep_path_stops_the_run(self):
		self.stops(self.commit_tree(depth=150), "deeper")

	def test_the_number_of_paths_is_limited(self):
		for n in range(20):
			self.repo.write(f"{n}.txt", f"{n}\n")
		self.stops(self.repo.commit(), "more names and paths", MAX_PATHS=30)

	def test_names_are_counted_before_a_path_is_kept(self):
		trees = inv.Trees(None)
		with unittest.mock.patch.object(inv, "MAX_CHARACTERS", 10):
			trees.keep(10)
			with self.assertRaisesRegex(inv.InputError, "more characters"):
				trees.keep(1)
		self.assertEqual((trees.seen, trees.found), (set(), set()))

	def test_the_bytes_and_the_files_of_all_objects_are_limited(self):
		self.repo.write("a.txt", "x" * 5000)
		self.repo.write("b.txt", "y" * 5000)
		head = self.repo.commit()
		self.stops(head, "all of them together", MAX_READ=8000)
		self.stops(head, "all of them together", MAX_OBJECT=4000)
		self.stops(head, "all of them together", MAX_TREE=10)
		self.stops(head, "all of them together", MAX_COMMIT=10)
		self.stops(head, "more files", MAX_FILES=3)

	def test_the_report_has_a_limit(self):
		self.repo.write("a.pnach", "x\n")
		result = self.scan(self.repo.commit())
		self.assertTrue(hasattr(inv, "MAX_REPORT"), "there is no MAX_REPORT")
		with unittest.mock.patch.object(inv, "MAX_REPORT", 3):
			with self.assertRaisesRegex(inv.InputError, "report is larger"):
				inv.render(result)

	def test_the_characters_of_all_paths_together_are_limited(self):
		for n in range(20):
			self.repo.write(f"dir/{'n' * 50}{n}.txt", f"{n}\n")
		head = self.repo.commit()
		self.stops(head, "more characters", MAX_CHARACTERS=500)
		self.assertEqual(len(inv.scan(self.repo.path, head, head, notices=None).entries), 20)

	def test_one_wide_tree_is_stopped_while_it_is_read(self):
		blob = bytes.fromhex(self.repo.git("hash-object", "-w", "--stdin", input="x\n"))
		content = b"".join(b"100644 f%04d\0" % n + blob for n in range(500))
		with unittest.mock.patch.object(inv, "MAX_PATHS", 100):
			with self.assertRaisesRegex(inv.InputError, "more entries"):
				inv.parse_tree(content)
		self.assertEqual(len(inv.parse_tree(content)), 500)

	def test_commits_and_their_parents_are_limited(self):
		head = self.commit_tree()
		tree = self.repo.git("rev-parse", head + "^{tree}")
		for _ in range(5):
			head = self.repo.git("commit-tree", "-m", "c", "-p", head, tree)
		self.stops(head, "more commits", MAX_COMMITS=3)
		self.stops(head, "the commits have more parents", MAX_PARENTS=3)
		content = b"tree " + b"1" * 40 + b"\n" + (b"parent " + b"2" * 40 + b"\n") * 10 + b"\n"
		self.assertEqual(len(inv.parse_commit(content)[1]), 10)
		with unittest.mock.patch.object(inv, "MAX_PARENTS", 3):
			with self.assertRaisesRegex(inv.InputError, "a commit has more parents"):
				inv.parse_commit(content)

	def test_unknown_identifiers_in_one_file_are_not_all_stored(self):
		text = "".join(f"// SPDX-License-Identifier: LicenseRef-{n}\n" for n in range(3000))
		facts = inv.Facts(text.encode("ascii") + b"// SPDX-License-Identifier: AFL-2.0\n")
		self.assertLess(len(facts.families), 20)
		self.assertIn("afl", facts.families, "a known family is never left out")
		self.assertIn(("unparseable-licence", ""),
			inv.Facts(b"// SPDX-License-Identifier: " + b"M" * 100_000 + b"\n").reasons)

	def test_many_notices_rows_stop_the_run(self):
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("a", "BSD", "x") * 50)
		head = self.repo.commit()
		self.assertTrue(hasattr(inv, "MAX_ROWS"), "there is no MAX_ROWS")
		with unittest.mock.patch.object(inv, "MAX_ROWS", 20):
			with self.assertRaisesRegex(inv.InputError, "more rows"):
				self.scan(head)

	def test_many_names_in_the_notices_stop_the_run(self):
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + row("a", "BSD", "`x` " * 50))
		head = self.repo.commit()
		self.assertTrue(hasattr(inv, "MAX_NAMES"), "there is no MAX_NAMES")
		with unittest.mock.patch.object(inv, "MAX_NAMES", 20):
			with self.assertRaisesRegex(inv.InputError, "more names"):
				self.scan(head)

	def test_directories_are_found_without_a_list_of_every_prefix(self):
		path = "/".join(["d"] * 100) + "/f.txt"
		known = sorted([path, "d-other/x", "e.txt"])
		for token, expected in (("d", True), ("d/d/", True), ("d-", False), ("d-other/", True), ("e.txt", True),
			("e.txt/", False), ("e", False), ("/", False), ("", False), ("d//", False)):
			self.assertEqual(inv.resolves(token, known), expected, token)


if __name__ == "__main__":
	unittest.main()
