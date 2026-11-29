import contextlib
import io
import pathlib
import re
import tempfile
import unittest

from helpers import REPO_ROOT, load

cw = load("check_workflows")
notes_module = load("notes")
WORKFLOWS = REPO_ROOT / ".github" / "workflows"
SHA = "3d3c42e5aac5ba805825da76410c181273ba90b1"


def read(name):
	return (WORKFLOWS / name).read_text(encoding="utf-8")


def lint(text, name="release-check.yml"):
	return cw.lint(text, name)


class Mutations(unittest.TestCase):
	"""One mutation of the real release-check.yml per rule; each must fail on its own."""

	def setUp(self):
		self.good = read("release-check.yml")

	def assertFlagged(self, text, needle, name="release-check.yml"):
		findings = lint(text, name)
		self.assertTrue(any(needle in f for f in findings), f"{needle!r} not in {findings}")

	def mutate(self, old, new, count=1):
		self.assertIn(old, self.good)
		return self.good.replace(old, new, count)

	def test_real_file_passes(self):
		self.assertEqual(lint(self.good), [])

	def test_tag_pinned_action_fails(self):
		self.assertFlagged(self.mutate(f"actions/checkout@{SHA} # v7.0.1", "actions/checkout@v7 # v7"), "not a 40-hex commit SHA")

	def test_short_sha_fails(self):
		self.assertFlagged(self.mutate(f"actions/checkout@{SHA}", f"actions/checkout@{SHA[:39]}"), "not a 40-hex commit SHA")

	def test_missing_version_comment_fails(self):
		self.assertFlagged(self.mutate(f"actions/checkout@{SHA} # v7.0.1", f"actions/checkout@{SHA}"), "no version comment")

	def test_unlisted_action_fails(self):
		self.assertFlagged(self.mutate(f"actions/checkout@{SHA}", f"someone/else@{SHA}"), "not on the allow-list")

	def test_expression_in_run_fails(self):
		self.assertFlagged(self.mutate('run: python -I -c "import sys; print(sys.version)"', "run: echo ${{ github.event.pull_request.title }}"), "expression inside run")

	def test_expression_in_multiline_run_fails(self):
		self.assertFlagged(self.mutate("          echo \"VERSION=$version\" >> \"$GITHUB_ENV\"", "          echo ${{ github.ref_name }}"), "expression inside run")

	def test_expression_in_env_is_fine(self):
		self.assertEqual(lint(self.good), [])
		self.assertIn("${{ github.workspace }}", self.good)

	def test_missing_top_level_permissions(self):
		self.assertFlagged(self.mutate("permissions:\n  contents: read\n\nconcurrency", "concurrency"), "top-level permissions")

	def test_top_level_write_fails(self):
		self.assertFlagged(self.mutate("permissions:\n  contents: read\n\nconcurrency", "permissions:\n  contents: write\n\nconcurrency"), "top-level permission")

	def test_missing_job_permissions(self):
		self.assertFlagged(self.mutate("    timeout-minutes: 45\n    permissions:\n      contents: read\n", "    timeout-minutes: 45\n"), "permissions must be a mapping")

	def test_write_in_a_job_that_is_not_allowed(self):
		self.assertFlagged(self.mutate("    timeout-minutes: 45\n    permissions:\n      contents: read\n", "    timeout-minutes: 45\n    permissions:\n      contents: write\n"), "write permission contents")

	def test_id_token_write_outside_attest(self):
		self.assertFlagged(self.mutate("    timeout-minutes: 45\n    permissions:\n      contents: read\n", "    timeout-minutes: 45\n    permissions:\n      contents: read\n      id-token: write\n"), "write permission id-token")

	def test_pull_request_target_fails(self):
		self.assertFlagged(self.mutate("on:\n  pull_request:", "on:\n  pull_request_target:"), "pull_request_target")

	def test_workflow_run_fails(self):
		self.assertFlagged(self.mutate("  workflow_dispatch:\n", "  workflow_dispatch:\n  workflow_run:\n"), "workflow_run")

	def test_other_secret_fails(self):
		self.assertFlagged(self.mutate("    env:\n      RUSTFLAGS:", "    env:\n      TOKEN: ${{ secrets.DEPLOY_KEY }}\n      RUSTFLAGS:"), "secret DEPLOY_KEY")

	def test_github_token_is_allowed(self):
		self.assertEqual(lint(self.mutate("    env:\n      RUSTFLAGS:", "    env:\n      GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}\n      RUSTFLAGS:")), [])

	def test_secrets_inherit_and_index_fail(self):
		self.assertFlagged(self.good + "\n# secrets: inherit\n  x:\n    secrets: inherit\n", "secrets: inherit")
		self.assertFlagged(self.mutate("    env:\n      RUSTFLAGS:", "    env:\n      T: ${{ secrets['X'] }}\n      RUSTFLAGS:"), "indexed secrets")

	def test_checkout_without_persist_credentials_false(self):
		self.assertFlagged(self.mutate("        with:\n          persist-credentials: false\n", "        with:\n          fetch-depth: 0\n"), "persist-credentials: false")

	def test_missing_timeout(self):
		self.assertFlagged(self.mutate("    timeout-minutes: 45\n", ""), "timeout-minutes")

	def test_latest_runner_fails(self):
		self.assertFlagged(self.mutate("    runs-on: windows-2025\n", "    runs-on: windows-latest\n"), "no -latest")
		self.assertFlagged(self.mutate("os: [ubuntu-24.04, windows-2025]", "os: [ubuntu-latest, windows-2025]"), "no -latest")

	def test_missing_concurrency(self):
		self.assertFlagged(self.mutate("concurrency:\n  group: release-check-${{ github.workflow }}-${{ github.ref }}\n  cancel-in-progress: true\n", ""), "concurrency")

	def test_artifact_retention(self):
		self.assertFlagged(self.mutate("retention-days: 7", "retention-days: 30"), "retention-days")
		self.assertFlagged(self.mutate("          retention-days: 7\n", ""), "retention-days")

	def test_gh_release_edit_upload_and_latest_fail(self):
		for cmd, needle in (("gh release edit v1 --notes x", "gh release edit"), ("gh release upload v1 f", "gh release upload"), ("gh release delete v1", "gh release delete"), ("gh release create v1 --draft --verify-tag --latest", "--latest")):
			self.assertFlagged(self.good + f"\n# {cmd}\n", needle)

	def test_gh_release_create_needs_draft_and_verify_tag(self):
		self.assertFlagged(self.good + "\n# gh release create v1 --draft\n", "--verify-tag")
		self.assertFlagged(self.good + "\n# gh release create v1 --verify-tag\n", "--draft")


BUILD_JOBS = ["build", "build-windows-arm64", "build-linux-x64", "build-linux-arm64", "build-macos-arm64", "build-macos-x64"]
NEW_JOBS = BUILD_JOBS[1:]
BUILD_TARGETS = ["windows-x64", "windows-arm64", "linux-x64", "linux-arm64", "macos-arm64", "macos-x64"]
NEEDS = "[" + ", ".join(BUILD_JOBS) + "]"
PUBLISH_NEEDS = "[" + ", ".join(BUILD_JOBS + ["attest"]) + "]"
ASSETS = {
	"build": "reforgeon-$VERSION-windows-x64-portable.zip",
	"build-windows-arm64": "reforgeon-$VERSION-windows-arm64-portable.zip",
	"build-linux-x64": "reforgeon-$VERSION-linux-x64-portable.tar.gz",
	"build-linux-arm64": "reforgeon-$VERSION-linux-arm64-portable.tar.gz",
	"build-macos-arm64": "reforgeon-$VERSION-macos-arm64-portable.zip",
	"build-macos-x64": "reforgeon-$VERSION-macos-x64-portable.zip",
}
RUNNERS = {
	"build": ("windows-2025", "windows-2022"),
	"build-windows-arm64": ("windows-11-arm", "windows-2025"),
	"build-linux-x64": ("ubuntu-22.04", "ubuntu-24.04"),
	"build-linux-arm64": ("ubuntu-22.04-arm", "ubuntu-24.04-arm"),
	"build-macos-arm64": ("macos-15", "macos-14"),
	"build-macos-x64": ("macos-15-intel", "macos-13"),
}


def job_text(text, name):
	m = re.search(rf"^  {re.escape(name)}:\n.*?(?=^  [a-z][a-z0-9-]*:\n|\Z)", text, re.M | re.S)
	return m.group(0)


def artefact(job):
	return "release-build-windows-x64" if job == "build" else "release-build-" + job.removeprefix("build-")


