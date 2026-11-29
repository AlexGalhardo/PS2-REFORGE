# ADR-0020: The PlayStation 2 engine moves to Rust, one module at a time

## Summary

- The direction of the project becomes a PlayStation 2 engine written in Rust. It is reached one module at a time, and not by a rewrite.
- The first playable milestone (M-A) uses today's C++ engine. This work must not delay it.
- A Rust module replaces a C++ one only after it passes the parity rule of [ADR-0014](0014-native-engine-architecture.md). Until then, the C++ module stays and is the reference.
- A measured gain is no longer needed to start a module. Parity, security, licence, delivery and the approval of each module are still needed.
- **How Rust code reaches the user's computer is not decided.** No module replaces a C++ one before that is decided and tested.

## Status

**Proposed** on 2026-11-29. Nothing here is in force and no work may start under it until the maintainer accepts it.

**Deciders:** the maintainers.

The maintainer gave the direction on 2026-11-29: an engine in native Rust, module by module, "for now", to speed up the first version. This ADR is the proposed way to follow it. The words "for now" mean that the route can be reviewed after M-A.

If accepted, this ADR changes only these parts:

| Document | Part that changes | What stays |
| --- | --- | --- |
| [ADR-0014](0014-native-engine-architecture.md) | Section 1, step 3, and section 2, the "Staged mix" row: a Rust module no longer needs a measured reason to be proposed | The import as the first step, the separate child process, sections 3 and 4, the PCSX2 rules, and the parity rule of section 8 |
| [ADR-0015](0015-universal-platform-direction.md) | The statement that the PlayStation 2 runtime "stays C++ for a long time" becomes "stays C++ until its modules are replaced" | The console and system order, the layers, and the rejection of one engine for every console |
| [ADR-0017](0017-c-code-in-the-new-runtime.md) | The reason in the PlayStation 2 engine row: the C++ exception becomes temporary, and it ends module by module | The rule "one module at a time under the parity rule", the ban on new hand-written C or C++, generated C, and the two FFI libraries |
| `docs/architecture/overview.md` | "Only after parity and a measured gain; replacing is never a goal in itself" no longer applies to the replacement of single modules | Gates G1 to G8 for a complete new engine |

[ADR-0006](0006-unsafe-policy.md) and [ADR-0013](0013-gpl-licence-and-native-engine.md) do not change. The ADR index and the epics that describe the old direction are updated in the change that records the acceptance.

## Context

- The engine is C++. At the pinned commit, `runtime/src` has 44,290 lines of C++, and `recomp` and `host` have 6,988 and 7,536 more (plan of EPIC-026, section 6.2). The engine also has shaders, scripts and tests.
- Parts of the engine depend on each other and share state and timing. Their internal dependencies have not all been traced. No effort estimate exists, because no module has been measured.
- The toolchain that the launcher prepares has **no Rust compiler**. The engine compiles the translated game, and some code, on the user's computer.
- The import of the C++ engine (EPIC-026) is blocked. The questions about the origin of some files and the game-specific code are open. The comparison tools (`TASK-499` and `TASK-500`) come after the import.
- Translating code to another language does not remove its licence or its origin.

## Decision

### 1. Order

1. M-A uses the current C++ engine, through the current adapter. No part of M-A waits for a Rust module.
2. EPIC-026 finishes its import and its comparison tools, after its own blocking decisions.
3. A pilot answers the delivery question in section 3. It uses synthetic data and changes nothing for users.
4. The first module is chosen with the criteria in section 2, in its own recorded decision.
5. Later modules follow one at a time. There is no date for the end of this work.

### 2. How a module is chosen

Each module needs its own short plan and the approval of the maintainer. The plan shows that the module:

- has a clear boundary, with every input, output, state and timing dependency listed from the source, not guessed;
- can be compared with the C++ module by tests that need no game, BIOS or other private data;
- can be turned off, so that the C++ module is used again;
- has a known origin for everything it uses.

Size alone is not a reason to choose a module. This ADR does not name a first module, because the dependencies have not been traced.

### 3. Delivery

One of these routes must be approved and tested before any module replaces a C++ one:

| Route | What it needs |
| --- | --- |
| Prebuilt library for each target | Decision 9 of ADR-0014 (prebuilt engine libraries), an ABI that works with the pinned toolchain, pinned hashes, notices, and a build that others can repeat from the source |
| Rust compiler in the prepared toolchain | A change to [ADR-0005](0005-toolchain-distribution.md), with its download size, licences, build time and disk use measured first |

If neither route is approved, no module is replaced. The result is recorded as a no-go. The pilot compares the routes with numbers, and the maintainer decides.

### 4. Origin and licences

