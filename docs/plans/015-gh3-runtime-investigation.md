# EPIC-015: Guitar Hero III runtime investigation

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: none (phase 3) (3 Compatibility Expansion). Size L, priority P2.
- Depends on: `EPIC-004`, `EPIC-006`, `EPIC-014`, `EPIC-016`.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-015` |
| Name | Guitar Hero III runtime investigation |
| Phase | 3 Compatibility Expansion |
| Milestone | none (phase 3) |
| Priority | P2 |
| Size | L |
| Owner role | Senior, runtime and hardware |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-004`, `EPIC-006`, `EPIC-014`, `EPIC-016` |
| Crates touched | Engine fork (outside this workspace); `crates/reforge-core/` for evidence only |
| Target release | Not assigned |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Find and document why Guitar Hero III builds but stalls during start-up after its audio-streaming IOP module loads (spike S1), as a time-boxed, logged investigation under the narrow exception of ADR-0004, and hand the finding to the fork for a fix.

## 3. Requirements covered (principal)

`FR-GH-004`, `FR-COMPAT-013`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-015` are the complete list.

## 4. Scope

### 4.1 In scope

- Reproduction through the project's own CLI with recorded evidence
- Differential comparison with the oracle at checkpoints
- A written finding with metadata only (addresses, sizes, counts, names, short strings)

### 4.2 Out of scope

- Fixing the fork (`EPIC-016` carries fork changes)
- The Guitar Hero extension itself (`EPIC-020`)

## 5. Dependencies

`EPIC-004`, `EPIC-006`, `EPIC-014`, `EPIC-016`.

## 6. Why it is not scheduled yet

- Needs a working M1a pipeline, the report format (`EPIC-006`), the oracle harness (`EPIC-014`) and the maintained fork (`EPIC-016`).
- It is Phase 3 work and must not compete with the first release.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