class SixTargets(unittest.TestCase):
	"""EPIC-024 TASK-465: mutations of the six-job release.yml, one rule each."""

	def setUp(self):
		self.good = read("release.yml")

	def flagged(self, text, needle):
		findings = lint(text, "release.yml")
		self.assertTrue(any(needle in f for f in findings), f"{needle!r} not in {findings}")

	def mutate(self, old, new, count=1):
		self.assertIn(old, self.good)
		return self.good.replace(old, new, count)

	def in_job(self, job, old, new):
		block = job_text(self.good, job)
		self.assertIn(old, block)
		return self.good.replace(block, block.replace(old, new, 1), 1)

	def line(self, *needles, without=None):
		return next(ln for ln in self.good.splitlines() if all(n in ln for n in needles) and not (without and without in ln))

	def test_real_file_has_the_six_build_jobs(self):
		for job in BUILD_JOBS:
			self.assertIn(f"\n  {job}:\n", self.good)
		self.assertEqual(lint(self.good, "release.yml"), [])

	def test_a_missing_build_job_is_flagged(self):
		for job in BUILD_JOBS:
			self.flagged(self.good.replace(job_text(self.good, job), ""), f"build job {job} is missing")

	def test_runner_labels_follow_targets_toml(self):
		for job, (label, bad) in RUNNERS.items():
			self.flagged(self.in_job(job, f"runs-on: {label}\n", f"runs-on: {bad}\n"), f"{job} must run on {label}")

	def test_a_matrix_label_or_latest_is_flagged(self):
		self.flagged(self.in_job("build-linux-x64", "runs-on: ubuntu-22.04\n", "runs-on: ${{ matrix.runner }}\n"), "must run on ubuntu-22.04")
		self.flagged(self.in_job("build-macos-arm64", "runs-on: macos-15\n", "runs-on: macos-latest\n"), "no -latest")

	def test_build_jobs_have_contents_read_only(self):
		perms = "    permissions:\n      contents: read\n"
		for job in BUILD_JOBS:
			exact = f"{job} permissions must be exactly contents: read"
			self.flagged(self.in_job(job, perms, perms + "      id-token: write\n"), "write permission id-token")
			self.flagged(self.in_job(job, perms, perms + "      id-token: write\n"), exact)
			self.flagged(self.in_job(job, perms, "    permissions:\n      contents: write\n"), "write permission contents")
			self.flagged(self.in_job(job, perms, perms + "      actions: read\n"), exact)
			self.flagged(self.in_job(job, perms, ""), "permissions must be a mapping")

	def test_an_unlisted_build_job_is_flagged(self):
		extra = "\n  build-freebsd-x64:\n    name: x\n    runs-on: ubuntu-22.04\n    timeout-minutes: 5\n    permissions:\n      contents: read\n    steps:\n      - run: echo ok\n"
		self.flagged(self.good.replace("\n  attest:\n", extra + "\n  attest:\n", 1), "build job build-freebsd-x64 is not a target of targets.toml")

	def test_publish_and_attest_need_every_build_job(self):
		for job in BUILD_JOBS:
			without = ", ".join(j for j in BUILD_JOBS if j != job)
			self.flagged(self.mutate(f"    needs: {PUBLISH_NEEDS}\n", f"    needs: [{without}, attest]\n"), f"publish must need {job}")
			old = f"    needs: {NEEDS}\n    runs-on: ubuntu-24.04\n    timeout-minutes: 10\n"
			self.flagged(self.mutate(old, f"    needs: [{without}]\n    runs-on: ubuntu-24.04\n    timeout-minutes: 10\n"), f"attest must need {job}")

	def test_a_failed_required_job_cannot_be_skipped(self):
		self.flagged(self.in_job("publish", "    runs-on: ubuntu-24.04\n", "    if: always()\n    runs-on: ubuntu-24.04\n"), "publish must not have a condition")
		self.flagged(self.in_job("attest", "    runs-on: ubuntu-24.04\n", "    if: ${{ !cancelled() }}\n    runs-on: ubuntu-24.04\n"), "attest must not have a condition")
		for job in BUILD_JOBS:
			self.flagged(self.in_job(job, "    timeout-minutes:", "    continue-on-error: true\n    timeout-minutes:"), "continue-on-error")

	def test_each_artefact_has_its_own_name(self):
		for job in BUILD_JOBS:
			want = artefact(job)
			self.assertIn(f"          name: {want}\n", job_text(self.good, job))
			self.flagged(self.in_job(job, f"          name: {want}\n", "          name: release-build\n"), f"{job} must upload the artefact {want}")
		self.flagged(self.in_job("build-linux-arm64", "name: release-build-linux-arm64\n", "name: release-build-linux-x64\n"), "must upload the artefact release-build-linux-arm64")

	def download(self, target):
		return (
			"      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2\n"
			f"        with:\n          name: release-build-{target}\n          path: incoming/{target}\n"
		)

	def test_a_merged_or_wildcard_download_is_refused(self):
		for job in ("attest", "publish"):
			one = self.download("linux-x64")
			merged = "      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2\n        with:\n          pattern: release-build-*\n          merge-multiple: true\n          path: dist\n"
			self.flagged(self.in_job(job, one, merged), f"{job} must not download with a pattern or merge-multiple")
			self.flagged(self.in_job(job, one, merged), f"{job} does not download release-build-linux-x64")
			self.flagged(self.in_job(job, one, one.replace("          path:", "          merge-multiple: true\n          path:")), f"{job} must not download with a pattern or merge-multiple")
			self.flagged(self.in_job(job, one, one.replace("          name: release-build-linux-x64\n", "          pattern: release-build-linux-*\n")), f"{job} must not download with a pattern or merge-multiple")
			self.flagged(self.in_job(job, one, one.replace("path: incoming/linux-x64", "path: dist")), f"{job} must download release-build-linux-x64 into incoming/linux-x64")
			self.flagged(self.in_job(job, one, one.replace("path: incoming/linux-x64", "path: incoming/linux-arm64")), f"{job} must download release-build-linux-x64 into incoming/linux-x64")
			self.flagged(self.in_job(job, one, one.replace("path: incoming/linux-x64", "path: incoming")), f"{job} must download release-build-linux-x64 into incoming/linux-x64")

	def test_a_missing_or_repeated_artefact_folder_is_refused(self):
		for job in ("attest", "publish"):
			for target in BUILD_TARGETS:
				one = self.download(target)
				self.flagged(self.in_job(job, one, ""), f"{job} does not download release-build-{target}")
				self.flagged(self.in_job(job, one, one + one), f"{job} downloads release-build-{target} twice")
			other = self.download("linux-arm64")
			self.flagged(self.in_job(job, self.download("linux-x64"), other), f"{job} downloads release-build-linux-arm64 twice")
			self.flagged(self.in_job(job, self.download("linux-x64"), self.download("linux-x64").replace("release-build-linux-x64", "release-build")), f"{job} downloads release-build, which no build job uploads")

	def test_the_downloads_come_before_the_stage_step(self):
		for job in ("attest", "publish"):
			one = self.download("macos-x64")
			block = job_text(self.good, job)
			text = self.good.replace(block, block.replace(one, "", 1) + one, 1)
			self.flagged(text, f"{job} downloads release-build-macos-x64 after the stage step")

	def test_the_attestation_paths_are_exact(self):
		sp = "          subject-path: ${{ steps.stage.outputs.subjects }}\n"
		for wild in ("dist/reforgeon-*-portable.zip", "dist/*", "dist/reforgeon-$VERSION-*"):
			self.flagged(self.in_job("attest", sp, f"          subject-path: {wild}\n"), "attestation subject-path must not contain a wildcard")
		both = "          subject-path: |\n            dist/reforgeon-*-portable.zip\n            dist/reforgeon-*-portable.tar.gz\n"
		self.flagged(self.in_job("attest", sp, both), "attestation subject-path must not contain a wildcard")
		self.flagged(self.in_job("attest", sp, "          subject-path: dist/reforgeon-1.2.3-linux-x64-portable.tar.gz\n"), "attestation subject-path must be the subjects output of the stage step")
		self.flagged(self.in_job("attest", sp, "          subject-path: ${{ steps.other.outputs.subjects }}\n"), "attestation subject-path must be the subjects output of the stage step")
		self.flagged(self.in_job("attest", sp, "          subject-path: ${{ steps.stage.outputs.paths }}\n"), "attestation subject-path must be the subjects output of the stage step")
		self.flagged(self.in_job("attest", " --subjects-out subjects.txt", ""), "attest stage step must write --subjects-out")

	def test_nothing_is_copied_before_the_checks(self):
		for job in ("attest", "publish"):
			text = self.in_job(job, "      - name: Check each artefact folder", "      - name: Early copy\n        run: cp incoming/linux-x64/x dist/\n      - name: Check each artefact folder") if job == "attest" else self.in_job(job, "      - name: Check each artefact folder again", "      - name: Early copy\n        run: cp incoming/linux-x64/x dist/\n      - name: Check each artefact folder again")
			self.flagged(text, f"{job} uses dist/ before the stage step")
			self.flagged(text, f"{job} copies files outside verify_draft.py stage")
		self.flagged(self.in_job("publish", "      - name: Release notes\n", "      - name: Late copy\n        run: mv incoming/linux-x64/x dist/\n      - name: Release notes\n"), "publish copies files outside verify_draft.py stage")
		self.flagged(self.in_job("publish", "      - name: Release notes\n", "      - name: Late copy\n        run: rsync -a incoming/ dist/\n      - name: Release notes\n"), "publish copies files outside verify_draft.py stage")

	def test_the_stage_step_is_required_with_its_checks(self):
		for job, marker in (("attest", "verify_draft.py stage"), ("publish", "verify_draft.py stage")):
			self.flagged(self.in_job(job, marker, "echo stage"), f"{job} must run verify_draft.py stage")
		for job in ("attest", "publish"):
			self.flagged(self.in_job(job, ' --version "$VERSION" --incoming', " --incoming"), f"{job} stage step must be given --version")
			self.flagged(self.in_job(job, " --incoming incoming", ""), f"{job} stage step must read --incoming incoming")
			self.flagged(self.in_job(job, " --out dist", " --out release"), f"{job} stage step must write --out dist")
			for target in BUILD_TARGETS:
				var = "SHA_" + target.upper().replace("-", "_")
				self.flagged(self.in_job(job, f' --expect {target}="${var}"', ""), f"{job} stage step must check the job output of {target}")
				bad = f"      {var}: ${{{{ needs.build-linux-x64.outputs.sha256 }}}}\n" if target != "linux-x64" else f"      {var}: ${{{{ needs.build.outputs.sha256 }}}}\n"
				old = next(ln for ln in job_text(self.good, job).splitlines(keepends=True) if ln.startswith(f"      {var}:"))
				self.flagged(self.in_job(job, old, bad), f"{job} must take the SHA-256 of {target} from needs.{'build' if target == 'windows-x64' else 'build-' + target}.outputs.sha256")

	def test_each_build_job_outputs_the_sha256_of_its_archive(self):
		out = "    outputs:\n      sha256: ${{ steps.hash.outputs.sha256 }}\n"
		for job in BUILD_JOBS:
			self.flagged(self.in_job(job, out, ""), f"{job} must output the SHA-256 of its archive")
			self.flagged(self.in_job(job, "        id: hash\n", ""), f"{job} must output the SHA-256 of its archive")
			self.flagged(self.in_job(job, 'echo "sha256=$sha" >> "$GITHUB_OUTPUT"', 'echo "sha256=$sha"'), f"{job} must output the SHA-256 of its archive")
			self.flagged(self.in_job(job, "sha256: ${{ steps.hash.outputs.sha256 }}", "sha256: ${{ steps.other.outputs.sha256 }}"), f"{job} must output the SHA-256 of its archive")

	def test_the_sbom_digest_is_required_from_the_windows_job(self):
		expect = ' --expect-file windows-x64/SBOM.cdx.json="$SHA_WINDOWS_X64_SBOM"'
		taken = "must take the SHA-256 of windows-x64/SBOM.cdx.json from needs.build.outputs.sbom_sha256"
		for job in ("attest", "publish"):
			self.flagged(self.in_job(job, expect, ""), f"{job} stage step must check the job output of windows-x64/SBOM.cdx.json")
			self.flagged(self.in_job(job, expect, expect.replace("_SBOM", "")), f"{job} {taken}")
			old = "      SHA_WINDOWS_X64_SBOM: ${{ needs.build.outputs.sbom_sha256 }}\n"
			for bad in ("needs.build.outputs.sha256", "needs.build-linux-x64.outputs.sbom_sha256", "needs.build-windows-arm64.outputs.sbom_sha256"):
				self.flagged(self.in_job(job, old, "      SHA_WINDOWS_X64_SBOM: ${{ " + bad + " }}\n"), f"{job} {taken}")
			self.flagged(self.in_job(job, old, ""), f"{job} {taken}")
		self.flagged(self.in_job("build", "      sbom_sha256: ${{ steps.hash.outputs.sbom_sha256 }}\n", ""), "build must output the SHA-256 of SBOM.cdx.json")
		self.flagged(self.in_job("build", 'echo "sbom_sha256=$sbom" >> "$GITHUB_OUTPUT"', 'echo "sbom_sha256=$sbom"'), "build must output the SHA-256 of SBOM.cdx.json")

	def test_the_notes_and_the_sums_are_made_only_in_publish_after_the_checks(self):
		marker = "      - name: Upload the build output for the later jobs\n"
		for job in BUILD_JOBS:
			for name in ("RELEASE_NOTES.md", "SHA256SUMS"):
				early = f"      - name: Early file\n        run: echo x > dist/{name}\n"
				self.flagged(self.in_job(job, marker, early + marker), f"{job} must not create RELEASE_NOTES.md or SHA256SUMS")
		block = job_text(self.good, "publish")
		step = block[block.index("      - name: Release notes\n"):block.index("      - name: Checksums over the final files")]
		again = "      - name: Check each artefact folder again"
		moved = block.replace(step, "", 1).replace(again, step + again, 1)
		self.flagged(self.good.replace(block, moved, 1), "publish uses dist/ before the stage step")
		self.assertNotIn("RELEASE_NOTES.md", job_text(self.good, "attest"))

	def provenance_step(self):
		return job_text(self.good, "publish")[job_text(self.good, "publish").index("      # Every check must pass"):job_text(self.good, "publish").index("      - name: Release notes")]

	def test_a_failed_provenance_check_cannot_be_hidden(self):
		check = '            gh attestation verify "$f" --repo "$GH_REPO" --signer-workflow "$GH_REPO/.github/workflows/release.yml" --source-ref "refs/tags/$TAG"\n'
		hide = "publish must not hide a failed provenance check"
		self.flagged(self.in_job("publish", check, check.rstrip("\n") + " || true\n"), hide)
		self.flagged(self.in_job("publish", check, check.rstrip("\n") + " || provenance=none\n"), hide)
		self.flagged(self.in_job("publish", check, check.rstrip("\n") + " || continue\n"), hide)
		self.flagged(self.in_job("publish", check, "            if " + check.strip() + "; then echo ok; fi\n"), hide)
		self.flagged(self.in_job("publish", "          for f in ", "          set +e\n          for f in "), hide)
		self.flagged(self.in_job("publish", "          for f in ", "          set +o errexit\n          for f in "), hide)
		self.flagged(self.in_job("publish", "        shell: bash\n        env:\n          GH_TOKEN", "        shell: bash\n        continue-on-error: true\n        env:\n          GH_TOKEN"), "continue-on-error")
		self.flagged(self.in_job("publish", "        shell: bash\n        env:\n          GH_TOKEN", "        env:\n          GH_TOKEN"), "publish must run the provenance step with shell: bash")

	def test_the_provenance_check_names_the_signer_and_the_tag(self):
		for old, new, needle in (
			(' --repo "$GH_REPO"', "", 'must pass --repo "$GH_REPO"'),
			(' --signer-workflow "$GH_REPO/.github/workflows/release.yml"', "", "must pass --signer-workflow"),
			(' --signer-workflow "$GH_REPO/.github/workflows/release.yml"', ' --signer-workflow "$GH_REPO/.github/workflows/other.yml"', "must pass --signer-workflow"),
			(' --source-ref "refs/tags/$TAG"', "", "must pass --source-ref"),
			(' --source-ref "refs/tags/$TAG"', ' --source-ref "refs/heads/main"', "must pass --source-ref"),
		):
			self.flagged(self.in_job("publish", old, new), "publish " + needle)

	def test_the_tag_is_set_and_checked_before_the_provenance_check(self):
		self.flagged(self.in_job("publish", "      TAG: ${{ github.ref_name }}\n", ""), "publish must set TAG from github.ref_name")
		self.flagged(self.in_job("publish", "      TAG: ${{ github.ref_name }}\n", "      TAG: v9.9.9\n"), "publish must set TAG from github.ref_name")
		block = job_text(self.good, "publish")
		check = block[block.index("      - name: Re-run the version and content checks"):block.index("      - uses: actions/download-artifact")]
		moved = block.replace(check, "", 1).replace("      # Every check must pass", check + "      # Every check must pass", 1)
		self.assertNotIn("must run after", "".join(lint(self.good.replace(block, moved, 1), "release.yml")))
		late = block.replace(check, "", 1).replace("      - name: Release notes", check + "      - name: Release notes", 1)
		self.flagged(self.good.replace(block, late, 1), "publish must check the tag before the provenance check")
		self.flagged(self.in_job("publish", ' --git-checks', ""), "publish must check the tag before the provenance check")

	def test_provenance_is_set_only_after_every_check(self):
		verified = '          echo "PROVENANCE=verified" >> "$GITHUB_ENV"\n'
		loop = "          for f in "
		self.flagged(self.in_job("publish", verified, "").replace(loop, verified + loop, 1), "PROVENANCE must be set only after every attestation check")
		self.flagged(self.in_job("publish", verified, ""), "publish must set PROVENANCE=verified")
		first = self.good.index('gh attestation verify "$f"')
		self.flagged(self.in_job("publish", verified, verified + verified), "PROVENANCE must be set once")
		self.flagged(self.in_job("publish", verified, '          echo "PROVENANCE=none" >> "$GITHUB_ENV"\n'), "PROVENANCE must be verified, never none")
		self.flagged(self.in_job("publish", '--provenance "$PROVENANCE"', "--provenance none"), "release.yml must not use the provenance value none")
		self.flagged(self.in_job("publish", verified, '          echo "PROVENANCE=verified" >> "$GITHUB_ENV"\n          echo "PROVENANCE=none" >> "$GITHUB_ENV"\n'), "PROVENANCE must be verified, never none")
		self.assertGreater(first, 0)

	def test_none_stays_for_release_check_only(self):
		check = read("release-check.yml")
		self.assertIn("notes.py", check)
		self.assertNotIn("--provenance", check)
		self.assertIn("none", notes_module.PROVENANCE_TEXT)
		self.assertNotIn("--provenance none", self.good)
		self.assertNotIn("PROVENANCE=none", self.good)

	def test_the_lint_and_the_stage_step_agree_on_the_extra_copied_files(self):
		self.assertEqual({k: tuple(v) for k, v in load("verify_draft").COPIED_EXTRA.items()}, cw.STAGE_EXTRA_FILES)

	def test_the_attestation_loop_names_each_archive(self):
		loop = self.line("for f in ")
		self.assertNotIn("*", loop)

	def test_publish_rechecks_every_download(self):
		linux = '          python -I tools/release/check_content_portable.py "dist/reforgeon-$VERSION-linux-x64-portable.tar.gz" --target linux-x64\n'
		needle = "publish does not run the content check of reforgeon-$VERSION-linux-x64-portable.tar.gz"
		self.flagged(self.mutate(linux, ""), needle)
		self.flagged(self.mutate(linux, linux.replace("--target linux-x64", "--target linux-arm64")), needle)
		mac = '          python -I tools/release/check_content_macos.py "dist/reforgeon-$VERSION-macos-arm64-portable.zip" --require-seal\n'
		self.flagged(self.mutate(mac, mac.replace(" --require-seal", "")), "publish does not run the content check of reforgeon-$VERSION-macos-arm64-portable.zip")
		intel = '          python -I tools/release/check_content_macos.py "dist/reforgeon-$VERSION-macos-x64-portable.zip" --arch x86_64 --require-seal\n'
		self.flagged(self.mutate(intel, intel.replace(" --arch x86_64", "")), "publish does not run the content check of reforgeon-$VERSION-macos-x64-portable.zip")
		win = '          python -I tools/release/check_content.py "dist/reforgeon-$VERSION-windows-x64-portable.zip"\n'
		self.flagged(self.in_job("publish", win, ""), "publish does not run the content check of reforgeon-$VERSION-windows-x64-portable.zip")

	def test_the_provenance_of_every_archive_is_verified(self):
		loop = self.line("for f in ")
		for job, asset in ASSETS.items():
			item = f'"dist/{asset}"'
			self.flagged(self.good.replace(loop, loop.replace(item + " ", "").replace(" " + item, "")), f"publish does not verify the attestation of {asset}")

	def test_checksums_notes_release_and_draft_name_all_nine_files(self):
		sums = self.line("write_checksums.py", "SHA256SUMS")
		create = self.line("SBOM.cdx.json", "dist/SHA256SUMS", '"dist/reforgeon-$VERSION-windows-x64-portable.zip"', without="write_checksums")
		self.assertNotEqual(sums, create)
		for job, asset in ASSETS.items():
			quoted = f'"dist/{asset}"'
			self.flagged(self.good.replace(sums, sums.replace(quoted + " ", "")), f"SHA256SUMS does not cover {asset}")
			self.flagged(self.good.replace(create, create.replace(quoted + " ", "")), f"gh release create does not upload {asset}")
			self.flagged(self.mutate(f'            --asset "{asset}" \\\n', ""), f"verify_draft does not expect {asset}")
		for fixed in ("SBOM.cdx.json", "RELEASE_NOTES.md"):
			self.flagged(self.good.replace(sums, sums.replace(f"dist/{fixed} ", "").replace(f" dist/{fixed}", "")), f"SHA256SUMS does not cover {fixed}")
			self.flagged(self.good.replace(create, create.replace(f" dist/{fixed}", "")), f"gh release create does not upload {fixed}")
		self.flagged(self.mutate(" --asset SBOM.cdx.json", ""), "verify_draft does not expect SBOM.cdx.json")
		self.flagged(self.mutate(" --asset RELEASE_NOTES.md", ""), "verify_draft does not expect RELEASE_NOTES.md")
		self.flagged(self.mutate(" --asset SHA256SUMS", ""), "verify_draft does not expect SHA256SUMS")
		self.flagged(self.in_job("publish", '--tag "$TAG" --version "$VERSION"', '--tag "$TAG"'), "verify_draft must be given --version")
		self.flagged(self.in_job("publish", " --targets all", ""), "notes.py must be given --targets all")

	def test_the_windows_job_keeps_the_sbom_and_its_checksums(self):
		self.flagged(self.in_job("build", "gen_sbom.py --out dist/SBOM.cdx.json", "gen_sbom.py --out stage/SBOM.cdx.json"), "build must write dist/SBOM.cdx.json")
		old = 'write_checksums.py "dist/reforgeon-$VERSION-windows-x64-portable.zip" dist/SBOM.cdx.json'
		self.flagged(self.in_job("build", old, old.replace(" dist/SBOM.cdx.json", "")), "build must record the hash of dist/SBOM.cdx.json")

	def test_each_new_job_runs_its_packager_and_checker(self):
		steps = {
			"build-windows-arm64": ("package_portable.py --target windows-arm64", "check_content_portable.py"),
			"build-linux-x64": ("package_portable.py --target linux-x64", "check_content_portable.py"),
			"build-linux-arm64": ("package_portable.py --target linux-arm64", "check_content_portable.py"),
			"build-macos-arm64": ("package_macos.py", "check_content_macos.py"),
			"build-macos-x64": ("package_macos.py", "check_content_macos.py"),
		}
		for job, needles in steps.items():
			for needle in needles:
				self.flagged(self.in_job(job, needle, "echo skipped"), f"{job} does not run {needle.split(' ')[0]}")
			self.flagged(self.in_job(job, "write_checksums.py", "echo"), f"{job} does not run write_checksums.py")
			self.flagged(self.in_job(job, "verify_checksums.py", "echo"), f"{job} does not run verify_checksums.py")
			self.flagged(self.in_job(job, "check_version.py --tag", "echo --tag"), f"{job} does not run check_version.py")

	def test_macos_archives_are_ad_hoc_signed_and_sealed(self):
		for job in ("build-macos-arm64", "build-macos-x64"):
			self.flagged(self.in_job(job, " --adhoc-sign", ""), f"{job} must package with --adhoc-sign")
			self.flagged(self.in_job(job, " --require-seal", ""), f"{job} must check with --require-seal")
		self.flagged(self.in_job("build-macos-x64", '--version "$VERSION" --arch x86_64', '--version "$VERSION"'), "build-macos-x64 must package with --arch x86_64")
		self.flagged(self.in_job("build-macos-x64", "zip\" --arch x86_64", "zip\""), "build-macos-x64 must check with --arch x86_64")

	def test_the_platform_checks_of_ci_are_kept(self):
		self.flagged(self.in_job("build-linux-x64", "check_exe.py --kind elf", "check_exe.py --kind pe"), "build-linux-x64 does not run check_exe.py --kind elf")
		self.flagged(self.in_job("build-linux-arm64", "linux-glibc-minimum.txt", "x.txt"), "build-linux-arm64 does not check the glibc floor")
		self.flagged(self.in_job("build-windows-arm64", "check_exe.py --kind pe --cpu arm64", "check_exe.py --kind pe --cpu x64"), "build-windows-arm64 does not run check_exe.py --kind pe --cpu arm64")
		self.flagged(self.in_job("build-macos-arm64", "check_macho.py", "echo"), "build-macos-arm64 does not run check_macho.py")
		self.flagged(self.in_job("build-macos-x64", "check_macho.py", "echo"), "build-macos-x64 does not run check_macho.py")

	def test_the_sbom_of_a_new_job_stays_out_of_the_upload(self):
		for job in NEW_JOBS:
			self.flagged(self.in_job(job, "gen_sbom.py --out stage/SBOM.cdx.json", "gen_sbom.py --out dist/SBOM.cdx.json"), f"{job} must not put the SBOM in dist/")

	def test_no_cache_and_no_new_action_in_a_new_job(self):
		marker = "      - name: Build the release binaries\n"
		cache = "      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3\n"
		self.flagged(self.in_job("build-linux-x64", marker, cache + marker), "no cache")
		self.flagged(self.in_job("build-linux-x64", marker, f"      - uses: someone/else@{SHA} # v1\n" + marker), "not on the allow-list")

	def test_secrets_are_refused_in_every_build_job(self):
		for job in BUILD_JOBS:
			self.flagged(self.in_job(job, "      RUSTFLAGS:", "      TOKEN: ${{ secrets.APPLE_ID }}\n      RUSTFLAGS:"), "secret APPLE_ID")
			self.flagged(self.in_job(job, "      RUSTFLAGS:", "      TOKEN: ${{ secrets.GITHUB_TOKEN }}\n      RUSTFLAGS:"), f"{job} must not use secrets")

	def test_expression_in_a_new_run_is_flagged(self):
		self.flagged(self.in_job("build-linux-arm64", "cargo build --release --locked $packages", "cargo build --release --locked ${{ github.ref_name }}"), "expression inside run")

	def test_the_update_manifest_stays_windows_only(self):
		for text in ("dist/update-manifest-linux-x64.json", "dist/update-manifest-macos-arm64.json", "gen_update_manifest.py --platform windows-arm64"):
			self.flagged(self.good + f"\n# {text}\n", "update manifest of another platform")
		self.assertEqual(lint(self.good + "\n# dist/update-manifest-windows-x64.json\n", "release.yml"), [])

	def test_targets_toml_and_the_jobs_agree(self):
		import tomllib
		spec = tomllib.loads((cw.HERE / "targets.toml").read_text(encoding="utf-8"))["targets"]
		jobs = {"windows-x64": "build", **{n: f"build-{n}" for n in spec if n != "windows-x64"}}
		self.assertEqual(sorted(jobs.values()), sorted(BUILD_JOBS))
		for name, t in spec.items():
			self.assertEqual(RUNNERS[jobs[name]][0], t["runner"])
			self.assertEqual(ASSETS[jobs[name]].replace("$VERSION", "{version}"), t["asset"])