- **Written from documentation.** The author uses only public hardware documentation with a recorded, permitted source, or the project's own test results. The author does not read the C++ module, or any other emulator's implementation of the same function, while designing or writing it. The plan records how this is checked.
- **Translated from this engine.** It is recorded as a translation. It keeps the licence, the notices and the origin record of the C++ code. A file whose origin is an open question is not translated before that question is answered.
- **From PCSX2 or another third party.** ADR-0013 applies, with an approved pilot first. This ADR approves no pilot.

Work that mixes the first two routes is recorded as a translation. No route is chosen here for any module. In particular, this ADR does not decide the open questions about the memory card and the disc container code. Nothing is called "our own code" when its record says that it is a translation.

### 5. Technical rules

- The engine stays a separate child process, behind the project's engine contract. A Rust module runs in that process, and never in the launcher.
- Universal modules have no per-game logic. A game-specific case that exists in the C++ module is not copied. It needs its own decision.
- The C interface between C++ and Rust follows section 4 of ADR-0014. Any `unsafe` code needs the Proposed part of ADR-0006 to be accepted and recorded first. It stays in one small crate with its own lint table, safety comments, tests and specialist review.
- ADR-0014 says that `engine/` does not depend on workspace crates. The delivery pilot must propose how Rust code for the engine is organised, and any change to that rule needs review and approval.
- New dependencies go through the normal review.

### 6. Replacement

The parity rule of ADR-0014, section 8, applies in full. In addition:

- The expected result and the allowed differences are written before the module.
- The comparison covers every system on which the module will be used. A system without a result keeps the C++ module.
- A module that is slower than the limit set in its plan is not the default. The limit is set before the module is measured.
- A passing comparison does not show that a game works. The compatibility level of a game still needs a real test by the maintainer.
- The C++ module is removed in its own commit, after its replacement has been in a release and the maintainer has approved the removal. Until then, the records of each build say which modules it used.

## Decision drivers

- The maintainer wants a Rust engine that needs no configuration and, where possible, does not depend on code from other projects.
- A game should run as early as possible, so the route must keep a working engine at every step.
- Each change must be small enough to compare and to undo.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Stop the C++ work now and write the whole engine in Rust before M-A | The maintainer chose modules on 2026-11-29. M-A would wait for a large amount of behaviour to be proved again |
| Keep the current direction, with a Rust module only when a measured gain justifies it | It does not follow the direction that the maintainer gave |
| Translate all of the C++ automatically | The result keeps the licence and the origin questions. Large amounts of `unsafe` code are likely (not measured), and the structure would not change |
| Run the Rust engine inside the launcher | It removes the process boundary that protects the launcher from untrusted game data (ADR-0002) |

## Trade-offs and consequences

- For a long time, the engine has C++ and Rust, with a boundary between them. Both need builds, tests and reviews.
- Fixes to a C++ module that is being replaced must be made in both versions, or wait. The plan of the module says which.
- The gain in safety is limited while C++ and FFI remain in the same process.
- Removing the last C++ module does not remove generated C or C++ code. A build without a C or C++ compiler on the user's computer needs its own ADR.
- A module written from documentation is slower to write than a translation, and it may have more differences to resolve.

## Risks

| Risk | Mitigation |
| --- | --- |
| The Rust work delays M-A | Nothing in M-A depends on it. People and reviewers go to M-A first |
| No delivery route works | The delivery pilot comes before any module, and "no-go" is a valid result |
| Origin questions move into Rust code | Section 4, and an independent origin review before each module is merged |
| The comparison passes but games break | Keep the old module and a way back, and test real titles before the default changes |
| The boundary costs too much speed | Set a limit before measuring, and choose larger modules only when the measurements show why |

## Validation strategy

- **Delivery pilot:** a synthetic function is built, checked and called in the engine process on each target that claims support. A wrong hash, a wrong ABI version and a missing file each give a clear error. Download size, disk use and build time are recorded.
- **Each module:** the parity record of ADR-0014, a test that proves the comparison can fail, an origin record, and reviews by `specialist-compiler` or `specialist-runtime` (whichever covers the module) and by `specialist-security`.
- **Each release:** the notes state which modules are in Rust. They make no compatibility claim without a real test.

## Conditions for reconsidering

- M-A is done. The maintainer reviews whether "for now" still holds, with the results so far.
- The delivery pilot ends in a no-go.
- Two module plans in a row fail their parity or speed limits.
- The origin review shows that a planned module cannot be written or translated under the rules above.

## References

- ADR-0002, ADR-0003, ADR-0005, ADR-0006, ADR-0008, ADR-0013, ADR-0014, ADR-0015 and ADR-0017
- [Plan of EPIC-026](../plans/026-native-engine.md), sections 6.1, 6.2, 6.5 and 6.7, `TASK-499` and `TASK-500`, and Delivery 4
- `docs/architecture/overview.md`, gates G1 to G8
