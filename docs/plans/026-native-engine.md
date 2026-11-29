# EPIC-026: Native engine

## Summary

- Draft plan, written and reviewed on 2026-11-28 against `release/v0.6.0` and fork commit `955a125`. Nothing here is implemented.
- Note of 2026-11-28, after the survey: `release/v0.6.0` now holds the launcher half of EPIC-021, the app part of EPIC-013 and delivery 1 of EPIC-024 (launcher builds only). The findings below keep the state seen at survey time. No engine support or licence change follows from any of this.
- Goal: make the MIT engine first-party code that the project maintains. Later, improve selected parts with measured Rust modules or PCSX2 ports.
- **Delivery 1 is the first useful step.** It imports the engine with its notices and adds repeatable build and test commands. Its code is the MIT engine and its credited permissive material. It adds no GPL code and does not change the project licence.
- Delivery 0 prepares and checks the source. Engine code cannot be imported until the fork's notice work is merged, libchdr is credited correctly, and the source of the memory-card code is cleared.
- Today's adapter, fork pin and build flow stay available. EPIC-025 does not depend on this epic. User builds change only in Delivery 2, as a separate choice that can be undone.
- Later deliveries cover the licence switch, security and measurements, and PCSX2 pilots. Each needs its own approval and may end with a no-go.
- A PCSX2 port does not bring PCSX2's compatibility with it. Each port is judged only by tests chosen before work starts.
- All forty identifiers, `TASK-490` to `TASK-529`, are used.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-026` |
| Name | Native engine |
| Phase | Engine maintenance, then Phase 4 for approved new modules |
| Priority | P1 for Deliveries 0 and 1; set the others when they are scheduled |
| Size | Set for each task when it is assigned. There is no time estimate |
| Owner role | Compiler and runtime, with separate specialist review. The orchestrator handles merges, tags, releases and pushes |
| Status | `TODO`; waiting for the maintainers |
| Depends on | Deliveries 0 and 1: ADR-0014, ADR-0001, ADR-0003 and the notice work from EPIC-016. Later dependencies are listed for each delivery |
| Independent of | EPIC-025, which uses today's adapter |
| Crates touched | None in Deliveries 0 and 1. Delivery 2: `reforgeon-engine`, then `reforgeon-core`, by one agent after other work on those crates. Later crate changes are listed by task |
| Branch | `epic/026-native-engine` from the active release branch, except for the history import described in section 6.5 |
| Target release | Not assigned |
| Task block | `TASK-490` to `TASK-529`, all used. The roadmap must reserve the block before work starts |

## 2. Objective

After Delivery 1:

- `engine/` contains the reviewed source. At the import commit, its git tree is identical to the approved source tree.
- The notices and author records are present, and the approved method for keeping history passes its checks.
- Contributors can build the engine and run its disc-free tests from this repository with documented commands.
- Today's engine pin and users' builds have not changed.

After Delivery 2, new installs can use a verified engine snapshot from this repository. The old pin still works. Later deliveries are optional and can be stopped one at a time.

## 3. Value

Delivery 1 puts engine changes, project reviews and tests in one repository. Delivery 2 lets users receive those fixes. Later deliveries look for measurable improvements in safety, build time or hardware behaviour. None promises better compatibility or speed.

## 4. Requirements covered

| Requirement | Coverage |
| --- | --- |
| `FR-COMM-002`, `FR-COMM-004` to `FR-COMM-006` | Notices, sources and reviews (`TASK-491`, `TASK-492`, `TASK-496`, `TASK-505` to `TASK-514`) |
| `FR-DIST-005`, `FR-DIST-007`, `FR-DIST-012` | Licence information and engine references (`TASK-503`, `TASK-504`, `TASK-509`) |
| `FR-VISION-002` | Content checks, with no game data in fixtures (`TASK-491`, `TASK-494`, `TASK-499`) |
| Existing engine requirements | Same contract, process boundary and old pin (`TASK-502` to `TASK-504`) |

Update the traceability matrix when evidence exists. This plan closes no compatibility or performance requirement.

## 5. Scope and out of scope

### 5.1 In scope

- Preparing, checking, importing, building and testing the engine.
- A second pin, an engine snapshot and a controlled change of default.
- The approved licence switch and provenance checks.
- Security work, build measurements and small pilots with clear results.

### 5.2 Out of scope

- The EPIC-025 launcher flow and EPIC-024 launcher packages.
- A full Rust port, a new compiler back end or using PCSX2 as the application core.
- Engine support for another platform. That needs its own epic.
- Promises about compatibility, speed, accuracy or platforms without evidence.
- Distributing game builds, generated game code, discs, BIOS files or other game material.
- Agents running the engine on a game or BIOS, or reading `games/`, `bios/` or `references/`.

### 5.3 File scope

The task tables list the files each task may change. Directories marked as new belong only to the task that lists them. Everything else is read-only. Stop if a task needs another file, and update its scope before continuing.

- No two agents work on the same crate, engine subdirectory, shared build file or workflow at the same time.
- All of `engine/CMakeLists.txt` has one owner at a time.
- Work on `reforgeon-engine` follows related EPIC-015 and EPIC-021 work. Work on `reforgeon-core` also follows EPIC-025's core tasks.
- Only the orchestrator pushes to either repository, creates tags or publishes releases.

## 6. Design

### 6.1 Route

| Route | Reason | Decision |
| --- | --- | --- |
| Import C++ and improve it in place | Keeps today's behaviour and a working build | First step |
| Rewrite all of it in Rust | A large amount of behaviour would have to be proved again. Generated C++ and its compiler would remain | Not planned |
| Staged mix | Each module must justify its change | Recommended |

There are no effort estimates because no pilot has been measured.

### 6.2 Engine inventory

These figures come from git at `955a125`. C++ totals include only `.cpp` and `.hpp` files. They are the same at the local candidate `301f007`, except for 317 tracked files, 44,301 C++ lines in `runtime/src` and 13,272 in `tests`. The notes were checked against the candidate by reading the source. Nothing was built or run.

| Part | Size | Notes |
| --- | --- | --- |
| All tracked files | 316 files | Includes C++, shaders, scripts, documents and tests |
| `runtime/src` | 44,290 C++ lines, plus 2,678 WGSL lines | GS, VU, VIF, DMA, IPU, IOP, SPU2, kernel and disc. Also interpreters for the EE, VU and IOP, and code that compiles EE and VU programs while a game runs |
| `runtime/include` | 4,117 C++ lines | Headers used by the runtime and generated code |
| `recomp` | 6,988 C++ lines | EE and VU translators, executable analysis, and a separate CHD unpacker (`chdunpack`) |
| `host` | 7,536 C++ lines | Window, input, menu, sound output, crash reports and profiling, and the entry point of the browser build |
| `tests` | 13,285 C++ lines | The directory also contains Python and PowerShell tests |
| CMake | 66 `EXCLUDE_FROM_ALL` executables | Tests and tools, with none registered in CTest |
| Fork CI | Linux x86-64 and macOS arm64 | Builds and runs selected disc-free tests. It also downloads and runs ps2autotests: one test program on macOS and all of them on Linux. It has no Windows job |

`scripts/gt4_core.py` and `scripts/gow2_health.py` are named after games. `TASK-491` checks whether any game-specific code is part of the universal translator or runtime. **The runtime and the build have such code.** `runtime/include/ps2/pace.hpp` has a table with one entry for a game serial, and `runtime/src/system.cpp` looks it up at run time. `scripts/port.sh` runs `scripts/gt4_core.py` in a normal build when the disc has a file with one fixed name. These files are the same at `955a125` and in the candidate. Both conflict with the rule against per-game logic in universal code (`AGENTS.md`, `.agents/rules/architecture.md`). Both are open items in section 4.3 of `docs/engine/upstream-sync.md`, which also classifies the other files that the inventory lists.

The ps2autotests runner downloads a pinned suite that it labels ISC. This review did not check the suite's licence or files. Do not add or redistribute them before that check.

### 6.3 What PCSX2 may help with

This table compares architectures and documentation. It is not a study of PCSX2's code. File and directory names were checked at PCSX2 commit `e486160b77b33df3871b6da4c7f1d0cc339dd140`. The possible uses are **inferences** to test. Until the switch, ADR-0001 rule 5 allows reading PCSX2 code only for tests, oracle work and audits. `TASK-523` checks each file's terms before any port.

| Unit | Possible use, with an example source | What does not transfer directly | First measurable test |
| --- | --- | --- | --- |
| EE, including FPU, MMI and COP0/2 | Check instruction results, rounding and flags (`R5900OpcodeImpl.cpp`, `FPU.cpp`, `MMI.cpp`, `COP0.cpp`, `COP2.cpp`). Use separately built PCSX2 as an oracle | The interpreter and JIT around those functions, and the `vtlb` memory model, do not fit our ahead-of-time translator. Our engine also has its own EE interpreter and compiles EE code while a game runs, so a change in behaviour must match in every path | All registers, HI/LO, memory and exceptions match on synthetic instruction tests. Include delay slots, branch-likely, sign extension, overflow and unaligned access. FPU differences are listed exactly, not hidden by a tolerance |
| VU, VIF and GIF | Check pipeline hazards, Q and P timing, flags, XGKICK, unpack modes and transfer order (`VUops.cpp`, `VUflags.cpp`, `Vif_Unpack.cpp`, `Gif_Unit.cpp`) | microVU and dynamic VIF code depend on PCSX2's JIT, state and scheduler. PCSX2's arm64 directory does not show that a portable replacement exists | Registers, flags, memory, output and event order match on small synthetic programs |
| GS | Check address mapping, CLUT, pixel formats, clipping and drawing rules (`GSLocalMemory.cpp`, `GSClut.cpp`, `GSState.cpp`) | Whole renderers, texture caches and device code depend on PCSX2's state and threads. Our GPU renderer uses WGSL and wgpu. The engine also has a software renderer (`runtime/src/gs/raster.cpp`, chosen with `PS2_GS=cpu`) | Memory matches byte for byte on synthetic transfers. Pixels match for declared software-render cases. Any GPU difference has a limit for each case |
| IOP | Check CPU, DMA, timer, interrupt and SIF order (`R3000A.cpp`, `IopDma.cpp`, `IopCounters.cpp`, `Sif.cpp`) | PCSX2 normally boots from a BIOS. It also has `IopBios.cpp`, but that does not replace our BIOS-free kernel and module loader. Differences in scheduling and state also matter | Registers, memory, interrupts and event order match. Test the kernel separately against its own contract |
| SPU2 | Check ADPCM, ADSR, interpolation, mixing, reverb, DMA and interrupts (`ADSR.cpp`, `Mixer.cpp`, `Reverb.cpp`, `Dma.cpp`) | Host audio and PCSX2's timing do not transfer. An SPU2 port may not affect the Guitar Hero III stall, whose cause is unknown | Samples, registers, interrupt position and state match on synthetic voices and DMA blocks |
| IPU | Check commands, FIFO, bit alignment and conversion (`IPU.cpp`, `IPU_Fifo.cpp`, `yuv2rgb.cpp`) | `mpeg2_vlc.h` needs separate review (`GPL-2.0+`). The fork already credits BSD-licensed Play! tables. `Mdec.cpp` is for PS1 compatibility, not the PS2 IPU | Coefficients, pixels, FIFO state and errors match on generated streams, including truncated ones |
| Timing, DMA and interrupts | Check event order and edge cases (`Counters.cpp`, `Dmac.cpp`, `Hw.cpp`) | Timing depends on the whole system. One unit does not bring PCSX2's scheduler with it, and PCSX2 must not be assumed to be cycle-accurate | Event traces match at declared points, with any time limit set in advance. Stress different start offsets |
| Disc, memory card and pads | Check device commands, status and errors (`CDVD.cpp`, files under `SIO`) | Host input, GUI and emulator disc handling solve different problems. `reforgeon-disc` already reads some disc formats | Commands, results and errors match on synthetic images and cards. Damaged input has a defined result |
| Game database and patches | May help list settings to investigate | Many entries tune PCSX2 itself. Their data and source terms are unknown, and game data is outside the project's scope | Count matching fields only after the data is cleared. The result may be a no-go |

PCSX2's results come from a complete system: BIOS, scheduler, memory model, devices, renderers and per-game settings. **Porting one part does not bring PCSX2's compatibility with it.** Compare PCSX2 as a separate program. When possible, also use hardware results or an independent specification, so its mistakes are not repeated.

### 6.4 Licence and provenance

Delivery 1 follows today's licences. ADR-0013 covers the proposed GPL switch, notices, game builds and all the record fields. The first PCSX2 port waits for that switch, its legal conditions and `TASK-524`.

### 6.5 History and pin

#### Source preparation

`TASK-492` prepares a new fork branch from `955a125`. It includes both unmerged branches, `e3d07ac` and `28dd251`, and:

- fixes the libchdr notices in `containers.py` and `THIRD_PARTY_NOTICES.md`;
- clears the source of the mymc- and `mcman`-related code, including the cited revision and the AFL risk, or replaces the code under ADR-0013. If code is replaced because its source cannot be cleared, use method C unless every old copy can be left out of the imported history;
- resolves any other content that `TASK-491` marks as blocking.

It passes the fork's disc-free tests and an independent provenance review. The orchestrator pushes the approved commit and a new, immutable tag named `reforgeon-import-<commit7>`. If the commit also goes to `reforge/base`, it goes there by a normal update. Nothing already in that branch is rewritten. This full commit is called `<source>` below.

#### Import methods

| Method | Keeps | Changes or loses | Extra tool |
| --- | --- | --- | --- |
| **A: `git filter-branch`** in a throwaway copy, then a merge | Authors, dates, merges and line history. An index filter puts files under `engine/` and leaves out disallowed old paths | Commit IDs change and 22 commit signatures are lost. Hashes in commit messages still name the originals. Git warns about this command's pitfalls, so it runs once on a copy and every result is checked | No. It comes with git |
| **B: `git filter-repo`** in a throwaway copy, then a merge | The same result, with a generated commit map. Uses `--to-subdirectory-filter`, path filters, `--prune-empty=never`, `--prune-degenerate=never` and `--preserve-commit-hashes` | Commit IDs and signatures change as with A. Without those options, empty commits or degenerate merges may be removed, or hashes in messages changed. It was not installed or run in this review | Yes. It needs approval, a pinned version and its SHA-256 |
| **C: one import commit** | Files, notices, an author list and a link to `<source>`. Full history stays in the fork and backup bundle | No earlier line history in this repository. The import commit must not be described as the original authorship | No |
| `git subtree add` without `--squash` | Original commit IDs and signatures. In a small test, `git blame` kept the original authors and `git log --follow` found the old commits | A plain path log stopped at the import. This method also keeps the deleted game patch in history, so it **fails the content rule** and must not be used for this source | No, where git includes it |

Recommendation: A if the history exception is approved, otherwise C. Choose B if the maintainers prefer that tool or if A fails its checks. Two small tests of A used made-up repositories. One contained a merge and a commit that changed only the removed file. A kept every commit and the merge, removed the file from history, and matched the final source tree exactly. The linear test also kept author and committer names and dates. The real engine history was not tested.

#### Required checks

- Work from a fresh clone of `<source>`, with no push address. Never rewrite a working clone or an existing ref.
- The imported tree must equal `<source>^{tree}`. Compare file modes as well as contents.
- For A and B, compare every commit in the mapped history: parents, author and committer names, emails, dates, time zones and messages. Only the approved path change, removed paths, IDs and signatures may differ. Also compare the number of commits and merges. A must create a full commit map, because it does not make one that can be committed directly.
- Scan **every object that the import adds**, not only the current files. Check path rules, file types, sizes, suspicious content, local paths, licence notices and sources. Commands such as `git rev-list --objects` find paths that `git log -- <path>` can miss in merged history. Git blob IDs must be opened to check content.
- `docs/urban-reign/AE4BEBD3.pnach` and its README must be absent from all imported history. The final file-name check passed for the 316 files at `955a125`. Repeat it for `<source>`. It does not check contents or history.
- Keep the original author metadata, including email addresses, as published in the fork. Do not copy them into the import record. If that metadata cannot be accepted here, choose C. Never rewrite authorship.
- The fork's README has a personal contact. Before an import, a maintainer must decide whether it may stay and how any change is made, and record the decision without repeating the contact. With methods A and B, the decision also covers every older version that holds it. **No decision is recorded yet.**
- Do not import tags or run imported CI files. Keep the original history in the fork and the maintainers' bundle, and test that the bundle can be restored.

#### Getting the import into `main`

- A and B need a one-time exception to linear history. Their pull request starts from `main` and comes between releases. First add the root notices and repository checks. Next, add the engine using an unrelated-history merge. Then merge the pull request with a merge commit.
- Do not rebase, squash or add this history to a release branch. The fork has 319 commits before source preparation. Project policy records GitHub's limit for rebase merges as 100.
- On 2026-11-28, GitHub allowed merge commits in this repository. Check the settings and branch protection again before starting. Do not change them without approval.
- Cut the next release branch after the import. Before that, rebase or finish any branch based on the old `main`.
- C uses one commit through the normal linear process. It needs no history exception.

#### Pin and updates

- The current pin format already works. `TASK-503` adds a second pin with a commit, URL, file size, hash and toolchain. No source kind, pin format or contract change is needed.
- Build the snapshot from `<commit>:engine`, with one fixed top-level directory, a fixed `--mtime` and recorded git and gzip versions. Because git uses the current time for a tree without `--mtime`, a build without it is not repeatable. Build it twice and compare the results. After publication, the published file and its hash are the reference.
- Publish it under an `engine-*` tag as a pre-release with `--latest=false`. Before and after, check that the launcher release is still marked as latest. ADR-0012 relies on that. The tag must not match the launcher release workflow (`v*.*.*`).
- The released `v0.5.0` pin uses the fork's `reforge-base-955a125` file. Without signing in, its URL returned 200 on 2026-11-28. Its contents were not downloaded or hashed in this review. Keep that URL, file, tag and pin. A later version cannot change an installed version's URL.
- Adding a pin does not make anyone use it. In `release/v0.6.0`, `engine.commit` has no default. EPIC-025 expects a separate follow-up to set one. `TASK-504` changes that default only after EPIC-025's core work is complete, and the old pin can still be chosen.
- Freezing means stopping normal fork changes. Archiving makes the GitHub repository read-only. Both need maintainer approval and the checks in `TASK-528`.

### 6.6 Security and process isolation

- The engine remains a child process. Today it has a private disc copy, a clean environment, run-time and log limits, and process-tree termination. It has **no job object or memory limit**, and can keep running if the launcher crashes. `TASK-501` records this gap and tests the current protections.
- Before Delivery 2 changes the default, the maintainers decide whether to fix the gap first or record it as an open risk. Neither choice may weaken a current protection. A job object may need `unsafe` or a new dependency, and either needs approval.
- The process boundary is not a sandbox. Any later restriction on the child needs a design and tests for each platform.
- During exploration, the build starts the game with the private disc copy. Pre-extracting files could reduce the translator's work, but would not keep the engine away from the disc.
- Test hostile names, sizes, overflow, alignment, truncated data, unsupported instructions, generated text, compiler arguments and run-time libraries. Unsupported input must fail with a clear message.
- Run ASan and UBSan on disc-free tests where they work. Fuzz parsers with limits on time and memory, using synthetic data only. A fix needs a regression test.

### 6.7 Rust modules, `unsafe` and FFI

- Delivery 4 looks for one small, testable module. Reusing `reforgeon-disc` is one option, not a foregone conclusion.
- The toolchain that the launcher prepares has no Rust compiler (`docs/engine/pin-record.md`, section 4), and the plan cannot assume that the user's computer has one. A Rust library in the game would have to be prebuilt for the pinned ABI, or the toolchain change would need separate approval. A possible Windows target is `x86_64-pc-windows-gnullvm`, but nobody has tested whether it works with this toolchain.
- If no delivery method is approved, the Rust work is a no-go and `TASK-519` to `TASK-521` are skipped. `TASK-522` records why.
- The first FFI crate needs acceptance of the Proposed part of ADR-0006 and its own lint table. Add only the interface that the chosen module needs.

### 6.8 Toolchain, build time, size and platforms

- Delivery 1 changes neither the user's toolchain nor download size. Record its clone, source archive, snapshot and CI measurements. Set limits from those results.
- The recorded synthetic build took 1 second to translate, 6 seconds to configure and 30 seconds to build on one Windows computer. This does not show how long the runtime takes to compile.
- `TASK-517` measures the runtime and the generated code separately, at least five times each, with and without prepared build files. It records the environment and spread. Set the minimum useful saving before measuring.
- A prebuilt library needs compatible compilers, standard libraries, CPU options and headers. It also needs notices, source information and a rebuild from source. Code translated during play may still need the local compiler.
- The EPIC-024 branch now includes launcher builds for Windows, Linux and macOS on x64 and arm64. The engine has a built-in toolchain only for Windows x86-64. A launcher build or fork CI run does not make the engine supported.

### 6.9 Effect on other epics

| Epic | Effect |
| --- | --- |
| EPIC-014 | Can compare synthetic results with a separate oracle process. Its privacy and permission rules stay |
| EPIC-015 | Its investigation and manual limits stay. After Delivery 1, a future fix can be a separate `engine/` task. No SPU2 fix is assumed |
| EPIC-016 | Attribution, audit, pin and recovery duties stay. `TASK-492` combines its two branches. Regular upstream checks continue until the fork is frozen, even when nothing is merged |
| EPIC-017 and EPIC-023 | Engine files stay out of launcher packages unless separately approved. Engine snapshots never replace `releases/latest` |
| EPIC-021 | Its launcher work is unchanged. `TASK-385` to `TASK-389` may move to `engine/` after Delivery 1, if their plan and scope are updated |
| EPIC-024 | Its launcher packages and platform claims are unchanged. CI work is done one change at a time |
| EPIC-025 | Continues on the current adapter and is not blocked. `TASK-504` changes the default only after its core work and the separate default task |

## 7. Public contracts

- Deliveries 0 to 2 do not change `engine_contract_version`, the manifest, the events, the engine kind or the pin format.
- `engine.commit` continues to choose a trusted built-in pin. If the default changes, saved and explicit choices stay unchanged. Build results always record their exact engine.
- Records from different pins are never combined.
- `engine/PROVENANCE.toml` follows ADR-0013. Its format is documented before the first port.
- Any FFI, output, event or other public change must update its design document first.

## 8. Tasks

Each task produces one reviewed change or record. Commits use `Refs: EPIC-026 TASK-NNN`. In commands, `PY` means `python -I`, `MD` means `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc`, and values in angle brackets are supplied by the operator. Commands run from the repository root, and commands for new tools must be added by their task. Tasks may start only after the dependencies shown.

### 8.1 Delivery 0: prepare and check the source

Can start after decisions 1 to 3 in `026-decisions.md`. No engine code is added here.

| Task | Depends on | Objective and exact files | Verify | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-490` | Maintainer review | Add the ADRs as Proposed, then record only the decisions actually made. Update `docs/adrs/0013-gpl-licence-and-native-engine.md`, `docs/adrs/0014-native-engine-architecture.md`, `docs/adrs/README.md`, this plan, `docs/plans/00-roadmap.md`, and dated scope notes in plans 015, 016, 021, 024 and 025. If needed, describe the one-time exception in `.agents/rules/git-and-branches.md` and `docs/development/policies.md` | `MD "docs/**/*.md" ".agents/**/*.md"` | Passes. ADR-0014 is Accepted before Delivery 1. ADR-0013 may stay Proposed. The task block is reserved and EPIC-025 stays independent |
| `TASK-491` | `TASK-490` | Create `tools/engine-import/inventory.py`, `tools/engine-import/tests/test_inventory.py` and `docs/engine/licence-inventory.md`. Review current files and every historical version. Do not copy content or emails into the report | `PY -m unittest discover -s tools/engine-import/tests -p "test_inventory.py"` and `PY tools/engine-import/inventory.py --repo <fork> --base 955a125 --candidate <candidate> --report docs/engine/licence-inventory.md --force`. Exit code 1 means that the report was written and that something blocks the import | Covers every blob once, with its paths and licence status. Finds the old patch and tests ambiguous licences, hidden paths and missing notices. Reports game-specific code. An unresolved file blocks the import |
| `TASK-492` | `TASK-491` | Prepare the fork source described in section 6.5, using only the files in its two existing branches and the files that the inventory requires. Record the approval in `docs/engine/upstream-sync.md`. The orchestrator pushes | `git -C <fork> merge-base --is-ancestor e3d07ac <source> && git -C <fork> grep -F "Romain Tisserand" <source> -- THIRD_PARTY_NOTICES.md && git -C <fork> grep -F "Romain Tisserand" <source> -- tools/ps2_disc_toolkit/containers.py`, then the inventory command above with `--candidate <source>` and the fork's disc-free tests | `e3d07ac` is an ancestor. `28dd251` is an ancestor, or an equivalent patch is recorded. Both files contain the libchdr notice, and review checks its full terms. mymc, `mcman` and all blocking files are cleared. The tag is immutable and no old ref was rewritten |
| `TASK-493` | `TASK-490` | Prepare the B and P questions in `docs/legal/counsel-questions.md`, without private advice. This may run in parallel and does not block Delivery 1 | `MD docs/legal/counsel-questions.md` | Passes. Every question has its sources, scope, owner and public status |