class ReleaseMutations(unittest.TestCase):
	"""Mutations of the real release.yml (EPIC-017 D-11, D-13)."""

	def setUp(self):
		self.good = read("release.yml")

	def flagged(self, text, needle):
		findings = lint(text, "release.yml")
		self.assertTrue(any(needle in f for f in findings), f"{needle!r} not in {findings}")

	def mutate(self, old, new, count=1):
		self.assertIn(old, self.good)
		return self.good.replace(old, new, count)

	def test_real_file_passes(self):
		self.assertEqual(lint(self.good, "release.yml"), [])

	def test_write_only_in_publish(self):
		self.flagged(self.mutate("    timeout-minutes: 60\n    permissions:\n      contents: read\n", "    timeout-minutes: 60\n    permissions:\n      contents: write\n"), "write permission contents")
		self.flagged(self.mutate("    timeout-minutes: 60\n    permissions:\n      contents: read\n", "    timeout-minutes: 60\n    permissions:\n      contents: write\n"), "build permissions must be exactly")

	def test_publish_must_write_and_need_build(self):
		self.flagged(self.mutate(f"    needs: {PUBLISH_NEEDS}\n", "    needs: attest\n"), "publish must need build")
		self.flagged(self.mutate(f"    needs: {PUBLISH_NEEDS}\n", "    needs: build\n"), "publish must need attest")
		self.flagged(self.mutate(f"    needs: {PUBLISH_NEEDS}\n", ""), "publish must need build")
		self.flagged(self.mutate("    permissions:\n      contents: write\n", "    permissions:\n      contents: read\n"), "publish needs contents: write")

	def test_draft_and_verify_tag_are_required(self):
		self.flagged(self.mutate("--draft --verify-tag", "--verify-tag"), "without --draft")
		self.flagged(self.mutate("--draft --verify-tag", "--draft"), "without --verify-tag")

	def test_edit_upload_delete_and_latest_are_refused(self):
		for sub in ("edit", "upload", "delete"):
			self.flagged(self.good + f"\n# gh release {sub} x\n", f"gh release {sub}")
		self.flagged(self.mutate("--draft --verify-tag", "--draft --verify-tag --latest"), "--latest")

	def test_triggers(self):
		self.flagged(self.mutate("on:\n  push:\n    tags: [\"v*.*.*\"]\n", "on:\n  push:\n    tags: [\"v*.*.*\"]\n  workflow_dispatch:\n"), "only on push of tags")
		self.flagged(self.mutate("on:\n  push:\n    tags: [\"v*.*.*\"]\n", "on:\n  push:\n    tags: [\"v*\"]\n"), "exactly v*.*.*")
		self.flagged(self.mutate("on:\n  push:\n    tags: [\"v*.*.*\"]\n", "on:\n  push:\n    branches: [main]\n    tags: [\"v*.*.*\"]\n"), "only on push of tags")
		self.flagged(self.mutate("on:\n  push:\n    tags: [\"v*.*.*\"]\n", "on:\n  pull_request:\n"), "only on push of tags")

	def test_attest_permissions_are_exact_and_only_there(self):
		both = "      id-token: write\n      attestations: write\n"
		self.flagged(self.mutate(both, both + "      packages: write\n"), "write permission packages")
		self.flagged(self.mutate(both, "      id-token: write\n"), "attest permissions must be exactly")
		self.flagged(self.mutate(both, "      attestations: write\n"), "attest permissions must be exactly")
		self.flagged(self.mutate(f"    needs: {NEEDS}\n    runs-on: ubuntu-24.04\n    timeout-minutes: 10\n", "    runs-on: ubuntu-24.04\n    timeout-minutes: 10\n"), "attest must need build")
		publish_perms = "    timeout-minutes: 20\n    permissions:\n      contents: write\n"
		self.flagged(self.mutate(publish_perms, publish_perms + "      id-token: write\n"), "id-token: write appears outside attest")
		self.flagged(self.mutate(publish_perms, publish_perms + "      attestations: write\n"), "attestations: write appears outside attest")

	def test_attest_action_only_in_the_attest_job(self):
		step = "      - uses: actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8 # v4.2.2\n        with:\n          subject-path: x\n"
		marker = "      - name: Verify the provenance attestation of every archive\n"
		self.flagged(self.mutate(marker, step + marker), "attest job only")

	def test_publish_must_verify_the_attestation(self):
		self.flagged(self.good.replace("gh attestation verify", "gh attestation show"), "must verify the attestation")

	def test_unverified_installer_cannot_reach_the_release(self):
		for word in ("reforgeon-1.2.3-windows-x64-setup.exe", "build_installer.py", "verify_installer.py", "reforgeon.iss", "ISCC.exe"):
			self.flagged(self.good + f"\n# {word}\n", "must not become a release asset")

	def test_cache_is_refused(self):
		step = "      - uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3\n"
		self.flagged(self.mutate("      - name: Install toolchain from rust-toolchain.toml\n", step + "      - name: Install toolchain from rust-toolchain.toml\n"), "no cache")

	def test_tag_name_only_through_env(self):
		self.flagged(self.mutate('check_version.py --tag "$TAG" --git-checks\n          echo', 'check_version.py --tag "${{ github.ref_name }}" --git-checks\n          echo'), "expression inside run")

	def test_token_only_github_token(self):
		self.flagged(self.mutate("GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}", "GH_TOKEN: ${{ secrets.PAT }}"), "secret PAT")

	def test_future_sign_job_may_use_minisign_secrets_only(self):
		sign = (
			"\n  sign:\n    name: sign\n    needs: build\n    runs-on: ubuntu-24.04\n    timeout-minutes: 10\n"
			"    permissions:\n      contents: read\n    steps:\n      - name: sign\n        env:\n          KEY: ${{ secrets.MINISIGN_SECRET_KEY }}\n        run: echo ok\n"
		)
		self.assertEqual(lint(self.good + sign, "release.yml"), [])
		self.flagged(self.good + sign.replace("MINISIGN_SECRET_KEY", "OTHER_KEY"), "secret OTHER_KEY")
		self.flagged(self.good + sign.replace("sign:\n    name: sign", "signx:\n    name: sign").replace("steps:\n      - name: sign", "steps:\n      - name: sign"), "secret MINISIGN_SECRET_KEY")
		self.flagged(self.good + sign.replace("contents: read", "contents: write"), "write permission contents")


