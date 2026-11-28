# EPIC-011: Cheats and patches

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M4 (2 Universal Launcher MVP). Size L, priority P2.
- Depends on: `EPIC-007`, `EPIC-004`, `EPIC-005`.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-011` |
| Name | Cheats and patches |
| Phase | 2 Universal Launcher MVP |
| Milestone | M4 |
| Priority | P2 |
| Size | L |
| Owner role | Senior, Rust systems |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-007`, `EPIC-004`, `EPIC-005` |
| Crates touched | `crates/reforge-core/`, `crates/reforge-engine/` (patch options), `crates/reforge-cli/` |
| Target release | `v0.5.0` (planned) |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Store, validate and enable user-supplied patch files per game, pass them to the engine at build or run time, mark a build stale when the enabled set changes, and offer an opt-in online lookup that needs both the global and the per-game switch.

## 3. Requirements covered (principal)

`FR-CHEAT-001` to `FR-CHEAT-010`, `FR-MOD-003`, `FR-CLI-012` (patch part). The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-011` are the complete list.

## 4. Scope

### 4.1 In scope

- Patch storage, validation (text only, size and line caps), ordered enabled list in `settings.toml`
- Adapter support for patch options
- The `PatchProvider` interface; the network client only after the dependency review

### 4.2 Out of scope

- Bundling any community patch collection, GUI screens, mods (`EPIC-012`)

## 5. Dependencies

`EPIC-007`, `EPIC-004`, `EPIC-005`.

## 6. Why it is not scheduled yet

- Milestone M4 comes after M1 to M3.
- An HTTP client is outside the dependency allow-list; the online lookup needs maintainer approval of a dependency (or the system `curl` approach decided in SDD-030 O-5).
- The executable checksum used to match patch files is only learned from a real build output.

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
