import io
import pathlib
import shutil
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
		return inv.scan(self.repo.path, base, candidate or base, **kw)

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


class CommandLine(Case):
	def run_main(self, *args):
		out, err = io.StringIO(), io.StringIO()
		with redirect_stdout(out), redirect_stderr(err):
			code = inv.main(list(args))
		return code, out.getvalue(), err.getvalue()

	def test_clean_repository_exits_zero_and_writes_the_report(self):
		self.repo.write("a.cpp", "int a;\n")
		head = self.repo.commit()
		report = self.tmp / "report.md"
		code, _, _ = self.run_main("--repo", str(self.repo.path), "--base", head, "--candidate", head, "--report", str(report))
		self.assertEqual(code, 0)
		text = report.read_text(encoding="utf-8")
		self.assertIn("Engine licence inventory", text)
		self.assertNotIn(str(self.tmp), text)

	def test_unresolved_candidate_file_exits_one(self):
		self.repo.write("lib/t.cpp", BSD)
		head = self.repo.commit()
		report = self.tmp / "report.md"
		code, _, _ = self.run_main("--repo", str(self.repo.path), "--base", head, "--candidate", head, "--report", str(report))
		self.assertEqual(code, 1)
		self.assertTrue(report.exists())

	def test_history_only_problem_exits_zero_unless_history_blocks(self):
		self.repo.write("x/game.pnach", "p\n")
		first = self.repo.commit()
		self.repo.remove("x/game.pnach")
		head = self.repo.commit()
		args = ("--repo", str(self.repo.path), "--base", first, "--candidate", head)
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


if __name__ == "__main__":
	unittest.main()