### 8.2 Delivery 1: import the engine

Starts after `TASK-490` to `TASK-492`. It is limited to the approved MIT and credited permissive source. Users keep today's pin.

| Task | Depends on | Objective and exact files | Verify | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-494` | `TASK-491` | Add `tools/engine-import/import_engine.py` and `tools/engine-import/tests/test_import_engine.py` for the approved method. Check the source, commit graph, author data, every added object, the tree and the commit map | `PY -m unittest discover -s tools/engine-import/tests` | Tests cover merges, empty commits, time zones, executable files, deleted content and changed authors. It refuses shared clones, working clones, existing output and unexpected content |
| `TASK-495` | `TASK-492`, `TASK-494`, `TASK-496` | The orchestrator imports `engine/` using section 6.5 and adds `docs/engine/import-record.md`. A and B also add `docs/engine/import-commit-map.tsv` | `PY tools/engine-import/import_engine.py verify --source-repo <fork> --source <source> --target HEAD --method <method>`, and `PY tools/release/check_content.py . --kind tree` | The tree matches exactly. The check finds the import commit and compares its `engine/` tree, so later changes do not affect the result. A and B also match all permitted history fields. All added objects pass. The fork and old pin are unchanged |
| `TASK-496` | `TASK-492` | **Before adding any engine file** to the import pull request, update the root `THIRD_PARTY_NOTICES.md`, add `docs/engine/AUTHORS.md` with public author names but no emails, update the engine entry in `CREDITS.md` if it is present, and change `AGENTS.md`, `.agents/rules/cpp.md`, `.agents/rules/architecture.md`, `docs/architecture/overview.md`, and only the Markdown lint exclusion in `.github/workflows/ci.yml` | `PY tools/release/check_notices.py`, `MD "**/*.md" "!target/**" "!**/node_modules/**" "!site/dist/**" "!engine/**"` and `PY tools/release/check_workflows.py .github/workflows/ci.yml` | The complete notices are in place before engine files are added. Documents state where the engine is and which pin users still have. Only unchanged imported documents are exempt from the project's Markdown style. No licence label changes |
| `TASK-497` | `TASK-495` | Add `tools/engine/build.py`, `tools/engine/tests/test_build.py` and `docs/engine/in-tree-build.md`. Register existing disc-free C++ tests in `engine/CMakeLists.txt` without changing test code. Use CTest labels for limits and list other tests separately | `PY -m unittest discover -s tools/engine/tests` and `PY tools/engine/build.py --toolchain <verified-toolchain> --build-dir <scratch> --test` | A clean build and the CTest suite pass with no silent skips. Each of the 66 targets is listed as a registered test, a tool, or an unavailable test with its reason. Existing Python tests run or are listed as unavailable |
| `TASK-498` | `TASK-497` | Add `.github/workflows/engine.yml` for repeatable builds and disc-free tests, with each runner's limits. Pin every action, use read-only permissions, and put no user data in caches. Record clone, archive and CI measurements in `docs/engine/in-tree-build.md`. Run the workspace checks | `PY tools/release/check_workflows.py .github/workflows/engine.yml`, then AC-1 | The workflow check passes. A real run is linked for each platform that claims a pass. Missing runs stay open. Today's pin still builds through the adapter in the owner's synthetic check |

**Delivery 1 gate:** AC-1 to AC-6 pass. The owner's synthetic check with the old pin is recorded. If a check fails, remove `engine/` with a reviewed revert. Reverting a history import also needs the correct merge parent. The old pin and EPIC-025 continue either way. Reverting leaves old objects in git history. If disallowed material gets in, stop publication and report it. Do not rewrite shared history without the maintainer's explicit approval.

### 8.3 Delivery 2: ship engine fixes

Starts after Delivery 1 and decision 4. It does not change the licence or depend on PCSX2.

| Task | Depends on | Objective and exact files | Verify | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-499` | `TASK-498` | Add comparison tools in `tools/parity/run.py`, `tools/parity/compare.py` and `tools/parity/tests/`, plus `docs/engine/parity.md`. Use only synthetic or cleared fixtures | `PY -m unittest discover -s tools/parity/tests` | Matching records pass. Changed, missing, extra, skipped or unsupported results fail, unless the fixture listed them in advance |
| `TASK-500` | `TASK-499` | Record the same Windows tests for the current pin and `<source>` in `tools/parity/baseline/windows-x64.json` and `docs/engine/parity.md`. The owner runs any manual step | `PY tools/parity/compare.py tools/parity/baseline/windows-x64.json <new-record>` | Exact results match. Any difference caused by source preparation is explained and reviewed. Versions, toolchain, skipped tests and fallback use are recorded |
| `TASK-501` | `TASK-498` | Add `tools/engine/snapshot.py` and `tools/engine/tests/test_snapshot.py`. Record current isolation, missing limits and tests in `docs/engine/security-baseline.md` and `docs/security/threat-model.md` | `PY -m unittest discover -s tools/engine/tests -p "test_snapshot.py"`, and `cargo test -p reforgeon-engine` | Two builds with the same inputs match. Required notices and the correct top-level directory are present, with no disallowed files. Today's protections pass, and B-6 is listed accurately |
| `TASK-502` | `TASK-501` | In `crates/reforgeon-engine/tests/in_tree_snapshot.rs` and test support, show that the existing pin format accepts the new archive layout. Keep the old layout. Change production code only if a test finds a defect and the scope is updated | `cargo test -p reforgeon-engine --test in_tree_snapshot --test prepare --test prepare_portable` | Both layouts prepare. Tampered, oversized and unsafe archives fail. The contract, isolation and cancellation do not change |
| `TASK-503` | `TASK-500`, `TASK-502`, decision 4 | The orchestrator publishes the snapshot as described in section 6.5, then adds a **second** pin in `crates/reforgeon-engine/src/builtin_pin.toml` and updates `crates/reforgeon-engine/tests/builtin_pin.rs`, `docs/engine/pin-record.md`, `docs/engine/upstream-sync.md`, `docs/engine/redistribution-review.md` and the engine notice in `THIRD_PARTY_NOTICES.md` | `cargo test -p reforgeon-engine --test builtin_pin --test drift`, `PY tools/release/check_notices.py`, and anonymous download and hash checks for both files | Before publication, the snapshot's notices and redistribution review are approved. Both pins work. The launcher release is still latest. If checks fail, do not add the new pin or change the default |
| `TASK-504` | `TASK-503`, the separate default task and EPIC-025's core work | After choosing how to handle B-6, change only the default selection in `crates/reforgeon-core/src/settings.rs`. Add tests in `crates/reforgeon-core/tests/engine_default.rs` and record the owner's results in `docs/engine/pin-record.md`. Keep explicit choices and old builds | `cargo test -p reforgeon-core --test engine_default`, then AC-1 and the owner checks for both pins | New installs use the new pin. Existing choices do not change. Prepare, verify, an offline repeat, and a synthetic build and run pass. To go back, restore the old default and keep both pins. If unresolved risks are not accepted, keep the old default |

