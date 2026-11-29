# ADR-0020: The PlayStation 2 engine moves to Rust, one module at a time

## Summary

- The maintainer chose to move the engine to Rust by modules, "for now". The imported C++ engine is used for comparison, and a Rust module replaces a C++ one only after it passes its tests.
- The first playable milestone (M-A, `v0.8.0`) uses today's engine. No part of M-A waits for a Rust module.
- **Everything else here is a proposal.** Before acceptance, the maintainer answers questions A1 to A5. This ADR does not choose the answers.
- Accepting this ADR does not approve a way to deliver Rust code, a first module, `unsafe`, a dependency or a PCSX2 pilot.
- A Rust version does not remove the licence or origin of the code it comes from.

## Status

**Proposed** on 2026-11-29. Nothing here is in force, and no work may start under it until the maintainer accepts it and answers A1 to A5.

**Deciders:** the maintainers.

### What the maintainer decided

On 2026-11-29, the maintainer wrote (translated): "no need to configure or use code from other projects -> refactor the engine code natively in Rust". The maintainer then chose between two routes:

- **By modules (chosen):** the current engine goes into `engine/` and is used for comparison. Each Rust module replaces the old one after it passes the tests. M-A of `v0.8.0` uses the current engine until then.
- **Everything first:** stop the C++ work and write the whole engine in Rust before M-A.

The maintainer added: "do this for now, to speed up the MVP". The route may be reviewed after the MVP, which this ADR takes to be M-A.

**This ADR does not fully deliver the first message.** C++ from other authors stays until it is replaced, and may never be fully replaced. A translation is still based on that code, if A4 allows one. Third-party libraries and tools, and a C or C++ compiler for generated code, also remain. This ADR does not remove any setup step.

### Questions to answer before acceptance

| Id | Question | Options |
| --- | --- | --- |
| A1 | May a module start, and replace a C++ one, without a measured reason or gain? | Yes / no, keep today's rules |
| A2 | Which of the gates G1 to G8 apply to a single module, besides the parity rule? Today's documents disagree (next table) | None: they apply only to a whole new engine / a named list / all. "All" includes G3, so each module must solve a measured problem that the fork cannot solve at acceptable cost |
| A3 | When may the delivery pilot and the modules start, compared with M-A to M-G? | After a named milestone / in parallel, with stated limits / decide after M-A. Until this is answered, no work starts. ADR-0015 has no place for it, and its exception for early work covers only new crates that share no files with other work |
| A4 | How does "no code from other projects" apply? May code from this engine be translated? If so, does each translation need a pilot? Are third-party dependencies and PCSX2 pilots allowed in modules? | Answer each part. Yes does not approve a specific translation, dependency or pilot. Today, agents must refuse to port third-party code without an approved pilot (`CLAUDE.md`), and this engine has other authors. Until A4 is answered, they also refuse to translate it |
| A5 | Which parts should become Rust: the translator, runtime, window and input, shaders, or build scripts? | Name each part, including those that stay as they are. Rust may replace the translator only after a decision on which language it generates: today's engine generates C++, and ADR-0017 allows only generated C in addition to the engine |

### Changes if this ADR is accepted

Accepted ADRs get only a status note. Other documents change in the same commit as the acceptance.

