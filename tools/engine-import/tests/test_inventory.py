import io
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest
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
	def test_plain_file_is_project_code(self):
		self.repo.write("LICENSE", "MIT License\n\n" + MIT)
		self.repo.write("src/a.cpp", "int main() {}\n")
		head = self.repo.commit()
		result = self.scan(head)
		self.assertEqual(self.entry(result, "src/a.cpp").status, "project")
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
		self.assertEqual(self.reasons(self.entry(self.scan(head), "g.cpp")), {"copyleft-text"})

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
		self.assertEqual(entry.status, "project")
		self.assertIn("gpl-word", entry.flags)

	def test_naming_a_licence_is_a_review_flag(self):
		self.repo.write("n.cpp", "// follows a card module (Academic Free License 2.0)\n")
		head = self.repo.commit()
		entry = self.entry(self.scan(head), "n.cpp")
		self.assertEqual(entry.status, "project")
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

	def test_afl_row_without_other_doubt_is_review_only(self):
		self.repo.write("iop.cpp", "int z;\n")
		self.repo.write(
			"THIRD_PARTY_NOTICES.md",
			NOTICES_HEAD + row("sdk", "Academic Free License 2.0", "`iop.cpp`"),
		)
		head = self.repo.commit()
		entry = self.entry(self.scan(head), "iop.cpp")
		self.assertEqual(entry.status, "third-party-credited")
		self.assertIn("afl-row", entry.flags)

	def test_notices_file_is_not_scanned_for_markers(self):
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + BSD + MIT + GNU)
		head = self.repo.commit()
		self.assertEqual(self.entry(self.scan(head), "THIRD_PARTY_NOTICES.md").status, "licence-document")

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
		self.assertEqual(self.entry(result, ".github/workflows/ci.yml").status, "project")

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
		self.assertIn("large", self.entry(self.scan(head, large_bytes=1024), "big.txt").flags)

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
		self.assertEqual(self.entry(result, "w.txt").status, "project")
		self.assertEqual(self.entry(result, "bad.txt").status, "project")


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
		self.assertEqual(entry.status, "project")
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
		self.repo.write("THIRD_PARTY_NOTICES.md", NOTICES_HEAD + GNU)
		self.repo.write("docs/THIRD_PARTY_NOTICES.md", NOTICES_HEAD + GNU + "other\n")
		head = self.repo.commit()
		result = inv.scan(self.repo.path, head, head, notices="THIRD_PARTY_NOTICES.md")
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
		for n, expression in enumerate(("MIT WITH", "(MIT", "MIT AND", "@@bad", "MIT GPL-2.0-only", "()", "")):
			self.repo.write(f"f{n}.cpp", f"// SPDX-License-Identifier: {expression}\n")
		head = self.repo.commit()
		for e in self.scan(head).entries:
			self.assertEqual(self.reasons(e), {"unparseable-licence"}, e.paths)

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
		self.assertIn("Ghost", inv.render(result))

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


if __name__ == "__main__":
	unittest.main()