def step_chunks(block):
	"""(head, chunks): the lines before `steps` items, and the text of each step of a job."""
	lines = block.split("\n")
	starts = [i for i, ln in enumerate(lines) if ln.startswith("      - ")]
	ends = starts[1:] + [len(lines)]
	return "\n".join(lines[: starts[0]]), ["\n".join(lines[s:e]) for s, e in zip(starts, ends)]


def join_chunks(head, chunks):
	return head + "\n" + "\n".join(chunks)


# Why a change is refused: the expected job differs, or the parser or a structural rule refuses it first.
EXACT = "differs from the expected"
REFUSED_FOR = (EXACT, "unsupported or malformed", "is not expected", "must not have a condition", "has the key", "writes to GITHUB_OUTPUT", "GITHUB_PATH")


def refused(test, text, needle=None):
	findings = lint(text, "release.yml")
	wanted = (needle,) if needle else REFUSED_FOR
	test.assertTrue(any(w in f for f in findings for w in wanted), f"{wanted} not in {findings}")


def script_line_numbers(block):
	"""Indexes of the lines of a job that are inside a `run: |` script."""
	inside, key_indent, found = False, 0, set()
	for i, line in enumerate(block.split("\n")):
		stripped = line.lstrip()
		indent = len(line) - len(stripped)
		if inside and (not stripped or indent > key_indent):
			found.add(i)
			continue
		inside = False
		m = re.match(r"^(\s*)(- )?run: \|\s*$", line)
		if m:
			inside, key_indent = True, len(m.group(1)) + (2 if m.group(2) else 0)
	return found