| Document | What changes | What stays |
| --- | --- | --- |
| [ADR-0002](0002-engine-as-external-process.md), decision 3 | "No FFI with C++ in the first phases" gets one exception: a C interface between the engine's C++ and an approved Rust module, only inside the engine process | The launcher never links engine code |
| [ADR-0003](0003-engine-fork-in-cpp.md), decision 2 and the consequence that fork code is not copied into project crates | The C++ exception may end, module by module, for the parts named in A5. If A4 allows it, an approved translation may be in a module crate that no launcher crate depends on | Notices, audits and the ban on per-game logic |
| [ADR-0014](0014-native-engine-architecture.md) | **If A1 is yes:** "only with a measured reason" in the Summary. **Section 2, "Port everything to Rust":** the parts in A5 may all end up in Rust, one module at a time; a full rewrite in one step stays rejected. **The paragraph about G1 to G8:** it follows A2 | Import first, a separate process, sections 3, 4 and 8, a go or no-go for each module, and no dependency from `engine/` to workspace crates until a reviewed change |
| [ADR-0015](0015-universal-platform-direction.md) | "Stays C++ for a long time" and the "imported C++ engine" layer follow A5. The order follows A3 | The order of consoles and systems, and the rejection of one engine for every console |
| [ADR-0017](0017-c-code-in-the-new-runtime.md) | The engine's C++ exception may end for the parts in A5. Before the first in-process test, its list of places where `unsafe` is allowed must include the Rust side of the interface. Today, that list has only the SDL3 and FFmpeg crates | No new hand-written C or C++ outside the engine, generated C, and replacement under the parity rule |
| `docs/architecture/overview.md`, section 9 | It applies G1 to G8 to the engine **or one of its modules**, but ADR-0014 uses only the parity rule for one module. A2 settles this. If A1 is yes, replacement no longer needs a measured gain | The gates for a whole new engine. They are still Proposed |
| `FR-VISION-012` and the deferred gate in the ADR index | `FR-VISION-012` says that no engine component is replaced before the gate criteria are met. Both follow A1 and A2 | A recorded gate before any new engine crate |
| `.agents/rules/compiler.md` and `ffi.md` | `compiler.md` says that the gate is "measured criteria, not preference"; this follows A1 and A2. `ffi.md` needs the C interface exception, with the reason why a process boundary is not enough for that module | Their other rules |
| [EPIC-026](../plans/026-native-engine.md) and the roadmap | EPIC-026 excludes a full Rust port, asks each module to justify its change, and plans only one module (Delivery 4). More modules need a new epic. The roadmap follows A3 | Its import, checks and licence conditions |

These documents need no change of rules now:

- **[ADR-0005](0005-toolchain-distribution.md):** its rules also apply to new archives: pinned files, checked hashes, and no network use after preparation.
- **[ADR-0006](0006-unsafe-policy.md):** its Proposed part must be accepted before any in-process Rust code is written. That part names only `reforgeon-ir`, `reforgeon-translate` and `reforgeon-runtime`, so the acceptance must also name the crate for this interface.
- **[ADR-0008](0008-runtime-reference-architecture.md):** updated if a module changes behaviour that it describes.
- **[ADR-0013](0013-gpl-licence-and-native-engine.md):** its origin rules apply as they are. The licence switch has not happened.
- **[ADR-0018](0018-android-is-a-build-target.md):** on Android, the runtime is a library inside the package. Nothing is compiled on the device.

## Context

- At the pinned commit `955a125`, `runtime/src` has 44,290 lines of C++, `recomp` 6,988 and `host` 7,536 (EPIC-026, section 6.2). No effort estimate exists, because no module has been measured.
- EPIC-026 has not yet traced the calls, state and timing between modules (`TASK-515`). Links between them are expected, but not all are known.
- The toolchain that the launcher prepares has **no Rust compiler**. The engine can also compile code while a game runs (ADR-0014). The project has not measured that path (ADR-0008).
- **The import is blocked.** The sources of some code, missing credits and game-specific code are open questions. The details are in `docs/engine/upstream-sync.md`, section 4.3, at commit `c2d9f4b` of the branch `epic/026-native-engine`. That branch is not merged, so this branch does not have them.
- `TASK-499` and `TASK-500` (comparison tools and baseline) are in Delivery 2, which waits for Delivery 1 and decision 4 (publishing engine snapshots). Delivery 4, which includes `TASK-515`, comes after Delivery 2.

## Decision

Everything below is proposed and depends on A1 to A5.

### 1. Order