### 8.4 Delivery 3: switch the licence

Starts after Delivery 1 and can run after or alongside Delivery 2, if their files do not overlap. It waits for ADR-0013, decisions 5 to 7 and its switch conditions. A no-go leaves the current licences in place.

| Task | Depends on | Objective and exact files | Verify | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-505` | `TASK-498`, ADR-0013 | Add `tools/provenance/check_provenance.py`, `tools/provenance/check_spdx.py` and tests in `tools/provenance/tests/` | `PY -m unittest discover -s tools/provenance/tests` | Every field and failure in ADR-0013 is tested, including deprecated SPDX identifiers, changed notices, missing dates, split files and mixed licences |
| `TASK-506` | `TASK-505` | Add `docs/engine/provenance.md` and an empty `engine/PROVENANCE.toml`. Prepare the pull-request checklist in `.github/PULL_REQUEST_TEMPLATE.md` | `PY tools/provenance/check_provenance.py --root . && MD docs/engine/provenance.md .github/PULL_REQUEST_TEMPLATE.md` | The records match ADR-0013. No ported code is claimed |
| `TASK-507` | `TASK-505` | Update the root licence-text files and list the headers that need attention in `docs/engine/licence-inventory.md`. Do not automatically change inherited headers | `PY tools/provenance/check_spdx.py --root . && MD docs/engine/licence-inventory.md` | Each listed file has known terms or a documented exception. Inherited notices match their source |
| `TASK-508` | `TASK-507`, switch approval | Prepare licence metadata in the root and crate `Cargo.toml` files, `extensions/gh3/Cargo.toml`, affected lock files, engine metadata, `deny.toml` and `LICENSE.md` | `cargo metadata --no-deps --format-version 1 && cargo metadata --manifest-path extensions/gh3/Cargo.toml --no-deps --format-version 1`, then `cargo deny check licenses` in both workspaces, using the reviewed configuration | Every project package uses its approved expression. Third-party GPL crates are not generally allowed |
| `TASK-509` | `TASK-508` | Update the release-check files and user documents listed in ADR-0013, including the generated notices and the source information in each package | `PY -m unittest discover -s tools/release/tests && PY tools/release/check_notices.py` | Licence, notice, SBOM and package tests pass. Each distributed file has the correct terms and source information, with no bundled DXC files |
| `TASK-510` | `TASK-508` | Update the user and design documents listed in ADR-0013, except files assigned to `TASK-509`. Review each match in context | `MD README.md CONTRIBUTING.md LICENSE.md "docs/**/*.md" "site/content/**/*.md"`, plus the site build check | Current statements agree. No text gives legal advice or suggests that game builds may be shared. Historical statements stay |
| `TASK-511` | `TASK-508` | Update the agent, review and dependency rules listed in ADR-0013. Reading rules still follow ADR-0001 until the switch | `MD AGENTS.md REVIEW.md ".agents/**/*.md" ".claude/agents/*.md"` | Rules and agent instructions agree. Permission to port covers only approved tasks, files and commits |
| `TASK-512` | `TASK-509` to `TASK-511` | Add `tools/provenance/stale_statements.py` and its tests. Review old claims in the root files, docs, site, rules, release tools and both workspaces. Resolve remaining matches in their listed files | `PY -m unittest discover -s tools/provenance/tests -p "test_stale_statements.py" && PY tools/provenance/stale_statements.py --root .` | Each match is correct, updated or a listed historical record. Tests show that outdated current claims fail |
| `TASK-513` | `TASK-505` to `TASK-512` | Add the checks to `.github/workflows/ci.yml`, `deny.yml`, `release-check.yml` and `release.yml`, after other work on those files | `PY tools/release/check_workflows.py .github/workflows/*.yml` | Both workspaces and all package types are checked. Synthetic failures fail for the expected reason. Required repository checks need separate approval |
| `TASK-514` | `TASK-505` to `TASK-513`, all switch conditions | The orchestrator makes the switch with the final ADR status and index, `docs/legal/counsel-questions.md`, `CHANGELOG.md` and the prepared changes | All commands above, AC-1 and release package checks | The approved changes land together with every condition recorded. They can be reverted before GPL-only material is added or the new terms are published. Later reversals follow ADR-0013 and cannot revoke granted licences |

### 8.5 Delivery 4: improve safety and test optional Rust work

Starts after Delivery 2. It does not depend on Delivery 3 while all new material is compatible and distributed under the current terms. Each pilot can be skipped.

| Task | Depends on | Objective and exact files | Verify | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-515` | `TASK-504` | Add `docs/engine/module-boundaries.md`, with the data, calls, threads, timing and failure paths for each possible module | `MD docs/engine/module-boundaries.md` and an independent source review | Links each boundary to code and tests. Unknown dependencies are listed, and no module is chosen without evidence |
| `TASK-516` | `TASK-515` | Add sanitizer builds and limited fuzz tests in `engine/tests/fuzz/`, with build settings in `engine/CMakeLists.txt`, test documentation in `docs/engine/security-baseline.md`, and `.github/workflows/engine-sanitize.yml` | `PY tools/release/check_workflows.py .github/workflows/engine-sanitize.yml`, then the documented sanitizer and fuzz commands | Tests have time, memory and input limits. Synthetic seeds cover each listed parser and generated-code edge case. Every defect blocks the gate until it is fixed and has a regression test. Any engine source fix needs a separate, exact file scope |
| `TASK-517` | `TASK-504` | Add `tools/engine/measure_build.py`, its tests and `docs/engine/build-measurements.md` | `PY -m unittest discover -s tools/engine/tests -p "test_measure_build.py"`, then the measurement command in the report | At least five runs per case are reported with their spread. The minimum saving and maximum size were set in advance. The report ends in go or no-go, and no library is shipped |
| `TASK-518` | `TASK-517` is a go, and P7 is answered if the library will be distributed | Test a prebuilt library. Add `tools/engine/prebuilt_runtime.py`, its tests, `.github/workflows/engine-prebuilt.yml` and `docs/engine/prebuilt-runtime.md`. Do not add it to a release | `PY -m unittest discover -s tools/engine/tests -p "test_prebuilt_runtime.py" && PY tools/release/check_workflows.py .github/workflows/engine-prebuilt.yml`, then the documented comparison command | Compilers, headers and CPU options match. Synthetic results match, and the saving and size meet their limits. The source build still works. Otherwise, remove the prototype and record a no-go. Distribution still needs decision 9 |
| `TASK-519` | `TASK-515`, a delivery method for Rust, acceptance of the relevant part of ADR-0006, and module approval | Add only the interface needed for the module in `crates/reforgeon-rt-abi/`. This includes its own lint table, header, tests and documentation. The task brief must also name any required workspace and lock-file changes. Do not add a dependency | `cargo test -p reforgeon-rt-abi && cargo clippy -p reforgeon-rt-abi --all-targets -- -D warnings`, plus Miri on the Rust parts it supports and the C++ interface tests | Tests cover ABI versions, invalid lengths, alignment, ownership, threads and errors. No panic or C++ exception crosses the interface. Otherwise, remove the crate and record a no-go |
| `TASK-520` | `TASK-519`, `TASK-499` and an approved module | Build one Rust module. Before work starts, name its one crate and exact source, test and adapter files. Pre-extracting build input is one option, while exploration still uses the private disc copy. Keep the old path by default | `PY tools/parity/run.py --suite <module> --output <new-record> && PY tools/parity/compare.py <baseline> <new-record>`, then the tests named in the brief | Results match exactly or within the approved limit. Negative tests fail, and no protection is lost. Otherwise, restore the old path and record a no-go |
| `TASK-521` | `TASK-520` passes | Measure the same module against its set result. Do not add another module. Record whether to keep the trial in `docs/engine/rust-module-report.md` | The approved benchmark and parity commands, and `MD docs/engine/rust-module-report.md` | The result and resource limits are met. The old path stays until removal is approved separately. Otherwise, revert `TASK-519` and `TASK-520` and record a no-go |
| `TASK-522` | `TASK-515` to `TASK-517`, with `TASK-518` to `TASK-521` completed or marked no-go | Record the delivery results in `docs/engine/hardening-report.md` | `MD docs/engine/hardening-report.md`, then AC-1 and all tests for the retained work | Each result is adopted, stopped or still open, with evidence. Skipped work is not called successful. The original path still works |

### 8.6 Delivery 5: try PCSX2 ports and review the fork

`TASK-523` to `TASK-527` start after Deliveries 2 and 3, the comparison tools, decision 8 and the P questions that apply. `TASK-528` depends only on Delivery 2 and decision 10.

| Task | Depends on | Objective and exact files | Verify | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-523` | `TASK-499`, `TASK-514` and limited approval for a survey | Pin one official PCSX2 commit in `docs/engine/pcsx2-survey.md`. Review file terms, sources, dependencies and public documentation. Compare up to three small units by expected benefit and a set test. Include no PCSX2 code | `MD docs/engine/pcsx2-survey.md` and an independent source check | Every selected file has a full source record. Unclear files are excluded. A no-go does not need a replacement |
| `TASK-524` | `TASK-523` | Approve one pilot in `docs/engine/pcsx2-pilot.md`. List its exact source and destination files, tests, fixture licences, results, limits and way back. Record the legal questions and status in `docs/legal/counsel-questions.md` | `MD docs/engine/pcsx2-pilot.md docs/legal/counsel-questions.md`, plus maintainer, legal and provenance approval | No code is read for porting before approval. The pilot covers one engine subdirectory, and measurable results are set in advance |
| `TASK-525` | `TASK-524` | Port the selected unit, if approved. Change only the exact `engine/` files and tests named by `TASK-524`, `engine/PROVENANCE.toml`, `CREDITS.md`, `THIRD_PARTY_NOTICES.md` and the named documents about GPL code. Keep the old path by default | `PY tools/provenance/check_provenance.py --root . && PY tools/release/check_notices.py`, then the approved parity run and comparison | Records and prominent dated notices are complete. Synthetic edge-case results match the approved limits. The separate code, source and licence reviews pass. If not, remove the port and its derivatives. Keep any history records that are still accurate |
| `TASK-526` | `TASK-525` passes | Compare the unit with an independent specification, hardware result or separate oracle process. Record the benefit, regressions, fallback use and limits in `docs/engine/pcsx2-pilot.md` | The approved comparison command and `MD docs/engine/pcsx2-pilot.md` | Results meet the approved limits on the named synthetic fixtures. Otherwise, restore the old path and record a no-go. No game compatibility is claimed |
| `TASK-527` | `TASK-526`, or a no-go from `TASK-523`, `TASK-524` or `TASK-525` | Decide whether to adopt the unit, stop, or propose another separately approved pilot. Record the result in `docs/engine/pcsx2-report.md`. Change the default only in a separate, approved change | `MD docs/engine/pcsx2-report.md` and AC-1 | The recorded decision matches the evidence. The old path stays until its removal is approved. Another pilot is not approved automatically |
| `TASK-528` | `TASK-504`, two launcher releases with the new pin, and decision 10 | Review the fork without changing its name, owner or public access. Before a freeze or archive, check every published pin, the tags, files, anonymous downloads, hashes and recovery copy. Update `docs/engine/upstream-sync.md` and `docs/engine/pin-record.md` | `MD docs/engine/upstream-sync.md docs/engine/pin-record.md`, plus anonymous size and SHA-256 checks and a recovery rehearsal | Nothing changes without maintainer approval. Check downloads again after a freeze or archive. If an archived download fails, unarchive the fork. Never move or delete its tags or files |
| `TASK-529` | Applicable gates above | Record each delivery in `docs/engine/native-engine-report.md`: what changed, the evidence, provenance, cost of undoing ports, open risks and next decision | `MD docs/engine/native-engine-report.md`, then AC-1 and the gate commands | Finished, stopped and postponed work is recorded separately. No compatibility claim is based only on component tests |

## 9. Test strategy

- Test the import tool on synthetic repositories, including merges, changed metadata and deleted content. Then check the real result separately.
- Before a replacement starts, record a baseline and the exact comparison. At least one changed result must fail.
- EE and VU tests cover all changed state, not just the expected destination. Include delay slots, sign extension, HI/LO, overflow, rounding, flags, alignment and unsupported instructions.
- GS, IPU and SPU2 tests compare their own output and state. Use exact integers where possible. Approved tolerances apply to one case, not a whole suite.
- Timing tests compare event order at named points. Do not infer cycle accuracy from matching frames or speed.
- Each report lists its inputs, seed, engine, toolchain, skipped tests, unsupported work and fallback use.
- Fixtures are synthetic or have a checked licence that permits redistribution. Games, BIOS files, saves and game-derived traces, images or audio are never fixtures.
- Tool tests cover Python 3.12 and 3.14, as used by the project. Owner-run results contain only public summary data.

## 10. Security

Every delivery keeps at least today's protections. The missing limits in section 6.6 are not described as protections. Parsers, generated code and run-time libraries need hostile-input tests. A process boundary is not a full sandbox. Any unsafe or FFI change needs the approvals in ADR-0006. A source or licence failure stops publication.

## 11. Performance

Record the starting point before setting a target. Compare the same source, toolchain, hardware and settings. Report every result, the middle value, the spread and any skipped run. Do not count a faster build as a success if its output, protections or fallback use get worse. No speed-up is claimed before it is measured.

## 12. Cross-platform

Windows x86-64 is the only platform with a toolchain in the current engine pin. Linux x86-64 and macOS arm64 CI jobs in the fork do not show that games run. EPIC-024 covers launcher builds on six targets, not engine support. Each engine target needs a separate epic, its own toolchain, tests and a recorded real run. Ported vector code must also match its scalar reference.

## 13. Acceptance criteria

| Id | Delivery | Criterion and command or evidence |
| --- | --- | --- |
| AC-1 | Any delivery with code | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` passes |
| AC-2 | 1 | `TASK-492` and all notice and source checks pass before any engine file enters this repository |
| AC-3 | 1 | The import verifier matches the source tree and the approved history method. Every added object passes the content check |
| AC-4 | 1 | Notices and author credits pass review and `check_notices.py`. The licence label, old pin and contract do not change |
| AC-5 | 1 | The in-tree build and every registered disc-free test pass. Missing and excluded tests are listed with reasons |
| AC-6 | 1 | The old pin passes the owner's synthetic build and run. EPIC-025 works without this epic |
| AC-7 | 2 | Both pins prepare, verify, repeat offline, build and run the synthetic program. Their contract and protections match the approved baseline |
| AC-8 | 2 | Public files match their hashes. The launcher release is still latest, and `v0.5.0` still gets its original fork snapshot |
| AC-9 | 3 | Licence metadata, notices, records, documents and packages pass their checks, and every switch condition is recorded |
| AC-10 | 4 | Each module or build trial meets its set limits or is stopped without removing the working path |
| AC-11 | 5 | Each PCSX2 trial has full records and reviews, and passes its set test or is stopped. No compatibility is assumed |
| AC-12 | Any fork change | The maintainer approved it, all published files still download, and recovery was tested. No published tag or file moved or was removed |

## 14. Required evidence

For each gate, record the reviewed commit, source, commands, exit codes, test counts, toolchain, skipped tests and unsupported work. Include the import record, baseline, hashes, notices, independent reviews and owner summaries where required. Record manual tests that were not run as **not run**. Never include private advice, local paths, emails copied into reports, game material or PCSX2 code in a survey.

## 15. Definition of done

Each delivery is complete only when its criteria, project checks and independent review pass. A later no-go can complete that delivery if its evidence and way back are recorded. It does not undo an earlier delivery. The epic is complete after `TASK-529`, once every optional task is finished, stopped or removed from the plan with approval.

## 16. Risks

| Id | Risk | Mitigation |
| --- | --- | --- |
| R-1 | Code with unclear rights is imported | Complete `TASK-491` and `TASK-492` first. Stop on unresolved files |
| R-2 | Old unwanted content enters through history | Scan every added object. Use path filters or one import commit |
| R-3 | History changes or the merge fails | Use a throwaway copy, exact checks, an approved exception and a separate pull request |
| R-4 | A snapshot breaks launcher updates | Use an `engine-*` pre-release with `--latest=false`. Check the latest release before and after |
| R-5 | Old versions lose their engine download | Keep the fork, tag and file, and test downloads and recovery |
| R-6 | Tests do not find a change in behaviour | Use negative tests, independent results and separate reviews |
| R-7 | Native code weakens isolation | Keep current limits, record the missing ones and add hostile-input tests |
| R-8 | A Rust module needs a compiler users do not have | Approve a delivery method first, or stop the work |
| R-9 | PCSX2 changes do not improve a useful result | Set one test in advance, keep the old path and allow a no-go |
| R-10 | Parallel work changes the same file | Allow one owner for each crate, engine subdirectory, build file or workflow |

## 17. Stop conditions

Stop and report if:

- a needed decision, source record or legal answer is missing;
- notices would be changed or removed, or a file has unclear or disallowed terms;
- import checks find different source, history or added content;
- a tool, dependency, `unsafe` use, contract or file outside the approved scope is needed;
- a protection would be weakened, or the old pin would stop working;
- the comparison has no valid reference or fails for an unknown reason;
- the work needs private game material, or an agent would have to run a game or BIOS;
- a published tag, release file or fork branch would be rewritten, moved or deleted.

## 18. Rollback

| Delivery | Way back | No-go result |
| --- | --- | --- |
| 0 | Keep working from the current fork. Do not rewrite shared branches or tags | Do not import |
| 1 | Revert the files in a reviewed change. A merge needs its correct parent. Old objects remain in history | Keep the fork workflow and current pin |
| 2 | Restore the previous default and keep both pins. Saved choices do not change | Do not publish the snapshot or change the default |
| 3 | Revert before GPL-only code or new licence terms are published. After that, follow ADR-0013 | Keep the current licences and ban PCSX2 ports |
| 4 | Remove each trial and use the old path | Keep the old path and source build |
| 5 | Remove the port and its derivatives, and restore the old path. Published permissions and records stay | Do not change the default or start another pilot |

## 19. Order and parallel work

Delivery 1 comes after `TASK-490` to `TASK-492`. `TASK-493` may run separately. In Delivery 1, the order is `TASK-494` and `TASK-496`, then `TASK-495`, `TASK-497` and `TASK-498`. Although `TASK-495` has a lower number, **`TASK-496` must land before it** in the import pull request.

In Delivery 2, `TASK-499` and `TASK-501` can run in parallel after `TASK-498`. The Windows records in `TASK-500` follow `TASK-499`. One agent handles `TASK-502`, then `TASK-503`, and finally `TASK-504`. The last task starts only when the EPIC-025 core work and separate default task are complete.

In Delivery 3, `TASK-506` and `TASK-507` may run in parallel after `TASK-505`. `TASK-508` follows. `TASK-509` to `TASK-511` may then run in parallel because their files do not overlap. The remaining tasks are sequential.

In Delivery 4, `TASK-515` and `TASK-517` may run in parallel. `TASK-516` follows `TASK-515`. The rest depend on the results shown in the table. Adding or changing a Rust crate is always sequential.

In Delivery 5, `TASK-523` to `TASK-527` are sequential. `TASK-528` is independent of PCSX2 but waits for its own conditions. `TASK-529` comes last.

For work shared with other epics, one person owns each crate, engine subdirectory, shared build file or workflow until it is integrated. This includes `reforgeon-engine` work from EPIC-015 and EPIC-021, EPIC-025 core work, and CI work from EPIC-024.

## 20. Hand-off for review

Each delivery gives the specialist its approved decisions, task scope, base and final commits, public contracts, source and evidence records, commands and results, missing tests, known risks and rollback evidence. The reviewer checks the final commit separately. Approval applies only to that commit. The orchestrator then handles integration and every public action.