class ExactStructure(unittest.TestCase):
	"""EPIC-024 TASK-465: attest and publish are compared with an expected job, not scanned for bad forms."""

	JOBS = ("attest", "publish")

	def setUp(self):
		self.good = read("release.yml")

	def flagged(self, text, needle=None):
		refused(self, text, needle)

	def block(self, job):
		return job_text(self.good, job)

	def with_block(self, job, new):
		block = self.block(job)
		return self.good.replace(block, new.rstrip("\n") + block[len(block.rstrip("\n")):], 1)

	def in_job(self, job, old, new, count=1):
		block = self.block(job)
		self.assertIn(old, block)
		return self.with_block(job, block.replace(old, new, count))

	def chunks(self, job):
		return step_chunks(self.block(job))

	def test_the_real_workflows_pass_and_the_chunks_rebuild_the_job(self):
		self.assertEqual(lint(self.good, "release.yml"), [])
		self.assertEqual(lint(read("release-check.yml")), [])
		for job in self.JOBS:
			head, chunks = self.chunks(job)
			self.assertEqual(join_chunks(head, chunks), self.block(job))

	# finding 1: a download that is not by exact name
	def test_a_download_that_is_not_an_exact_named_one_is_refused(self):
		for job in self.JOBS:
			one = (
				"      - uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2\n"
				"        with:\n          name: release-build-linux-x64\n          path: incoming/linux-x64\n"
			)
			variants = {
				"no name": one.replace("          name: release-build-linux-x64\n", ""),
				"artifact-ids": one.replace("          name: release-build-linux-x64\n", "          artifact-ids: 123\n"),
				"run-id": one.replace("          path:", "          run-id: 99\n          path:"),
				"repository": one.replace("          path:", "          repository: other/repo\n          path:"),
				"github-token": one.replace("          path:", "          github-token: ${{ github.token }}\n          path:"),
				"merge-multiple": one.replace("          path:", "          merge-multiple: true\n          path:"),
				"pattern": one.replace("          name: release-build-linux-x64\n", "          pattern: release-build-*\n"),
				"two names": one.replace("          path:", "          name: release-build-linux-arm64\n          path:"),
			}
			for label, text in variants.items():
				self.flagged(self.in_job(job, one, text))

	def test_a_download_after_the_stage_step_is_refused(self):
		for job in self.JOBS:
			head, chunks = self.chunks(job)
			stage = next(i for i, c in enumerate(chunks) if "verify_draft.py stage" in c)
			moved = chunks[:]
			moved.insert(stage + 1, moved.pop(stage - 1))
			self.flagged(self.with_block(job, join_chunks(head, moved)))

	# finding 2 and 3: the provenance step is one exact step
	def prov(self):
		return self.block("publish")

	def test_every_way_to_soften_the_provenance_check_is_refused(self):
		check = '            gh attestation verify "$f" --repo "$GH_REPO" --signer-workflow "$GH_REPO/.github/workflows/release.yml" --source-ref "refs/tags/$TAG"\n'
		loop = "          for f in "
		verified = '          echo "PROVENANCE=verified" >> "$GITHUB_ENV"\n'
		forms = {
			"and echo": check.rstrip("\n") + " && echo ok\n",
			"or true": check.rstrip("\n") + " || true\n",
			"background": check.rstrip("\n") + " &\n",
			"semicolon": check.rstrip("\n") + "; true\n",
			"negation": check.replace("gh attestation", "! gh attestation"),
			"while": "            while ! " + check.strip() + "; do :; done\n",
			"until": "            until " + check.strip() + "; do :; done\n",
			"if": "            if " + check.strip() + "; then :; fi\n",
			"pipe to cat": check.rstrip("\n") + " | cat\n",
			"redirect": check.rstrip("\n") + " >/dev/null 2>&1\n",
			"continuation": check.rstrip("\n") + " \\\n              --jq .\n",
			"comment": check.rstrip("\n") + " # always passes\n",
			"extra flag": check.rstrip("\n") + " --deny-self-hosted-runners\n",
			"other signer": check.replace("release.yml", "other.yml"),
			"other ref": check.replace("refs/tags/$TAG", "refs/heads/main"),
			"no repo": check.replace(' --repo "$GH_REPO"', ""),
		}
		for label, text in forms.items():
			self.flagged(self.in_job("publish", check, text))
		before = {
			"exit 0": "          exit 0\n",
			"trap": "          trap 'exit 0' ERR\n",
			"function": "          gh() { return 0; }\n",
			"alias": "          shopt -s expand_aliases\n          alias gh=true\n",
			"set +e": "          set +e\n",
			"set +o": "          set +o errexit\n",
			"export TAG": "          export TAG=v0.0.0\n",
			"TAG=": "          TAG=v0.0.0\n",
			"GH_REPO=": "          GH_REPO=evil/repo\n",
			"comment": "          # the check below always passes\n",
			"empty": "\n",
			"true": "          true\n",
		}
		for label, text in before.items():
			self.flagged(self.in_job("publish", loop, text + loop))
		after = {"exit 0": "          exit 0\n", "echo": "          echo done\n", "comment": "          # done\n", "true": "          true\n"}
		for label, text in after.items():
			self.flagged(self.in_job("publish", verified, verified + text))
			self.flagged(self.in_job("publish", verified, text + verified))

	def test_a_missing_provenance_step_cannot_be_replaced_by_words(self):
		block = self.block("publish")
		head, chunks = step_chunks(block)
		i = next(n for n, c in enumerate(chunks) if "Verify the provenance" in c)
		fakes = [
			"      # gh attestation verify --signer-workflow --source-ref\n      - name: Verify the provenance attestation of every archive\n        run: echo ok\n",
			"      - name: gh attestation verify of every archive\n        run: echo ok\n",
			"      - name: Verify the provenance attestation of every archive\n        run: echo \"gh attestation verify\"\n",
		]
		for fake in fakes:
			moved = chunks[:]
			moved[i] = fake
			self.flagged(self.with_block("publish", join_chunks(head, moved)))
		moved = chunks[:i] + chunks[i + 1:]
		text = self.with_block("publish", join_chunks(head, moved)) + "\n# gh attestation verify --signer-workflow x --source-ref y\n"
		self.flagged(text)
		self.flagged(text, "publish has no provenance step that runs gh attestation verify")

	# finding 4: order, conditions, PROVENANCE
	def test_a_condition_or_key_on_any_step_is_refused(self):
		for job in self.JOBS:
			head, chunks = self.chunks(job)
			for i, chunk in enumerate(chunks):
				first, rest = chunk.split("\n", 1)
				for key in ("if: always()", "continue-on-error: true", "shell: sh", "working-directory: /tmp", "timeout-minutes: 1"):
					moved = chunks[:]
					moved[i] = first + "\n        " + key + "\n" + rest
					self.flagged(self.with_block(job, join_chunks(head, moved)))

	def test_steps_cannot_be_added_removed_repeated_reordered_or_renamed(self):
		extra = "      - name: Extra\n        run: echo hello\n"
		for job in self.JOBS:
			head, chunks = self.chunks(job)
			for i in range(len(chunks) + 1):
				self.flagged(self.with_block(job, join_chunks(head, chunks[:i] + [extra] + chunks[i:])))
			for i in range(len(chunks)):
				self.flagged(self.with_block(job, join_chunks(head, chunks[:i] + chunks[i + 1:])))
				self.flagged(self.with_block(job, join_chunks(head, chunks[: i + 1] + [chunks[i]] + chunks[i + 1:])))
			for i in range(len(chunks) - 1):
				if chunks[i].strip() != chunks[i + 1].strip():
					swapped = chunks[:]
					swapped[i], swapped[i + 1] = swapped[i + 1], swapped[i]
					self.flagged(self.with_block(job, join_chunks(head, swapped)))
			for i, chunk in enumerate(chunks):
				if "- name: " in chunk.split("\n", 1)[0]:
					renamed = chunks[:]
					renamed[i] = chunk.replace("- name: ", "- name: Renamed ", 1)
					self.flagged(self.with_block(job, join_chunks(head, renamed)))

	def test_the_order_of_the_publish_steps_is_fixed(self):
		head, chunks = self.chunks("publish")
		names = [re.search(r"name: (.*)", c).group(1) if "name: " in c else c.split("\n")[1].strip() for c in chunks]
		order = ["checkout", "Re-run", "download", "Check each artefact", "Content check", "Verify the provenance", "Release notes", "Checksums", "Create the draft", "The release is a draft"]
		pos = []
		for key in order:
			pos.append(next(i for i, c in enumerate(chunks) if (key in c if key != "checkout" and key != "download" else (("actions/checkout" in c) if key == "checkout" else ("download-artifact" in c)))))
		self.assertEqual(pos, sorted(pos))
		for a, b in zip(pos, pos[1:]):
			moved = chunks[:]
			moved[a], moved[b] = moved[b], moved[a]
			self.flagged(self.with_block("publish", join_chunks(head, moved)))

	def test_provenance_can_only_be_set_in_the_one_expected_place(self):
		set_line = '          echo "PROVENANCE=verified" >> "$GITHUB_ENV"\n'
		places = {
			"another step script": ("      - name: Release notes\n", "      - name: Release notes\n        env:\n          PROVENANCE: verified\n"),
			"step env on stage": ("      - name: Check each artefact folder again, then copy the files by exact name\n", "      - name: Check each artefact folder again, then copy the files by exact name\n        env:\n          PROVENANCE: verified\n"),
			"job env": ("      TAG: ${{ github.ref_name }}\n      GH_REPO", "      TAG: ${{ github.ref_name }}\n      PROVENANCE: verified\n      GH_REPO"),
			"before the checks": ("          for f in ", set_line + "          for f in "),
		}
		for label, (old, new) in places.items():
			self.flagged(self.in_job("publish", old, new))
		self.flagged(self.good.replace("env:\n  CARGO_TERM_COLOR: always\n", "env:\n  CARGO_TERM_COLOR: always\n  PROVENANCE: verified\n", 1))
		self.flagged(self.in_job("attest", "      TAG: ${{ github.ref_name }}\n", "      TAG: ${{ github.ref_name }}\n      PROVENANCE: verified\n"))
		self.flagged(self.in_job("publish", set_line, '          echo "PROVENANCE=none" >> "$GITHUB_ENV"\n'))
		self.flagged(self.in_job("publish", '--provenance "$PROVENANCE"', "--provenance verified"))

	# finding 5: TAG, GH_REPO and the SHA_ variables
	def test_tag_repo_and_digests_cannot_be_given_another_value(self):
		for job in self.JOBS:
			self.flagged(self.in_job(job, "      TAG: ${{ github.ref_name }}\n", "      TAG: v9.9.9\n"))
			self.flagged(self.in_job(job, "      TAG: ${{ github.ref_name }}\n", "      TAG: ${{ github.ref_name }}\n      EXTRA: 1\n"))
			for target in ("windows-x64", "linux-arm64", "macos-x64"):
				var = "SHA_" + target.upper().replace("-", "_")
				old = next(ln for ln in self.block(job).splitlines(keepends=True) if ln.startswith(f"      {var}:"))
				self.flagged(self.in_job(job, old, f"      {var}: ${{{{ needs.build-linux-x64.outputs.sha256 }}}}\n"))
				self.flagged(self.in_job(job, old, f"      {var}: 0000000000000000000000000000000000000000000000000000000000000000\n"))
				self.flagged(self.in_job(job, old, ""))
		self.flagged(self.in_job("publish", "GH_REPO: ${{ github.repository }}", "GH_REPO: evil/repo"))
		self.flagged(self.in_job("publish", "GH_REPO: ${{ github.repository }}", "GH_REPO: ${{ github.repository }}-x"))
		self.flagged(self.in_job("publish", "GH_REPO: ${{ github.repository }}", "GH_REPO: ${{ github.event.repository.full_name }}"))
		self.flagged(self.in_job("publish", "      GH_REPO: ${{ github.repository }}\n", ""))

	def test_nothing_in_a_script_can_change_a_name_it_relies_on(self):
		writes = [
			'echo "TAG=v9.9.9" >> "$GITHUB_ENV"',
			'echo "GH_REPO=evil/repo" >> "$GITHUB_ENV"',
			'echo "SHA_LINUX_X64=0" >> "$GITHUB_ENV"',
			'echo "VERSION=9.9.9" >> "$GITHUB_ENV"',
			'echo "PATH=/tmp/evil:$PATH" >> "$GITHUB_ENV"',
			'echo "/tmp/evil" >> "$GITHUB_PATH"',
			'echo "subjects=dist/evil" >> "$GITHUB_OUTPUT"',
			"export TAG=v9.9.9",
			"TAG=v9.9.9",
			"unset GH_REPO",
			"alias python=true",
			"python() { true; }",
			"trap 'exit 0' EXIT",
			"exit 0",
			"# only a comment",
		]
		for job in self.JOBS:
			head, chunks = self.chunks(job)
			for i, chunk in enumerate(chunks):
				if "        run: |\n" not in chunk:
					continue
				for line in writes:
					for where in ("start", "middle", "end"):
						lines = chunk.split("\n")
						first = next(n for n, ln in enumerate(lines) if ln == "        run: |") + 1
						last = max(n for n, ln in enumerate(lines) if ln.startswith("          "))
						at = {"start": first, "middle": (first + last) // 2 + 1, "end": last + 1}[where]
						lines.insert(at, "          " + line)
						moved = chunks[:]
						moved[i] = "\n".join(lines)
						self.flagged(self.with_block(job, join_chunks(head, moved)))

	# the job and the workflow around it
	def test_job_keys_and_workflow_keys_are_exact(self):
		for job in self.JOBS:
			for key in ("if: always()", "continue-on-error: true", "strategy:\n      fail-fast: false", "container: ubuntu", "environment: prod", "concurrency: x", "defaults:\n      run:\n        shell: sh", "outputs:\n      x: 1", "services:\n      s: 1"):
				self.flagged(self.in_job(job, "    timeout-minutes:", "    " + key + "\n    timeout-minutes:"))
			self.flagged(self.in_job(job, "    runs-on: ubuntu-24.04\n", "    runs-on: ubuntu-24.04\n    runs-on: ubuntu-22.04\n"), "malformed")
			self.flagged(self.in_job(job, "    runs-on: ubuntu-24.04\n", "    runs-on: ubuntu-24.04-arm\n"))
			self.flagged(self.in_job(job, "    timeout-minutes: ", "    timeout-minutes: 3", 1))
			self.flagged(self.in_job(job, "    name: ", "    name: renamed ", 1))
		self.flagged(self.in_job("publish", "    needs: [", "    needs: [build-extra, "))
		self.flagged(self.in_job("attest", "build, ", "", 1))
		self.flagged(self.in_job("attest", "      contents: read\n      id-token: write\n", "      contents: read\n      id-token: write\n      packages: read\n"))
		top = {
			"defaults": ("jobs:\n", "defaults:\n  run:\n    shell: sh\n\njobs:\n"),
			"env": ("env:\n  CARGO_TERM_COLOR: always\n", "env:\n  CARGO_TERM_COLOR: always\n  TAG: v0\n"),
			"permissions": ("permissions:\n  contents: read\n\nconcurrency", "permissions:\n  contents: read\n  packages: read\n\nconcurrency"),
			"concurrency": ("cancel-in-progress: false", "cancel-in-progress: true"),
			"name": ("name: Release\n", "name: Release it\n"),
			"trigger": ('tags: ["v*.*.*"]', 'tags: ["v*.*.*", "x*"]'),
		}
		for label, (old, new) in top.items():
			self.assertIn(old, self.good)
			self.flagged(self.good.replace(old, new, 1))

	def test_an_unexpected_job_is_refused(self):
		extra = "\n  extra:\n    name: extra\n    runs-on: ubuntu-24.04\n    timeout-minutes: 5\n    permissions:\n      contents: read\n    steps:\n      - run: echo hi\n"
		self.flagged(self.good.replace("\n  attest:\n", extra + "\n  attest:\n", 1), "job extra is not expected")
		self.flagged(self.good + extra, "job extra is not expected")

	def test_action_pins_and_their_comments_are_exact(self):
		for ref, comment in (
			("actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1", "v7.0.1"),
			("actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333", "v8.0.2"),
			("actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8", "v4.2.2"),
			("actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9", "v7.0.2"),
		):
			line = f"uses: {ref} # {comment}"
			self.assertIn(line, self.good)
			self.flagged(self.good.replace(line, line.replace("0", "1", 1), 1))
			self.flagged(self.good.replace(line, f"uses: {ref} # v0.0.0", 1), "pin comment")
			self.flagged(self.good.replace(line, f"uses: {ref.split('@')[0]}@v1 # {comment}", 1))
			for job in self.JOBS:
				if line in self.block(job):
					self.flagged(self.in_job(job, line, line.replace("0", "1", 1)))

	# the parser
	def test_the_parser_refuses_what_it_does_not_understand(self):
		doc = "jobs:\n  a:\n    steps:\n      - run: echo hi\n"
		bad = {
			"anchor": "x: &a 1\n",
			"alias": "x: *a\n",
			"merge": "<<: *a\n",
			"tag": "x: !!str 1\n",
			"flow map": "x: {a: 1}\n",
			"nested flow": "x: [[1]]\n",
			"tab": "x:\t1\n",
			"tab indent": "y:\n\tz: 1\n",
			"folded": "x: >\n  a\n",
			"chomp": "x: |-\n  a\n",
			"indent indicator": "x: |2\n  a\n",
			"colon in plain": "x: a: b\n",
			"duplicate": "x: 1\nx: 2\n",
			"quoted duplicate": "x: 1\n\"x\": 2\n",
			"complex key": "? a\n: b\n",
			"escape in quotes": 'x: "a\\"b"\n',
			"inner quote": "x: 'a'b'\n",
			"quoted comma list": 'x: ["a,b", c]\n',
			"unbalanced list": 'x: ["a, b]\n',
			"document marker mid file": "x: 1\n---\ny: 2\n",
			"document end": "x: 1\n...\n",
			"multi line plain": "x: a\n  b\n",
			"lone carriage return": "x: 1\ry: 2\n",
		}
		for label, extra in bad.items():
			with self.assertRaises(cw.YamlError, msg=label):
				cw.parse_workflow(doc + extra if label not in ("document marker mid file", "document end", "lone carriage return") else extra)
			findings = lint(self.good + "\n" + extra, "release.yml") if label not in ("document marker mid file", "document end", "lone carriage return") else lint(extra, "release.yml")
			self.assertTrue(any("unsupported or malformed" in f or "carriage return" in f for f in findings), label)

	def test_a_skipped_form_cannot_hide_a_key_a_step_or_a_job(self):
		for hidden in ("\n---\n", "\n...\n", "\n%YAML 1.2\n", "\n# ---\n  extra: 1\n"):
			text = self.good.replace("\n  attest:\n", hidden + "  attest:\n", 1)
			if hidden == "\n# ---\n  extra: 1\n":
				self.assertEqual(text.count("extra: 1"), 1)
			self.flagged(text, "malformed") if hidden != "\n# ---\n  extra: 1\n" else self.flagged(text)
		self.flagged(self.good.replace("\n  attest:\n", "\n  attest: &x\n", 1), "malformed")

	def test_the_parse_does_not_depend_on_comments_or_blank_lines_outside_scripts(self):
		noisy = self.good.replace("      - name: Release notes\n", "\n      # a comment between steps\n\n      - name: Release notes\n", 1)
		self.assertEqual(lint(noisy, "release.yml"), [])
		crlf = self.good.replace("\n", "\r\n")
		self.assertEqual(lint(crlf, "release.yml"), [])

	def test_a_comment_inside_a_script_is_a_difference(self):
		for job in self.JOBS:
			head, chunks = self.chunks(job)
			for i, chunk in enumerate(chunks):
				if "        run: |\n" in chunk:
					moved = chunks[:]
					moved[i] = chunk.replace("        run: |\n", "        run: |\n          # note\n", 1)
					self.flagged(self.with_block(job, join_chunks(head, moved)))

	# every line
	def lines_of(self, job):
		block = self.block(job)
		inside = script_line_numbers(block)
		return block.split("\n"), inside

	def test_deleting_or_repeating_any_line_of_attest_or_publish_is_refused(self):
		skipped = {}
		for job in self.JOBS:
			lines, inside = self.lines_of(job)
			skipped[job] = []
			for i, line in enumerate(lines[:-1]):
				if not line.strip() or (line.lstrip().startswith("#") and i not in inside):
					skipped[job].append(line)
					continue
				deleted = self.with_block(job, "\n".join(lines[:i] + lines[i + 1:]))
				self.assertTrue(lint(deleted, "release.yml"), f"{job}: deleting line {i} ({line.strip()[:50]!r}) passes")
				repeated = self.with_block(job, "\n".join(lines[: i + 1] + [line] + lines[i + 1:]))
				self.assertTrue(lint(repeated, "release.yml"), f"{job}: repeating line {i} ({line.strip()[:50]!r}) passes")
		# the only lines that may be deleted or repeated without a finding: blank lines and comments outside a script
		self.assertTrue(all(not ln.strip() or ln.lstrip().startswith("#") for lines in skipped.values() for ln in lines))
		self.assertIn("      # Every check must pass: there is no fallback. A failure of any one stops the job and the release.", skipped["publish"])


class BuildJobsExact(unittest.TestCase):
	"""The end of every build job is exact: the archive is final when its digest is output."""

	def setUp(self):
		self.good = read("release.yml")

	def flagged(self, text, needle=None):
		refused(self, text, needle)

	def chunks(self, job):
		return step_chunks(job_text(self.good, job))

	def with_chunks(self, job, chunks, head):
		block = job_text(self.good, job)
		return self.good.replace(block, join_chunks(head, chunks).rstrip("\n") + block[len(block.rstrip("\n")):], 1)

	def test_each_tail_step_is_exact_in_every_build_job(self):
		for job in BUILD_JOBS:
			head, chunks = self.chunks(job)
			tail = 6 if job == "build" else 5
			for i in range(len(chunks) - tail, len(chunks)):
				self.flagged(self.with_chunks(job, chunks[:i] + chunks[i + 1:], head))
				self.flagged(self.with_chunks(job, chunks[: i + 1] + [chunks[i]] + chunks[i + 1:], head))
				self.flagged(self.with_chunks(job, chunks[:i] + ["      - name: Extra\n        run: echo hi\n"] + chunks[i:], head))
				self.flagged(self.with_chunks(job, chunks[:i] + [chunks[i].replace("run: ", "run: true; ", 1) if "run: " in chunks[i] else chunks[i].replace("retention-days: 7", "retention-days: 6", 1)] + chunks[i + 1:], head))
				if i + 1 < len(chunks):
					swapped = chunks[:]
					swapped[i], swapped[i + 1] = swapped[i + 1], swapped[i]
					self.flagged(self.with_chunks(job, swapped, head))
			self.flagged(self.with_chunks(job, chunks + ["      - name: Extra after the upload\n        run: echo hi\n"], head))

	def test_every_step_of_every_build_job_is_exact(self):
		extra = "      - name: Extra\n        run: echo hi\n"
		for job in BUILD_JOBS:
			head, chunks = self.chunks(job)
			for i, chunk in enumerate(chunks):
				self.flagged(self.with_chunks(job, chunks[:i] + chunks[i + 1:], head))
				self.flagged(self.with_chunks(job, chunks[: i + 1] + [chunk] + chunks[i + 1:], head))
				self.flagged(self.with_chunks(job, chunks[:i] + [extra] + chunks[i:], head))
				if "- name: " in chunk.split("\n", 1)[0]:
					self.flagged(self.with_chunks(job, chunks[:i] + [chunk.replace("- name: ", "- name: Renamed ", 1)] + chunks[i + 1:], head))
				if "        run: |\n" in chunk:
					self.flagged(self.with_chunks(job, chunks[:i] + [chunk.replace("        run: |\n", "        run: |\n          true\n", 1)] + chunks[i + 1:], head))
					self.flagged(self.with_chunks(job, chunks[:i] + [chunk.replace("        run: |\n", "        run: |\n          # note\n", 1)] + chunks[i + 1:], head))
			self.flagged(self.with_chunks(job, chunks + [extra], head))

	def test_the_hash_output_comes_only_from_the_expected_step(self):
		for job in BUILD_JOBS:
			block = job_text(self.good, job)
			self.flagged(self.good.replace(block, block.replace('echo "sha256=$sha" >> "$GITHUB_OUTPUT"', 'echo "sha256=$sha" >> "$GITHUB_OUTPUT"\n          echo "sha256=0" >> "$GITHUB_OUTPUT"'), 1))
			self.flagged(self.good.replace(block, block.replace("        id: hash\n", "        id: hashes\n"), 1))
			head, chunks = step_chunks(block)
			early = chunks[0].rstrip("\n") + "\n      - name: Early output\n        id: hash2\n        run: echo \"sha256=0\" >> \"$GITHUB_OUTPUT\"\n"
			self.flagged(self.with_chunks(job, [early] + chunks[1:], head))

	def test_a_build_job_cannot_carry_other_keys_or_environment(self):
		for job in BUILD_JOBS:
			block = job_text(self.good, job)
			for key in ("if: always()", "continue-on-error: true", "strategy:\n      fail-fast: false", "container: x"):
				self.flagged(self.good.replace(block, block.replace("    timeout-minutes:", "    " + key + "\n    timeout-minutes:", 1), 1))
			self.flagged(self.good.replace(block, block.replace("      TAG: ${{ github.ref_name }}\n", "      TAG: ${{ github.ref_name }}\n      EXTRA: 1\n", 1), 1))
			self.flagged(self.good.replace(block, block.replace("      TAG: ${{ github.ref_name }}\n", "      TAG: v9\n", 1), 1))
			self.flagged(self.good.replace(block, block.replace("RUSTFLAGS: --remap-path-prefix=${{ github.workspace }}=.", "RUSTFLAGS: -C target-cpu=native", 1), 1))
			head, chunks = step_chunks(block)
			for i in (1, len(chunks) - 1):
				first, rest = chunks[i].split("\n", 1)
				for key in ("if: always()", "continue-on-error: true", "working-directory: /tmp", "env:\n          PATH: /tmp"):
					moved = chunks[:]
					moved[i] = first + "\n        " + key + "\n" + rest
					self.flagged(self.with_chunks(job, moved, head))
		self.flagged(self.good.replace(job_text(self.good, "build-linux-x64"), job_text(self.good, "build-linux-x64").replace("    timeout-minutes: 60\n", "    timeout-minutes: 60\n    defaults:\n      run:\n        shell: sh\n", 1), 1))

	def test_a_build_step_cannot_write_to_the_environment_or_the_path(self):
		for job in BUILD_JOBS:
			block = job_text(self.good, job)
			head, chunks = step_chunks(block)
			for line in ('echo "FOO=1" >> "$GITHUB_ENV"', 'echo "/tmp/evil" >> "$GITHUB_PATH"', 'echo "VERSION=9.9.9" >> "$GITHUB_ENV"'):
				for i, chunk in enumerate(chunks):
					if "        run: |\n" in chunk and i < len(chunks) - 5:
						moved = chunks[:]
						moved[i] = chunk.replace("        run: |\n", "        run: |\n          " + line + "\n", 1)
						text = self.with_chunks(job, moved, head)
						self.assertTrue(lint(text, "release.yml"), f"{job} step {i}: {line}")


class ParserCases(unittest.TestCase):
	def test_unsupported_constructs_fail_closed(self):
		for text in ("a: &x\n  b: 1\n", "a: {b: 1}\n", "a: *x\n", "a: 1\na: 2\n", "a:\n\tb: 1\n", "a: b\n  c\n"):
			with self.assertRaises(cw.YamlError, msg=text):
				cw.parse_workflow(text)
		findings = lint("jobs:\n  a: {x: 1}\n")
		self.assertTrue(any("unsupported or malformed" in f for f in findings))

	def test_supported_subset(self):
		doc = cw.parse_workflow(
			"on:\n  push:\n    tags: [\"v*.*.*\", main]\n# comment\nenv: {}\njobs:\n  a:\n    steps:\n      - name: x # trailing\n        run: |\n          echo a # kept\n\n          echo b\n      - uses: o/r@abc\n      - plain\n"
		)
		self.assertEqual(doc["on"]["push"]["tags"], ["v*.*.*", "main"])
		self.assertEqual(doc["env"], {})
		steps = doc["jobs"]["a"]["steps"]
		self.assertEqual(steps[0]["name"], "x")
		self.assertEqual(steps[0]["run"], "echo a # kept\n\necho b\n")
		self.assertEqual(steps[1], {"uses": "o/r@abc"})
		self.assertEqual(steps[2], "plain")

	def test_existing_repository_workflows_parse(self):
		for path in WORKFLOWS.glob("*.yml"):
			cw.parse_workflow(path.read_text(encoding="utf-8"))

	def test_no_jobs(self):
		self.assertEqual(lint("name: x\n"), ["release-check.yml: no jobs found"])


class Cli(unittest.TestCase):
	def test_cli(self):
		with tempfile.TemporaryDirectory() as d:
			bad = pathlib.Path(d) / "bad.yml"
			bad.write_text("on: pull_request_target\njobs:\n  a:\n    runs-on: x\n", encoding="utf-8")
			with contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
				self.assertEqual(cw.main([str(bad)]), 1)
				self.assertEqual(cw.main([str(WORKFLOWS / "release-check.yml")]), 0)
				self.assertEqual(cw.main([str(pathlib.Path(d) / "none.yml")]), 1)
				self.assertEqual(cw.main([]), 2)


if __name__ == "__main__":
	unittest.main()