1. M-A uses the current engine through the current adapter. Its people and reviewers come first. This ADR does not change what M-A needs from EPIC-026.
2. The import is finished, then the comparison tools, under their current conditions. The imported engine is the comparison reference. It does not prove what the hardware does.
3. At the time set in A3, the delivery pilot (section 3) is approved in its own plan. It changes nothing for users.
4. Each module gets its own plan and approval (section 2). Only one module is in progress at a time.
5. After M-A, the maintainer may keep, change or stop this route. There is no promised end date.

### 2. Choosing a module

After `TASK-515`, the first plan compares at least two possible modules, or explains why only one is possible. It compares how clear their boundaries are, how well they can be tested, the origin of their code, the delivery route, the cost and the risk. Size alone is not a reason to choose one. If A1 is no, the plan also needs a measured reason. If no candidate meets the requirements, no module is chosen.

The maintainer may approve a plan only if **all** of these are true. If one is false or unknown, the plan is refused until that changes:

- Every input, output, state, thread, timing and failure path at the boundary is linked to source code and tests. This includes calls from generated code and from libraries compiled while a game runs.
- Tests can compare it with the C++ module without a game, a BIOS or private data.
- It can return to the C++ module without losing saves. The plan says what happens to saved states, and incompatible ones give a clear error.
- The origin of everything it uses is known, its origin type is approved (section 4), and no open origin question affects it.
- It meets the gates chosen in A2, and its delivery route has passed the pilot on every target where it will be used.
- The plan sets limits for differences, speed, memory and work before the work starts. It also says when to stop.

Work stops, and the C++ module stays, if an origin rule is broken, a limit is missed, an unplanned dependency is found, or A1 to A5 no longer allow the work. Only a new approved plan can change a limit. The result is recorded as a no-go. Earlier approved modules do not depend on the one that stopped.

### 3. Delivery

**No route below is approved or tested.** The plan for a module may use a route only after the pilot passes and the maintainer approves the route:

| Route | What it needs |
| --- | --- |
| Prebuilt library, static or shared | Decision 9 (prebuilt engine libraries), and an ABI, compiler runtime and CPU options that work with the pinned toolchain. `x86_64-pc-windows-gnullvm` is a possible Windows target, but nobody has tested it (EPIC-026, section 6.7) |
| Prebuilt program, run as its own process | It has no C interface, but is suitable only for work with a clear file or command boundary, such as a build step. Decision 9 does not cover programs, so it needs its own approval. Disc input, output, resource limits and cancellation need the same protections as the engine |
| Rust compiler in the prepared toolchain | An approved toolchain change (ADR-0014, sections 4 and 5) with a new manifest and pin. The engine snapshot must include the Rust source and every locked dependency, so that the build works offline. Today it would include only `engine/`. This route does not remove the C++ compiler |

Both prebuilt routes also need pinned hashes, notices, source information, a build that others can repeat, and an approved place to download them from. P7 in ADR-0013 applies to a prebuilt GPL runtime. Engine files stay out of launcher packages unless the maintainer approves that separately. `TASK-517` and `TASK-518` measure whether a prebuilt runtime saves build time. A yes or no there does not answer the question of how to deliver Rust code.

The pilot uses synthetic data and tests the routes named in its plan on each target. It sets its limits first, and measures download size, disk use, build time and the cost of calls. An in-process test needs the ADR-0006 and ADR-0017 permissions first. Any new compiler, Rust target, tool or dependency needs its own approval. If no route passes and is approved, the result is a no-go and no module is replaced.

### 4. Origin and licences

Each plan names **one** origin type and who approved it. Whoever merges a module first checks its origin record. Without that record, or if the origin is unclear, the module is not merged. Merging it does not prove that it is independent, and no document calls it "our own code" because it is in Rust. This section gives no legal conclusion.

**Written from documentation.** The author uses only public hardware documentation and other specifications that the project permits, with each source recorded, and tests that treat the C++ module as a closed box. Someone else does the steps that need the C++ code:

