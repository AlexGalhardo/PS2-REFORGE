# Architecture decision records

## Summary

- This directory holds the architecture decision records (ADRs) of REFORGEON, the official name the maintainer chose on 2026-11-28; the project was called PS2-REFORGE before, and the ADRs below keep that name where they were written under it.
- Each ADR has a status: **Accepted** (approved by the maintainers) or **Proposed** (awaiting approval). Where an ADR has both, the part that is Proposed is named in the table.
- No code exists yet; ADRs describe decisions and planned design, not implemented behaviour.
- Names, states, commands and formats are defined in [`../sdds/000-shared-definitions.md`](../sdds/000-shared-definitions.md); research is in [`../research/index.md`](../research/index.md).

## Index

| ADR | Title | Status | Decision in one line |
| --- | --- | --- | --- |
| [0001](0001-project-license.md) | Project licence and code provenance | Accepted | Own crates `MIT OR Apache-2.0`, desktop app GPL-3.0 through Slint, no third-party copyleft code linked or copied |
| [0002](0002-engine-as-external-process.md) | The recompilation engine runs as an external process | Accepted | The engine is a replaceable child process behind a project-owned contract, no C++ FFI, first engine pinned to a commit |
| [0003](0003-engine-fork-in-cpp.md) | The project maintains its own fork of the engine | Accepted | Maintain an MIT C++ fork and land fixes there, fix attribution first, plan upstream synchronisation |
| [0004](0004-game-data-and-ai-agents.md) | Game-derived data in AI agent contexts | Accepted | Agents see metadata only, with a narrow logged exception for IOP middleware excerpts |
| [0005](0005-toolchain-distribution.md) | Toolchain distribution and offline-first | Accepted; offline installer Proposed | Pinned toolchain downloaded on first use with SHA-256 checks and a local cache; a fully offline installer is decided at the public phase |
| [0006](0006-unsafe-policy.md) | Policy on `unsafe` Rust | Accepted for current crates; future own-engine crates Proposed | `forbid(unsafe_code)` in all current crates; isolated, reviewed `unsafe` only in future engine crates |
| [0007](0007-ai-assisted-contributions.md) | AI-assisted contributions | Accepted | Allowed here and in the fork with disclosure and human review; no contact with third-party repositories without approval |
| [0008](0008-runtime-reference-architecture.md) | Runtime reference architecture | Accepted as a description of the first engine; reference for an own engine Proposed | HLE EE kernel without BIOS, real IOP modules on a reimplemented IOP kernel, recorded and translated VU programs, AOT plus run-time fallback |
| [0009](0009-cli-first-mcp-later.md) | CLI first, MCP server later | Accepted | Every GUI capability exists first in the CLI with JSON output; the MCP server is a thin later wrapper |
| [0010](0010-slint-generated-unsafe.md) | `unsafe_code` lint level for the Slint application crate | Accepted | `reforge-app` alone uses `deny` instead of `forbid` because Slint-generated code cannot compile under `forbid`; own code stays free of `unsafe` |
| [0011](0011-distribution-and-updates.md) | Distribution, signing and updates | Accepted | Portable Windows archive first, per-user Inno Setup installer after re-verification, unsigned and labelled, draft-only release; the update flow is EPIC-023 |
| [0012](0012-launcher-auto-update.md) | Launcher auto-update | Proposed | Opt-in automatic update, off by default; a minisign signature over a small manifest is the one trust root, keys built in, applied at start by a journaled swap with rollback, no telemetry and no new HTTP crate |
| [0013](0013-gpl-licence-and-native-engine.md) | GPL-3.0 licence and provenance rules for the native engine | Proposed | Proposes GPL-3.0-or-later for project code (`reforge-app` GPL-3.0-only) and provenance rules for any ported code; nothing changes until it is accepted and the switch is done, ADR-0001 applies meanwhile |
| [0014](0014-native-engine-architecture.md) | Native engine architecture and migration route | Proposed | Staged mix: import the C++ engine unchanged first, keep it a separate child process, add Rust modules and PCSX2 ports later one at a time with a recorded go or no-go; plan in EPIC-026 |

## Deferred decisions

These decisions are not taken. Each one shall get an ADR before the work that depends on it starts.

| Decision | Why deferred | Needed before |
| --- | --- | --- |
| Trademark and legal review of the name REFORGEON, and whether to rename technical identifiers | The name was chosen on 2026-11-28; the review has not happened; crate, binary and data-folder names still use the old name | The public-platform phase |
| Long-term renderer | Frame time is probably dominated by the graphics side, not by CPU translation; needs measurement | Phase 5 (modern runtime) |
| Plugin model | Depends on the stable contract and on how Slint's licence options constrain a plugin API | Phase 6 (modding and extensions) |
| Public compatibility database | Needs a data policy and hosting decision; reports are metadata only | The public-platform phase |
| Own Rust engine gate | The criteria G1 to G8 are proposed in the architecture overview; they need approval as an ADR | Phase 4 (Rust recompilation infrastructure) |
| Own engine back-end choice | Cranelift, emitted C with an embedded compiler, or LLVM; decided by spike S2 and the gate | After the gate is passed |
