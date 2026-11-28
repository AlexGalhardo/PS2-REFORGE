# EPIC-NNN: <name of the epic>

## Summary

- Copy this file to `docs/plans/NNN-<slug>.md`, replace every placeholder, and delete these guidance bullets.
- An epic is one unit of work: one senior takes it from the first task to the hand-off, and an independent reviewer approves one specific commit. If it does not fit one senior, split it.
- Every section below is mandatory. A section that does not apply says "Not applicable" and why; it is never removed.
- Acceptance criteria and task verifications are commands with expected outcomes. "Works" is never a criterion.
- Use "shall" for requirements and "planned" for anything not yet implemented. Names come from `docs/sdds/000-shared-definitions.md`; a new name is added there first.
- Public document rules apply: English, no local paths of any machine, no disc hashes, no game content, no talk about agents outside the agent-workflow documents.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-NNN` |
| Name | |
| Phase | 0 to 9 (see the roadmap) |
| Milestone | M1a, M1b, M2 to M5, or a phase for later work |
| Priority | P0 (critical path), P1, P2 or P3 |
| Size | S (up to 1 day), M (up to 3 days), L (up to 1 week) |
| Owner role | Senior role (Rust systems, runtime, UI, platform) |
| Status | `TODO`, `IN PROGRESS (<agent>, <date>)`, `BLOCKED (<reason>)` or `DONE (<date>, <commits>)`; only the orchestrator edits this field |
| Depends on | Epic identifiers, or none |
| Crates touched | Exactly the directories the senior may edit |
| Branch | `epic/NNN-<description>` from the active release branch |
| Target release | `v0.1.0` or later |
| Wave | A, B, or later, as in the roadmap |
| Task identifier block | The `TASK-NNN` range reserved for this epic |

## 2. Objective

One paragraph: what exists after this epic that did not exist before, in terms an outside reader can check.

## 3. Value

Who benefits and which roadmap exit criterion or milestone the epic moves forward. One short paragraph.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-AREA-NNN` | One line | `ADR-NNNN` | `SDD-NNN` |

The full requirement list and its matrix are in `docs/prds/traceability.md`; this table lists only what this epic closes or partly closes, and says which part is left to other epics.

## 5. Scope and out of scope

### 5.1 In scope

- Items, each traceable to a task.

### 5.2 Out of scope

- Items that a reader might assume belong here, each with the epic that owns it or "not scheduled".

### 5.3 File scope

- The directories the senior may edit, exactly.
- Shared files: the root `Cargo.toml` is never edited. `Cargo.lock` is changed only by `cargo` when an allowed dependency is added to this epic's crate manifest, and the hand-off lists the change.
- Everything else is read-only for this epic. A change outside the file scope is a stop condition.

## 6. Design

Short description of modules, data flow and the decisions the senior shall follow. Link the SDD sections instead of repeating them. State every divergence between SDDs, PRDs and the code, and which source wins.

## 7. Public contracts

The names, signatures and serialised shapes that other epics rely on. Types and functions are listed with their crate and module path. A later epic may use only what is listed here.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command and an expected result. Commit message: Conventional Commits with the trailer `Refs: EPIC-NNN TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-NNN` | One sentence | Paths | `cargo test -p <crate> <filter>` | What the output shows |

## 9. Test strategy

Layers (unit, property, golden, integration, malformed input), the synthetic fixtures and where they are built, what is not covered and why. No retail data: fixtures are built in test code.

## 10. Security

Trust boundaries, hostile input handled, caps and limits with their values, what must never be logged or stored, and the tests that prove each defence.

## 11. Performance

Budgets with a measurement command, or "No budget at this stage" with the reason. Memory growth rules for streaming code.

## 12. Cross-platform

Behaviour differences between Windows 11 x86-64, Linux x86-64 and macOS ARM64, path and line-ending handling, and which platform the acceptance evidence comes from. No platform is claimed as supported without a real test on it.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0, no failed or ignored test added by this epic |
| AC-4 | Epic-specific criteria follow | | |

## 14. Required evidence

What the hand-off attaches: command outputs (summarised), test counts before and after, the dependency changes with exact versions, and any measurement. Evidence is metadata only.

## 15. Definition of done

- Every task committed separately, in order, each green on its own.
- Every acceptance criterion run again at the final commit and passing.
- No file outside the file scope changed (`git diff --stat` against the branch point shows only allowed paths).
- Public contracts of section 7 exist with exactly the listed names.
- Hand-off written; no background process left running.
- Documentation and CHANGELOG entry proposed in the hand-off (the orchestrator edits shared documents).

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |

## 17. Stop conditions

The senior stops and reports (reason, what was tried, options, recommendation) instead of improvising when:

- A premise of this epic is false (a cited file, function or contract does not match the repository).
- A change outside the file scope, or a dependency outside the allow-list, would be needed.
- A task still fails after three reasoned attempts at its cause.
- A test would have to be disabled, skipped or weakened to pass.
- Real game data, a network access or the third-party engine would be needed.

## 18. Rollback

How to undo the epic: the branch is discarded before integration, or the integrated commits are reverted by the orchestrator in reverse order. State anything that makes a revert unsafe (for example a stored-file schema already written to disk).

## 19. Parallelisation

Which epics run at the same time as this one and why their file scopes are disjoint; which epics wait for this one; what the orchestrator must integrate first.

## 20. Hand-off for review

The reviewer receives only: this epic, its acceptance criteria, the public contracts, the diff against the branch point and the final commit identifier. The senior's hand-off lists:

- The commits, one per task, with the verification result of each.
- Each acceptance criterion as pass or fail with the command output summary.
- The dependency changes (crate, exact version, reason) and the `Cargo.lock` note.
- Deviations from the epic with the reason, and open questions.
- What was not verified.

Review severities: BLOCKER, CRITICAL, HIGH, MEDIUM, LOW, NIT, PRE-EXISTING. Approval applies to one commit.
