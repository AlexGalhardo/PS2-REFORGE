# Documentation map

## Summary

- This folder holds the specification of PS2-REFORGE: what it shall do, why it is designed this way, and how it will be checked.
- The project is at the specification stage. No code exists; documents describe planned behaviour and never claim implemented features or supported platforms.
- Start with the architecture overview, then the shared definitions; everything else refers to those two.
- Documents are in English. Requirements use "shall"; decisions that still need maintainer approval are marked "Proposed".
- The project never distributes disc images, BIOS, game assets or generated game code, and documents carry metadata only.

## Contents

| Path | Holds | Status |
| --- | --- | --- |
| [`research/`](research/index.md) | Stage 1 research and spike results: feasibility, compiler architecture, hardware, licensing, testing, tooling. Inputs to decisions, not decisions | Present |
| [`references.md`](references.md) | Index of external projects and sources used, with licences | Present |
| [`adrs/`](adrs/0001-project-license.md) | Architecture decision records, `ADR-NNNN`. ADR-0001 is the licence decision; ADR-0002 to ADR-0009 cover the other significant decisions | Present (0001); 0002 to 0009 being written |
| [`architecture/overview.md`](architecture/overview.md) | Context, components, deployment, sequence and data flow diagrams; layering rule; process isolation; engine fork boundary; the gate for an own Rust engine | Present |
| [`sdds/000-shared-definitions.md`](sdds/000-shared-definitions.md) | Single source of truth for entities, identifiers, states, commands, events, error codes, configuration, file formats, versioning and crate interfaces | Present |
| `sdds/010` to `050` | Software design documents for the main modules, building on the shared definitions | Being written |
| `prds/` | Product requirements with stable IDs (`FR-<AREA>-NNN`, `NFR-<AREA>-NNN`), each traceable to an epic and an acceptance criterion | Being written |
| `compatibility/` | Compatibility matrix and one page per test title (levels C0 to C9, evidence, issues, next steps) | Being written |
| `testing/` | Test strategy, differential testing against an oracle, fixtures, benchmark protocol | Being written |
| `security/` | Threat model and security policies | Being written |
| `development/` | Contribution, dependency, licensing and release policies; Definition of Ready and Done; review protocol | Being written |
| [`glossary.md`](glossary.md) | PS2 and project terms | Present |

Some of the folders marked "Being written" may not exist yet while the documents are in preparation. Links to them are not added until they exist.

## Suggested reading order

1. [`research/index.md`](research/index.md): what was learned and what remains uncertain.
2. [`architecture/overview.md`](architecture/overview.md): the shape of the system.
3. [`sdds/000-shared-definitions.md`](sdds/000-shared-definitions.md): the names and contracts every document uses.
4. [`adrs/`](adrs/0001-project-license.md): why the main choices were made, starting with the licence.
5. `prds/`: what the product shall do.
6. `sdds/010` to `050`: how each module is designed.
7. `compatibility/` and `testing/`: how progress is measured.
8. `security/` and `development/`: how the project is kept safe and maintainable.
9. [`glossary.md`](glossary.md): look up PS2 and project terms as needed.

## Conventions

- One H1 per file, a "Summary" of at most 10 lines directly after it, ATX headings, fenced code blocks with a language.
- Cross-reference instead of repeating: research stays in `research/`, references in `references.md`, names and contracts in `sdds/000-shared-definitions.md`, the licence decision in `adrs/0001-project-license.md`.
- No local paths of maintainers' machines, no disc or executable hashes, no file listings of discs, no disassembly, no assets.
- A change to a name, code, state or schema is made in the shared definitions first.

## Document types deliberately not created yet

| Type | Reason |
| --- | --- |
| `rfcs/` | The project has few contributors and decisions are recorded as ADRs. RFCs are introduced when an outside contribution process exists |
| `plans/` | Created in the roadmap stage (phases, epics, tasks). Writing plans before the requirements and design are reviewed would invent traceability |
| `design/` | Created after the GUI design gate, when the maintainers choose a visual direction. Until then there is nothing to document |
| `api/` | There is no library API to publish. The crate interfaces are specified in the shared definitions; a rendered API reference follows the first implementation |
| `mcp/` | The MCP server is a later, thin wrapper over the same API as the CLI (EPIC-019). Nothing to specify before the CLI and `reforge-core` exist |
| `modding/` | Mods arrive with milestone M5. The mod format is not decided; documenting it now would be speculation |
| `deployment/` | Packaging, signing and distribution belong to the distribution epic. The data-directory layout and deployment diagram are already in the overview |
| `troubleshooting/` | Needs real failures to document. The initial error-code registry in the shared definitions is the reference until then |
| `user-guide/` | Written when there is something to use. The CLI command table in the shared definitions is the interim reference |
