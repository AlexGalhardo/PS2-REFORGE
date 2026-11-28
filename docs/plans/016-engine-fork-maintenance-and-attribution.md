# EPIC-016: Engine fork maintenance and attribution

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M1a (pin), later fixes (1 First Native Execution (pin and attribution) and 3 Compatibility Expansion (fixes)). Size M, priority P1.
- Depends on: Maintainer decisions (fork location, attribution wording).
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-016` |
| Name | Engine fork maintenance and attribution |
| Phase | 1 First Native Execution (pin and attribution) and 3 Compatibility Expansion (fixes) |
| Milestone | M1a (pin), later fixes |
| Priority | P1 |
| Size | M |
| Owner role | Senior, platform and C++ (fork) |
| Status | `TODO` (not scheduled) |
| Depends on | Maintainer decisions (fork location, attribution wording) |
| Crates touched | The engine fork repository (outside this workspace); `THIRD_PARTY_NOTICES.md` and documentation in this repository |
| Target release | Before the `v0.1.0` acceptance smoke check |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Create and maintain the project's fork of the engine at the pinned commit, fix attribution first, record the pin (commit, snapshot location, archive hashes) that `reforge-engine` embeds, and run the upstream synchronisation routine.

## 3. Requirements covered (principal)

`FR-COMM-002`, `FR-COMM-004` to `FR-COMM-006`, `FR-DIST-007`, `FR-DIST-012`, `FR-VISION-012`, `FR-RECOMP-017`, `FR-UPD-005`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-016` are the complete list.

## 4. Scope

### 4.1 In scope

- Fork creation, licence and attribution files, pin record for the snapshot and toolchain
- Fix landing process and upstream contribution policy (case by case, with maintainer approval)

### 4.2 Out of scope

- Engine behaviour changes for specific titles (later fork fixes)
- Distribution packaging (`EPIC-017`)

## 5. Dependencies

Maintainer decisions (fork location, attribution wording).

## 6. Why it is not scheduled yet

- It needs decisions that belong to the maintainers: the fork's location and name, the attribution text, and approval of any contact with the upstream project (ADR-0007).
- It works in another repository, so it is not a task for the workspace seniors. Its output (the real pin) is roadmap blocker B-1: until it exists, `reforge engine prepare` cannot prepare a real engine.
- It should be the maintainers' first action: the `v0.1.0` acceptance smoke check cannot run without it.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
