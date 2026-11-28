# Definition of Ready and Definition of Done

## Summary

- Ready: a task, epic or release may start only when every item in its Ready list is true. Done: it may be closed only when every item in its Done list is true and the evidence is attached.
- Items are measurable: a command, a count, a file or a reviewer's approval of a specific commit.
- Evidence is metadata and command results. Game content, hashes of discs and private paths are never evidence.
- "Done" never includes unproven claims: a disabled test, a weakened criterion or an unrecorded gap blocks closing.
- Roadmap, epic and task files are defined in the roadmap stage; this document fixes only their entry and exit conditions.

## 1. Task

A task is small, has one goal and one independent commit.

### 1.1 Definition of Ready (task)

- [ ] It names one goal in one sentence and refers to one epic (`EPIC-NNN`) and its requirement identifiers.
- [ ] It lists the files or modules it may change; no other task is changing them in parallel without coordination.
- [ ] It states the verification command and the expected result.
- [ ] Its inputs exist: the contracts it relies on are in [SDD-000](../sdds/000-shared-definitions.md) or a referenced SDD.
- [ ] It names the test that will prove it (written first where practical).
- [ ] Any dependency it needs is in the allow-list or has maintainer approval.
- [ ] It is small enough for one session; a task that is not is split.

### 1.2 Definition of Done (task)

- [ ] The named verification command passes, and its output is recorded.
- [ ] A test covers the change and fails without it; no test was disabled, skipped or loosened.
- [ ] Format, lint (zero warnings) and the affected tests pass; no `unwrap` or `expect` on external data without a justification; no silent failure or stub.
- [ ] Any `unsafe` has a justification and a safety comment, and is absent from crates that forbid it.
- [ ] A changed contract is reflected in SDD-000 and the CHANGELOG in the same commit.
- [ ] One commit with a Conventional Commit message and `Refs: EPIC-NNN TASK-NNN`.
- [ ] `git diff --stat` shows only files in scope.
- [ ] A hand-off note lists what changed, the evidence, and any gap, in the agreed format.

## 2. Epic

### 2.1 Definition of Ready (epic)

- [ ] Phase, priority, size, dependencies and modules are stated.
- [ ] Requirements covered are listed, each traceable to an acceptance criterion.
- [ ] Scope and out-of-scope are explicit.
- [ ] Public contracts it touches are defined in the shared definitions or an SDD.
- [ ] Tasks are listed, each ready by the task checklist.
- [ ] Test strategy, security notes and performance expectations are written down.
- [ ] Stop conditions and rollback are stated.
- [ ] Its dependencies are done, or the blocker and a way around it are recorded.

### 2.2 Definition of Done (epic)

- [ ] Every task is done, and every acceptance criterion has a recorded result.
- [ ] Regression tests of earlier epics still pass.
- [ ] An independent review approved a specific commit with no open BLOCKER, CRITICAL or HIGH finding; MEDIUM and lower findings are fixed or recorded as technical debt with an owner.
- [ ] Evidence is attached: commands run, test counts, exit codes, and for compatibility epics the report with the engine reference.
- [ ] Documentation for the change is updated; the requirement-to-verification traceability row is complete.
- [ ] The CHANGELOG `[Unreleased]` section lists the change.
- [ ] New debt is in the [register](tech-debt.md).
- [ ] The epic hand-off is written, with open risks.

## 3. Release

### 3.1 Definition of Ready (release)

- [ ] A release branch `release/vX.Y.Z` exists and contains the planned epics, all done.
- [ ] No open BLOCKER or CRITICAL bug; HIGH bugs have a decision recorded.
- [ ] The branch is within the commit ceiling and the host's pull-request limits.
- [ ] The CHANGELOG `[Unreleased]` section is complete and accurate.
- [ ] The pinned engine reference and toolchain manifest are the ones to ship.

### 3.2 Definition of Done (release)

- [ ] CI passes on the release commit: format, lint, tests, docs checks, licence and advisory checks, builds for the platforms claimed.
- [ ] Each platform named as supported has a real test on that platform recorded; others are not claimed.
- [ ] A QA campaign over the phase's surfaces found no unresolved BLOCKER or CRITICAL issue (absence of findings is not proof of absence of bugs).
- [ ] The compatibility matrix and title pages match the evidence; no level is claimed without evidence.
- [ ] Workspace version, tag `vX.Y.Z` (annotated) and CHANGELOG section agree; release notes come from the changelog only.
- [ ] Artefacts contain no disc images, BIOS, game assets, generated game code or recompiled binaries; checksums are published.
- [ ] Nothing is signed or notarised without real evidence of need and eligibility.
- [ ] The tag and the release exist on the remote and were verified there.
- [ ] A release hand-off records known issues and the next version's goals.
