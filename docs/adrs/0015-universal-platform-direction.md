# ADR-0015: Universal platform direction, console order and layers

## Summary

- REFORGEON stops being a PlayStation 2 only tool. It becomes a platform that turns a console disc image the user owns into a native program, for more than one console and more than one operating system.
- The order is fixed: PlayStation 2 on Windows first, then the in-game menu and the launcher update, then PlayStation 2 on Linux and macOS, then PlayStation 2 as an Android build, then PlayStation Portable. Other consoles are added one at a time, only after those two work.
- The first milestone (M-A) is one PlayStation 2 title built by the launcher through the simple flow and played by the maintainer with a controller for 15 minutes, with correct picture and sound, on Windows.
- The architecture is layered: a common platform (exists), console-independent contracts (to generalise), a shared recompilation kit for the MIPS family (new, Rust), a host layer (new, Rust plus two C libraries), and one runtime per console.
- "Guest", "host" and "target" are separate terms: the console a game comes from, the machine REFORGEON runs on, and the system a game is built for.
- "Universal" describes the architecture. It is not a compatibility promise, and no console or system is called supported before a real test on it passes.

## Status

**Accepted** on 2026-11-28. The maintainer chose the order, the first milestone and the two-console scope in the planning interview of that date. The contract details of section 3 are a direction; EPIC-031 fixes them in the shared definitions before any code depends on them.

**Status note, 2026-11-29:** the maintainer released the technical parts of epics 012, 015, 018, 019 and 020 before M-A is done. This replaces rule 4 of section 1, except that their integrated code stays. For these five epics, it also replaces the limits of rule 1 on when work may start. Work towards M-A still goes first when both need the same files or the same engineer. The order of the consoles and the evidence that closes M-A do not change. Manual sessions, work on real games, new dependencies, `unsafe` and open decisions still need what each plan and the rules ask for.

**Deciders:** the maintainers.

This ADR supersedes the phase list of `docs/prds/000-vision.md` and the phases of the previous roadmap. It changes no accepted decision of ADR-0002 (the engine is a child process) or ADR-0009 (CLI first).

## Context

- The repository holds a mature launcher and command line around one external PlayStation 2 engine. It contains no runtime code, and no game is playable through the launcher yet (`docs/research/00-estado-atual.md`).
- The expensive parts (scheduler, storage, recovery, GUI) do not depend on the console. Disc identity, executable analysis and the engine contract types assume PlayStation 2 (same document, section 5).
- The engine toolchain pin has Windows entries only, so the engine cannot build games on Linux or macOS through the launcher, although its upstream runs there by its author's account.
- Research of 2026-11-28 compared consoles and target systems (`docs/research/01-viabilidade-por-plataforma.md`) and options for language, architecture and order (`docs/research/02-tradeoffs.md`). Two consoles fit the product ("drop the disc, build, play") today: PlayStation 2 and PlayStation Portable. Others need hand work per game, lack a usable base, or carry a legal risk the project does not accept.

## Decision

### 1. Scope and order

| Step | Outcome | Epics |
| --- | --- | --- |
| M-A | One PlayStation 2 title playable on Windows through the launcher's simple flow | 028, 026 (deliveries 0 and 1), 025, 030, 029 |
| M-B | In-game menu (runtime half) and launcher auto-update | 021, 023 |
| M-C | PlayStation 2 builds and runs on Linux, then on macOS, each proven by a real test | 032, 033, 024 (phase 2) |
| M-D | Console-independent contracts: console registry, engine contract version 2 | 031 |
| M-E | PlayStation 2 exported as an Android package, after a measured go or no-go | 034 |
| M-F | One PlayStation Portable title playable on Windows | 035, 036, 037, 038 |
| M-G | PlayStation Portable on Linux, macOS and Android | 039 |

Rules:

1. A step starts when the step before it is done or blocked with a recorded reason. Work in new crates with a disjoint file scope may start early when capacity is idle, but never takes priority over an earlier step.
2. A third console is not planned. It needs a new ADR, written after M-F.
3. Consoles that are still sold, or whose games cannot be read without defeating active protection, are out of scope. This project does not plan, document or test them.
4. Epics 012, 015, 018, 019 and 020 are deferred until M-A is done. Their integrated code stays.

### 2. Layers

