# EPIC-028: Rename technical identifiers to reforgeon

## Summary

- Renames every technical identifier that still carries the old project name: crates become `reforgeon-*`, the programs become `reforgeon` and `reforgeon-app`, and the data directory, release assets, installer, update manifest, user agent and environment variables use `reforgeon`. Decided by [ADR-0019](../adrs/0019-technical-identifiers.md).
- It is the **first epic of the new queue**. Nothing else starts until it is integrated, so that no new work is written with the old names and no open branch has to be rebased across it twice.
- The change is mechanical. No behaviour, file format or public contract changes, except the one-time data-directory migration.
- Published versions, their assets, the changelog history and the engine fork keep their names.
- Size at planning time: the crate names appear about 1,900 times in 325 files, and the literal `ps2-reforge` in about 65 files (counted with `git grep` on 2026-11-28).

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-028` |
| Name | Rename technical identifiers to reforgeon |
| Phase | M-A (first step) |
| Milestone | M-A |
| Priority | P0 |
| Size | M |
| Owner role | Platform and infrastructure, one senior alone in the repository |
| Status | `TASK-550` to `TASK-566` integrated (`b5345ab`, with the Unix lint fix `eb92756`); `TASK-568` is open; `TASK-567` is open, belongs to the maintainer and comes after `TASK-568` |
| Depends on | An empty queue: every open branch integrated or parked by the orchestrator |
| Crates touched | All crates, `extensions/gh3`, `tools/`, `.github/`, `site/`, `docs/`, root files |
| Branch | `epic/028-rename-reforgeon` from the active release branch |
| Target release | the next minor version |
| Wave | alone |
| Task identifier block | `TASK-550` to `TASK-569` |

## 2. Objective

After this epic, `git grep` finds the old names only where an allow-list says they must stay (history, published versions, the engine fork), every crate and program is named `reforgeon*`, and a user who starts the new version with an existing data directory keeps all data.

## 3. Value

A data directory named after one console would hold other consoles' games (ADR-0015). Doing the rename before the new work starts is the cheapest moment.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0019 decision table and rules 1 to 7 | All tasks | `ADR-0019` | `SDD-000` (names), `SDD-040` (layout) |
| `TD-013` | Closed by `TASK-565` | `ADR-0019` | none |

## 5. Scope and out of scope

### 5.1 In scope

- Crate directories, package names, library names, imports and binary names.
- The data directory name and its migration; `doctor` output for the old directory.
- Environment variables `REFORGE_*` to `REFORGEON_*`, with the old names read for one minor version and a warning.
- Release tooling, asset names, installer identity, macOS bundle name, update manifest product and trusted comments, user agent.
- Workflows, the site's technical strings, and every document that names an identifier.

### 5.2 Out of scope

- Any behaviour change, refactor or dependency change.
- The displayed name (already REFORGEON) and the logos.
- The engine fork repository, its tags and its published snapshot (ADR-0014 section 7).
- The bundle identifier, until the maintainer answers question Q-3 of EPIC-024; the task uses the recommended value behind one constant and records it as Proposed.
- The licence switch (EPIC-026).

### 5.3 File scope

- The whole repository, including the root `Cargo.toml` and `Cargo.lock`, by exception to the usual rule: this epic runs alone.
- `CHANGELOG.md` sections of published versions and `docs/research/` are not edited.

## 6. Design

1. **Order of commits.** Shared definitions first, then crates one at a time from the leaves (`disc`, `analysis`) to the roots (`cli`, `app`), then programs, data directory, environment variables, tooling, workflows, site and documents. Every commit builds and passes its crate tests.
2. **Moves are moves.** Directories are renamed with `git mv`, with no content change in the same commit beyond the package name, so that review can rely on rename detection.
3. **Data directory.** One function in `reforgeon-core` resolves the directory for both programs (it also removes the duplication between the command line and the launcher). On first start: if the new directory is missing and the old one exists, rename it. If the rename fails, keep using the old one and report why. If both exist, use the new one and let `doctor` report the old one. Never copy, never delete.
4. **Environment variables.** One helper reads `REFORGEON_X` and falls back to `REFORGE_X` with a warning event. The fallback has a removal note with the version.
5. **Allow-list.** `tools/release/old_names_allowlist.toml` lists the paths and patterns where the old names must stay. The check fails on any other occurrence.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| Crate names | `reforgeon-disc`, `reforgeon-analysis`, `reforgeon-engine`, `reforgeon-core`, `reforgeon-cli`, `reforgeon-app`, `reforgeon-oracle` |
| Programs | `reforgeon`, `reforgeon-app` |
| Data directory | `reforgeon` under the per-user data location of each system |
| Environment variables | `REFORGEON_OFFLINE`, `REFORGEON_DATA_DIR`, `REFORGEON_LOG`, `REFORGEON_SETTINGS_SNAPSHOT`, `REFORGEON_REDUCED_MOTION`, `REFORGEON_BLESS_GOLDEN` |
| Release assets | `reforgeon-<version>-<system>-<cpu>-<kind>` |
| `reforgeon_core::data_dir::resolve` | New: the single resolver, returning the directory and a migration outcome |

Stored file formats and `schema_version` values do not change.

## 8. Tasks

Commit trailer: `Refs: EPIC-028 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-550` | Add the old-names check and its allow-list; it fails today | `tools/release/check_old_names.py`, `tools/release/old_names_allowlist.toml`, `tools/release/tests/test_check_old_names.py` | `python -I -m unittest discover -s tools/release/tests -p "test_check_old_names.py"` | Tests pass; the check run on the tree exits non-zero and prints a count |
| `TASK-551` | Update the canonical names in the shared definitions | `docs/sdds/000-shared-definitions.md` | `git grep -c "reforgeon-core" docs/sdds/000-shared-definitions.md` | Non-zero; markdownlint clean |
| `TASK-552` | Rename `reforge-disc` and `reforge-analysis` | `crates/`, dependants' manifests and imports, `Cargo.lock` | `cargo test -p reforgeon-disc -p reforgeon-analysis` | Same test counts as before the commit |
| `TASK-553` | Rename `reforge-engine` and `reforge-oracle` | same pattern | `cargo test -p reforgeon-engine -p reforgeon-oracle` | Same test counts |
| `TASK-554` | Rename `reforge-core` | same pattern, `extensions/gh3` manifests | `cargo test -p reforgeon-core` and `cargo test --manifest-path extensions/gh3/Cargo.toml` | Same test counts |
| `TASK-555` | Rename `reforge-cli` and the program `reforge` | crate, binary name, help text, tests that spawn the program | `cargo test -p reforgeon-cli` | Same test counts; `cargo run -p reforgeon-cli -- --version` prints `reforgeon` |
| `TASK-556` | Rename `reforge-app` | crate, binary name, lint table test | `cargo test -p reforgeon-app` | Same test counts |
| `TASK-557` | Single data-directory resolver with migration, used by both programs | `crates/reforgeon-core/src/data_dir.rs`, callers in cli and app | `cargo test -p reforgeon-core data_dir` | Tests for: old only, new only, both, rename refused, explicit `REFORGEON_DATA_DIR` |
| `TASK-558` | `doctor` reports a leftover old directory | `crates/reforgeon-core/src/doctor*` | `cargo test -p reforgeon-core doctor` | A check with a stable code appears only when the old directory exists |
| `TASK-559` | Environment variables with fallback and warning | one helper in `reforgeon-core`, callers | `cargo test --workspace env_fallback` | New name wins; old name works and emits one warning |
| `TASK-560` | Release tooling and asset names | `tools/release/**` | `python -I -m unittest discover -s tools/release/tests` | All tests pass on the two supported Python versions |
| `TASK-561` | Installer, macOS bundle and update manifest names | `tools/release/installer/`, `tools/release/macos/`, `tools/release/gen_update_manifest.py` | `python -I tools/release/check_workflows.py` and the installer tests | Exit 0 |
| `TASK-562` | Decide and implement the update compatibility asset of ADR-0019 rule 5 | `docs/release/update-design.md`, release tooling | A test that reads a manifest under the old asset name, or a recorded "not needed: no published version contains the updater" | One of the two, with evidence |
| `TASK-563` | Workflows | `.github/workflows/*.yml` | `python -I tools/release/check_workflows.py` | Exit 0; CI green on the branch |
| `TASK-564` | Site technical strings and download names | `site/` | the site's own check scripts | Exit 0 |
| `TASK-565` | Documents, rules, agent files and `TD-013` | `docs/**` except research and published changelog sections, `.agents/`, `.claude/`, `AGENTS.md`, `README.md`, `CONTRIBUTING.md` | markdownlint | 0 errors |
| `TASK-566` | The old-names check passes and joins `task check` and CI | `Taskfile.yml`, `ci.yml` | `python -I tools/release/check_old_names.py` | Exit 0 with only allow-listed occurrences |
| `TASK-567` | Manual: the maintainer starts the new build on a machine with an existing data directory | none | Checklist in `docs/release/` | Library, settings and saves present after the migration |

| `TASK-568` | The migration marks every engine as not prepared (maintainer decision on the prepared engine item of `TD-032`) | `crates/reforgeon-core/src/data_dir.rs`; the migration text of SDD-000 and SDD-040; `TD-032` | `cargo test -p reforgeon-core data_dir` | The tests of section 8.1 pass, and they fail without the change |

`TASK-569` is spare.

### 8.1 `TASK-568`: prepare the engine again after the migration

The folders of a prepared engine hold absolute paths of the old directory. Without its preparation record an engine is not prepared, and `engine prepare` then replaces the whole engine directory, in its final location, from the verified downloads. It can do that offline when they are all in the cache.

1. Before the rename, the marker in the old directory gets the list of the prepared engines: the name of each directory directly under `engine/` that has a preparation record, and the SHA-256 of that record. A marker that an earlier attempt left is replaced. The list does not change after the rename. After the rename and before the marker is removed, under the same lock, the step sets aside (renames) the record of each listed engine. It touches no other file of the user: no downloads, builds, saves, cards, backups or disc copies.
2. If `engine/`, an engine directory or a record is a link, a reparse point or unreadable, the engine could still count as prepared after the migration. Nothing is renamed then: the old directory keeps being used and the reason is reported. A link that appears after the rename is not followed and is a failure under rule 4. Nothing outside the data directory is ever changed.
3. A crash at any point is finished by the next start.
4. If a record cannot be changed (also while a job holds a lock in the data directory), the marker stays and the next start tries again. The notice says so, and says not to build before that. If the list in the marker cannot be used, nothing is reset, and the marker stays while any engine has a record.
5. An engine that the user prepares after the migration is never reset by a later start, also when the marker stays for another reason (for example an unreadable library file). A record is set aside only while its content is the listed one; file times and sizes are never used. A new record differs because it holds the second in which the engine was prepared.
6. While the marker is there and a listed engine was reset and not prepared again, the notice of every start tells the user to prepare the engine again before the next build, and that games built before may have to be built again. This includes the start that finishes the migration and a start after a crash. It repeats no path. Without the notice, build and run still refuse an engine without its record.
7. An explicit data directory, a kept old directory and a leftover old directory change nothing.
8. When the migration is undone by hand (the directory gets its old name back), the engine stays not prepared: prepare it again with the old version. A marker that is still there is ignored by the old version and replaced by the next migration.

Preparing an engine again removes its directory, with the runners that were built in place in it. The task first lists everything that can be stored there. If user data that cannot be made again can be there (for example a save that the game writes next to its files), the task stops and reports it, and nothing is implemented.

Result of that check, from the source of the pinned engine and of the tags of this repository: the engine crate of every published version, v0.1.0 to v0.6.0, passes `--memcard` to the runner and refuses a card outside `<data>/games/<GameId>/saves/` (`confine_memory_card`). The core of v0.2.0 to v0.6.0 builds that card path from `saves_dir`, `games/<GameId>/saves/card.ps2`; v0.1.0 has no run command in the core. Only v0.5.0 and v0.6.0 carry a real pin (the pinned engine commit of this repository): v0.1.0 to v0.4.0 shipped an empty pin set and could not prepare a real engine, so no real engine folder or runner exists from them. With that card, the runner keeps its save states, reports, logs, recordings, key settings, card backups and damaged cards next to that card, outside the engine directory. In the game folder it writes only what building or playing makes again: recorded vector programs, the list of drawing pipelines, live-compiled libraries, discovered entries and overlays. A build stays in the engine directory only when its output could not be moved. The disc name there is a link or a copy of the private disc copy. A runner built before the migration and moved to `builds/` holds the compiler path of the old directory (compiled in); it is tried first, is missing after the rename, and the runner then falls back to the `PATH`, which a run fills with the tool folders of the prepared engine (`docs/engine/export-smoke.md` section 5). From the source, a build can therefore run again once the engine is prepared again, and only a build made in place has to be built again; nobody ran an old runner after a move, so `TASK-567` checks one (step 7g).

A shared parent directory that other users can write to is not supported.

## 9. Test strategy

- The existing suite is the main safety net: the count of tests per crate is recorded before `TASK-552` and compared after `TASK-556`.
- New tests only for the migration, the environment fallback and the old-names check.
- Migration tests use temporary directories; a refused rename is simulated with a directory that holds an open handle (Windows) or a read-only parent (Unix).

## 10. Security

- The migration never follows a link out of the per-user data location and refuses a target that is a link or a reparse point, with the same screening the core uses for user paths.
- No data leaves the machine. The old directory is never deleted.

## 11. Performance

No budget. The migration is one rename.

## 12. Cross-platform

The data location differs per system (`LOCALAPPDATA`, `~/Library/Application Support`, `XDG_DATA_HOME` or `~/.local/share`). Migration tests run on Windows and Linux in CI; macOS in its CI job. A rename across volumes cannot happen because both names share a parent.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes with unchanged counts | `cargo test --workspace` | Exit code 0; per-crate counts equal to the recorded baseline plus the new tests |
| AC-4 | Old names only where allowed | `python -I tools/release/check_old_names.py` | Exit code 0 |
| AC-5 | Release checks pass | `task release-check` | Exit code 0 |
| AC-6 | Programs carry the new name | `cargo run -p reforgeon-cli -- --version` | Output starts with `reforgeon` |
| AC-7 | Migration proven by a person | `TASK-567` checklist | Signed off by the maintainer |

## 14. Required evidence

Per-crate test counts before and after; the output of the old-names check; the list of allow-listed occurrences with the reason for each; the `TASK-567` checklist.

## 15. Definition of done

- Every task committed separately and green on its own.
- All acceptance criteria pass at the final commit.
- No behaviour change other than the migration and the environment fallback.
- The orchestrator has rebased or re-created every parked branch on top of the result.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The migration loses data | Low | Critical | Rename only; five-case test; manual check |
| A missed occurrence | Medium | Low | `TASK-550` check in CI |
| A behaviour change hidden in the mechanical diff | Medium | High | One concern per commit; equal test counts; reviewer reads only non-rename hunks |
| Conflicts with open branches | High if the queue is not empty | Medium | Dependency on an empty queue |

## 17. Stop conditions

Stop and report when: a test count changes for a reason other than a new test; a file outside the allow-list must keep an old name; a published asset or the fork would have to change; a rename needs a behaviour change to compile.

## 18. Rollback

Before a release: revert the commits in reverse order. After a release that migrated a user's directory: the previous version does not find the new directory, so the release notes of the renamed version must say how to rename it back by hand; this makes a post-release rollback unsafe and is the reason for `TASK-567`.

## 19. Parallelisation

None. This epic runs alone and first. EPIC-030 (design, no repository code) may run at the same time.

## 20. Hand-off for review

The reviewer receives this epic, the diff with rename detection, and the test-count table. Reviewers: release engineering for tooling and workflows, security for the migration. Approval applies to one commit.
