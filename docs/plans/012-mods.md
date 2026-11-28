# EPIC-012: Mods

## Summary

- Summary form. Not scheduled for the first release train (`release/v0.1.0`); no senior is assigned.
- Milestone or phase: M5 (2 Universal Launcher MVP (data mods) and 6 Modding and Extensions (hooks and plugins)). Size L, priority P3.
- Depends on: `EPIC-007`, `EPIC-011`, `EPIC-004`; plugin work also needs an ADR on the plugin model.
- A detailed epic (tasks, contracts, acceptance criteria, evidence) is written when its dependencies are integrated; see the roadmap.
- Use the template `docs/plans/templates/epic.md` then. Nothing in this file is implemented.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-012` |
| Name | Mods |
| Phase | 2 Universal Launcher MVP (data mods) and 6 Modding and Extensions (hooks and plugins) |
| Milestone | M5 |
| Priority | P3 |
| Size | L |
| Owner role | Senior, Rust systems and security |
| Status | `TODO` (not scheduled) |
| Depends on | `EPIC-007`, `EPIC-011`, `EPIC-004`; plugin work also needs an ADR on the plugin model |
| Crates touched | `crates/reforge-core/`, `crates/reforge-engine/`, `crates/reforge-cli/` |
| Target release | `v0.6.0` (planned) |
| Task identifier block | Reserved when the detailed epic is written (from `TASK-150` upward, in blocks of 20) |

## 2. Objective

Install, validate, enable and disable data-only mods (file replacement and memory patches) per game, with strict path confinement and no code execution; later, function hooks and plugins under a permission model.

## 3. Requirements covered (principal)

`FR-MOD-001` to `FR-MOD-010`, `FR-PLUGIN-001` to `FR-PLUGIN-005`, `FR-GH-006`, `FR-COMM-014`. The full matrix is in `docs/prds/traceability.md`; the rows that name `EPIC-012` are the complete list.

## 4. Scope

### 4.1 In scope

- `mod.toml` manifest, installation by copy, validation (ids, relative normalised paths, size caps, no links or special files)
- Engine consumption of data replacements and memory patches, after the assessment of SDD-040 O-6

### 4.2 Out of scope

- Plugin execution, function hooks, mod distribution services, GUI screens

## 5. Dependencies

`EPIC-007`, `EPIC-011`, `EPIC-004`; plugin work also needs an ADR on the plugin model.

## 6. Why it is not scheduled yet

- Milestone M5 is the last launcher milestone; plugins are Phase 6.
- How the engine consumes replacements and patches is not assessed (SDD-040 O-6), and the plugin model is a deferred decision that needs its own ADR (`docs/adrs/README.md`, deferred decisions).

## 7. Before it can start

- The dependencies above are integrated and their contracts exist.
- The orchestrator writes the detailed epic from `docs/plans/templates/epic.md` (tasks with exact verification commands, public contracts, security, performance, cross-platform notes, acceptance criteria, evidence, stop conditions, rollback, parallelisation, hand-off) and checks it against the code that exists then.
