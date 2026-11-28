# EPIC-010: Saves

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M3 (2 Universal Launcher MVP). Size M, priority P2.
- Depends on: `EPIC-007`, `EPIC-004`, `EPIC-005`.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-010` |
| Name | Saves |
| Phase | 2 Universal Launcher MVP |
| Milestone | M3 |
| Priority | P2 |
| Size | M |
| Owner role | Senior, Rust systems |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-007`, `EPIC-004`, `EPIC-005` |
| Crates touched | `crates/reforge-core/`, `crates/reforge-cli/`, later `crates/reforge-app/` |
| Target release | `v0.4.0` (planned) |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Manage memory cards and quick saves per game: list, back up, export, import, restore and delete with the safety rules of SDD-040 section 8.1, never uploading saves and never including them in reports or diagnostic bundles.

## 3. Requirements covered (principal)

`FR-SAVE-001` to `FR-SAVE-010`, `FR-CLI-012` (saves part). The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-010` are the complete list.

## 4. Scope

### 4.1 In scope

- Saves API in `reforge-core` and the matching CLI commands
- Backup manifests, validation of card files, refusal while a run is active

### 4.2 Out of scope

- Cloud sync, save editing, interpretation of card contents
- GUI screens (after the design gate)

## 5. Dependencies

`EPIC-007`, `EPIC-004`, `EPIC-005`.

## 6. Why it is not scheduled yet

- Milestone M3 comes after M1 and M2.
- The location of quick saves and the exact names of the engine's backup and quarantine files are unknown (SDD-040 O-1, SDD-030 O-10); they need the engine investigation first.
- The CLI command names are not in the shared definitions yet; they must be registered before implementation.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