1. A **reader** writes the boundary brief: only names, types, sizes, call order, ownership, threads and errors. It has no internal code, algorithm, table, structure or comment. A second person or agent checks the brief before the author sees it. The author gets the brief, not the module plan, because the plan links to the C++ source.
2. The **author** has read neither the C++ module nor another implementation of the same function. If the author is an AI agent, this means a new session without memory, summaries or messages from anyone who read them. The author can read only the sources and tests on the approved list. `engine/`, the fork, `references/`, their Git history and open web searches are blocked. The access log is kept. A new agent name is not enough. An agent that has read the code may be a reader or reviewer, but not the author.
3. The author sees test inputs, expected results and differences, but no explanation that comes from the C++ code. A reviewer who is not the author compares the code for similarities and sends back only "pass", "stop" or a test result.
4. The origin record names the people and agent sessions in each role. It lists what each person or agent was allowed to read, what the author received and when, and the AI disclosure (ADR-0007). It also includes the checked access log. **The training data of an AI model cannot be checked.** The record says so, and the maintainer decides whether an AI author is acceptable for that module.

If a rule is broken or a record is missing, work stops and the code is not merged. The maintainer may approve a new start with another author and without the old code. The old code is not kept under another label, unless a full review finds every source and each one is approved under its own rules.

**Translated from this engine.** This is possible only if A4 allows it. It is a translation even if no line looks the same. Before anyone reads a file to translate it, an approved task names each file, its full 40-character commit, and the ADR and task that approve it. Rules 1 to 4 and 6 to 8 of ADR-0013, section 4, apply, including a review of each file, its notices and a dated change notice. The origin record has every field of rule 5. Its place is approved first, because `engine/PROVENANCE.toml` is planned only for Delivery 3 (`TASK-506`). The licence of the new files and crate is also decided and recorded first. Material with an open origin question is not translated. The same applies if the material cites a source that the rules do not allow, until the result of that check is recorded.

**From PCSX2 or another third party.** The licence rules, ADR-0013 and A4 apply, and each port needs an approved pilot. This ADR approves none. Combining this with another type also needs approval for each source. Calling the result a translation of this engine is not enough.

### 5. Technical rules

- On desktop systems, in-process modules run only in the engine process, and prebuilt programs run in their own child process. On Android, ADR-0018 applies. No module is linked or loaded into the launcher. A process boundary is not a sandbox. The missing limits listed in ADR-0014 also apply to new programs and modules, and no module may weaken a protection.
- Modules have no per-game logic. Game-specific code in the C++ module is not copied without its own decision.
- The C interface is versioned and follows ADR-0014, section 4. Both sides check lengths, pointers, alignment, values, ownership, threads and errors. Bindings are generated. The pilot proposes how, because `TASK-519` allows no new dependency. `unsafe` stays in one small, approved crate with its own lint table, safety comments, tests and specialist review.
- Rust code catches a panic before it reaches C++ and returns an error, and the run then stops. A C++ exception never reaches Rust. Builds use panic unwinding so that the panic can be caught. Panics that cannot be caught end the engine process, not the launcher.
- A library or program is checked before use and loaded only from its verified location, never through a search path. A missing file, wrong hash or wrong version stops with a clear error. **It never switches to the C++ version without saying so.**
- Parsers and the C interface get tests with hostile input, sanitisers and limited fuzzing. Adding a fuzzing tool needs approval.
- The pilot proposes where the Rust code goes. Until a reviewed change to ADR-0014, `engine/` does not depend on workspace crates. No launcher crate depends on a module crate.
- **The exact set of modules is part of the engine's identity.** Today, `EngineRef` records only the kind, the commit and the toolchain hash. Two sets of modules must never have the same `EngineRef`, and their results are never merged. The way to record them, and any change to the pins, build records or shared definitions, is approved before the first module can be used in a build.