| Layer | Content | Language | State |
| --- | --- | --- | --- |
| Platform | Launcher, command line, core, jobs, storage | Rust | Exists |
| Contracts | Console registry (identify, analyse, save and input model) and the engine contract | Rust | To generalise (EPIC-031) |
| Recompilation kit | Decoders, function discovery, code emitter and fallback interpreter for the MIPS family | Rust | New, starts with PlayStation Portable (EPIC-036) |
| Host | Graphics, audio, window, input, toolchains and packaging per target | Rust, with the C libraries of ADR-0017 | New |
| Console runtime | PlayStation 2: the imported C++ engine (ADR-0014). PlayStation Portable: a new Rust runtime (ADR-0016) | C++ and Rust | One exists outside the repository; one is new |

- The layering rule of the architecture overview stays: nothing depends upward, and universal code holds no per-game logic.
- A crate is created only when a task needs it. No empty crate is added for a future console or instruction set.
- There is no intermediate representation shared by every instruction set. Sharing happens inside the MIPS family; another family gets its own kit if it is ever approved.
- On desktop systems an engine stays a child process. On Android the runtime is a library inside the package (ADR-0018).

### 3. Engine contract version 2 (direction)

- **Guest, host, target.** A build request names the guest console, and the target system and CPU. A capability record says which guests, hosts and targets an engine serves, whether it needs a compiler on the host, and which execution mode it uses.
- **Run or export.** When the target is the host, the launcher can run the result. When it is not, the result is an exported artefact and "run" does not apply.
- **Structured protocol.** Progress and results are versioned JSON Lines events. Stages are data that the engine declares, not a fixed list in the contract.
- **Compatibility.** Version 1 keeps working until the PlayStation 2 engine speaks version 2. Stored files keep `schema_version` and get a migration.

### 4. What "supported" means

A guest and target pair is supported only when a recorded real test on that target passes with a title the maintainer owns. A build that compiles, or a green CI job, is "experimental". The maintainer has a Windows PC, an Apple Silicon Mac, a Linux machine and a recent Android phone for these tests.

## Decision drivers

- Deliver the product promise once before widening it.
- Generalise contracts while there is one engine; it costs more with two.
- Keep what works: the launcher, and an engine that already runs games.
- Rust for everything new (ADR-0017 lists the exceptions).

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Orchestrate one third-party engine per console | No PlayStation Portable engine is past one working game; licences and toolchains would differ per console |
| One own engine in Rust for every console | Discards an engine that runs games; years before the first result |
| Many consoles at once through existing per-game ports | Those ports are hand work per title; the product would become a catalogue, not a recompiler |
| Android before Linux and macOS | The hardest target on the hardest console before one playable desktop title |

## Trade-offs and consequences

- The PlayStation 2 runtime stays C++ for a long time, so the repository has two languages and two build systems.
- PlayStation Portable support is written from specifications and permissive sources, which is slower than building on an emulator's code.
- The public texts must stop saying "PlayStation 2" where they mean the platform, and must not promise a console before its step.
- The data directory, library and reports gain a console dimension; EPIC-031 owns the migration.

## Risks

| Risk | Mitigation |
| --- | --- |
| Scope grows into many open fronts and no playable title | The step rule of section 1; M-A has one title and one system |
| The Android build of PlayStation 2 is too slow to be useful | EPIC-034 starts with a measured go or no-go; a no-go moves Android to PlayStation Portable |
| A generalised contract breaks stored data | Schema migrations with tests; version 1 kept until parity |
| The maintainer is the only tester | Test checklists per target; evidence stored as metadata only |

## Validation strategy

- M-A is validated by the maintainer's play session and a compatibility report that carries the evidence.
- Each later step ends with the real-test record of its target.
- A documentation check keeps README, the site and the compatibility pages from naming a console or system as supported without that record.

## Conditions for reconsidering

- M-A is not reached after the engine import and the simple flow are integrated and the cause is in the engine's design.
- The go or no-go of EPIC-034 fails and no fix is in reach.
- A permissive, generic PlayStation Portable engine appears that passes the project's provenance audit.

## References

- `docs/research/00-estado-atual.md`, `01-viabilidade-por-plataforma.md`, `02-tradeoffs.md`, `03-catalogo-de-referencias.md` (Portuguese, 2026-11-28)
- ADR-0002, ADR-0008, ADR-0009, ADR-0013, ADR-0014, ADR-0016, ADR-0017, ADR-0018, ADR-0019
- `docs/plans/00-roadmap.md`