### 6. Replacement and going back

The parity rule of ADR-0014, section 8, applies in full. In addition:

- A module is tested alone, and together with every module that is already the default. Tests cover each target where it will be used. A target without passing results keeps the C++ module.
- A module becomes the default only after its tests, limits, security review and origin review pass, and the maintainer approves the change. The maintainer tests real titles on each target before the default changes; agents never run games. A comparison that passes does not show that a game works.
- Until the C++ module is removed, a tested setting can select it. Changing this setting needs a new build with its own `EngineRef`.
- The C++ module may be removed only after its replacement has been in a release. It needs the maintainer's approval and its own commit. After that, users can go back through an older pin that still works. Restoring the module also needs a tested revert and a new pin. Published pins and files stay available.

## Decision drivers

- The maintainer's direction, including the parts that this ADR does not fully deliver.
- A game should run as early as possible. The engine must work at every step, and each step must be small enough to compare and undo.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Write the whole engine in Rust before M-A | The maintainer chose modules |
| Keep today's direction (a measured reason for each module) | It does not change the direction to Rust. If A1 is no, the measured reason stays, but the route is still by modules |
| Translate all of the C++ automatically | It keeps the origin questions and needs the translation rules. A lot of `unsafe` code is likely, but this has not been measured |
| Run the Rust engine inside the launcher | It removes the process boundary between the launcher and untrusted game data (ADR-0002) |

## Trade-offs and consequences

- For a long time, or permanently, the engine has C++ and Rust. Both need builds, tests and reviews.
- A fix to a C++ module that is being replaced must be made in both versions, or the module's plan must say how it is handled.
- Rust does not protect against faults in C++ code in the same process. Any safety gain is limited and has not been measured.
- Even if every engine module is replaced, generated C or C++ may still need a compiler. A build without one needs its own ADR.
- The documentation rules need separate people or sessions, and work may have to restart. Even then, they cannot prove where the code came from. Their cost has not been measured.

## Risks

| Risk | Mitigation |
| --- | --- |
| Rust work delays M-A | Nothing in M-A depends on it, and people and reviewers go to M-A first. A3 decides when Rust work may start |
| No delivery route works | The pilot comes before any module, and a no-go is a valid result |
| Origin problems move into Rust code | Separate roles, a blocked reading list, and an origin review before each merge. The limits of these checks are recorded |
| A test passes, but a game breaks | Negative tests, tests of module combinations, tests with real titles, and a way back |
| Calls between C++ and Rust are too slow | Set the limit first, and stop if it is missed |

## Validation strategy

- **Pilot:** builds and calls from generated code and from code compiled during play, where the route needs them. It also covers the wrong hash, the wrong version, a missing file, an in-process panic, offline use, cancellation, and measured limits.
- **Each module:** the parity record, a test that proves the comparison can fail, tests of switching and saves, the origin record, and the gates from A2. `specialist-compiler` or `specialist-runtime` (whichever covers the module), `specialist-security` and an origin reviewer who did not write the module review it.
- **Each release:** the notes name the Rust modules, but do not claim that a game works without a real test.

## Conditions for reconsidering

- M-A is done, and the maintainer wants to review "for now".
- The delivery pilot or two module plans in a row end in a no-go.
- A planned module cannot follow the origin rules, or the answers to A1 to A5 change.

## References

- ADR-0001, 0002, 0003, 0005, 0006, 0007, 0008, 0013, 0014, 0015, 0017 and 0018
- [EPIC-026](../plans/026-native-engine.md), sections 5.2, 6.1, 6.2, 6.7 and 6.9, Deliveries 2 to 4, and its [decisions](../plans/026-decisions.md) 4 and 9
- `docs/architecture/overview.md`, section 9; the [roadmap](../plans/00-roadmap.md), sections 2.1 and 6.4; and `FR-VISION-012` in the [vision](../prds/000-vision.md)
