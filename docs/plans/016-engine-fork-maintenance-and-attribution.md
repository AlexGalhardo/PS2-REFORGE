# EPIC-016: Engine fork maintenance and attribution

## Summary

- Detailed plan, written on 2026-11-28 from the first real build of the fork (spike S1 follow-up). Nothing in this file is implemented. It replaces the summary form.
- Goal: turn the engine fork from "a repository that exists" into a pinned, verified, attributed and maintainable artifact, so that `reforgeon engine prepare` can prepare a real engine on Windows 11 and roadmap blocker B-1 is closed.
- Decisions taken by the maintainers (D-041) and followed here: pin the audited commit `955a125621343c5dfbb08d3e9724fea4d6bfb299` first; publish it as a tag and a release asset whose hash is the pin; pin nine toolchain archives (six from the engine's portable script, three fetched by its setup script) and verify all nine in `prepare`; always pass `--native-only`; fork notices credit the third-party material conservatively; the `ps2vuregtest` link error is fixed in the fork; nothing from the fork, DXC, MinGit or BusyBox is redistributed before a review.
- Two repositories are involved. The Rust work lives in this repository (`reforgeon-engine`, one small change in `reforgeon-core`, new documents under `docs/engine/`). The attribution, notice and test fixes live in the fork on their own branches. A senior prepares fork commits locally; **only the orchestrator pushes** branches, the tag and the release asset.
- Twenty tasks in the block `TASK-290` to `TASK-309`: fifteen automated, two prepared-then-pushed by the orchestrator (`TASK-291`, `TASK-309`), one local network smoke (`TASK-306`), one synthetic build smoke (`TASK-307`) and one owner-only manual step with a real disc (`TASK-308`).
- Key finding that changes the existing code: the adapter currently unpacks toolchain archives itself into `tools/portable/<name>/` and puts `tools/portable/bin` on the child `PATH`. The real fork layout is different (section 6.2), so `TASK-296` and `TASK-298` replace that with the engine's own script and the real directory list.
- Public document rules apply: no local paths, no disc hashes, no game content. The synthetic smoke uses a four-instruction program that the build step writes itself, never game data (ADR-0004).
- Note of 2026-11-28: EPIC-026 `TASK-492` combines the two fork branches of this plan into one new source commit. The attribution, audit, pin and recovery duties here stay, and the regular upstream checks continue until the fork is frozen, even when nothing is merged.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-016` |
| Name | Engine fork maintenance and attribution |
| Phase | 1 First Native Execution (pin, attribution, prepare) and 3 Compatibility Expansion (fixes, sync routine) |
| Milestone | M1a (the real pin); sync routine and fixes continue after |
| Priority | P1 |
| Size | M for the Rust and document work, plus fork work of S each; the epic is split into the five groups of section 8 so that each group fits one session |
| Owner role | Senior, platform and C++ (fork); Senior, Rust systems for `TASK-292` to `TASK-300` |
| Status | `TODO` (maintainer decisions D-041 taken; the orchestrator updates this field) |
| Depends on | `EPIC-004` (engine adapter, integrated), `EPIC-007` (core layout, integrated); maintainer decision D-041 |
| Crates touched | `crates/reforgeon-engine/` (pin, prepare, launcher, tests), `crates/reforgeon-core/src/layout.rs` and `src/engine_service.rs` (the 12-digit directory only), new `docs/engine/`; outside this repository: the engine fork on branches `reforge/attribution` and `reforgeon/fix-vuregtest` |
| Branch | `epic/016-engine-fork-pin` from the active release branch (this repository); `reforge/attribution` and `reforgeon/fix-vuregtest` in the fork, from `reforgeon/base` |
| Target release | Before the `v0.1.0` acceptance smoke check; `TASK-309` after review of the fork branches |
| Wave | To be set by the orchestrator |
| Task identifier block | `TASK-290` to `TASK-309` (all twenty used). Settled by the roadmap of 2026-11-28: EPIC-016 keeps this block, EPIC-021 sits at `TASK-370` to `TASK-389`, EPIC-022 at `TASK-390` to `TASK-409` and EPIC-020 moved to `TASK-410` to `TASK-429` (open question O-1 is closed) |

## 2. Objective

After this epic: the fork has a tag `reforge-base-955a125` and a release asset (a deterministic source archive) whose SHA-256 is recorded in `PinSet::builtin()`; the built-in pin carries the nine toolchain archives with their SHA-256 and sizes and a toolchain manifest hash that a test recomputes independently; `reforgeon engine prepare` verifies all nine archives before anything is unpacked or executed, hands them to the engine's scripts as pre-seeded files so that the scripts download nothing, and always runs the setup script with `--native-only`; the engine directory uses the first 12 digits of the commit; the child `PATH` is the real list of toolchain directories; the fork carries a NOTICE file and attribution comments at the third-party tables and its `ps2vuregtest` target links; a written synchronisation routine with an audit record per pin exists; and a redistribution review gate stands in front of EPIC-017. A real `engine prepare` and a no-disc synthetic build and run are recorded as aggregates. The real-disc smoke check stays a manual step for the owner.

## 3. Value

Closes blocker B-1: without this epic `PinSet::builtin()` is empty and no real engine can be prepared, so the `v0.1.0` smoke check cannot run. It also settles ADR-0003 consequences 4, 5 and 7 (attribution first, a synchronisation plan, an audited pin) and fixes a supply-chain gap found by the build (three libraries fetched by the engine's own scripts were not covered by any pin).

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-COMM-002`, `FR-COMM-004` to `FR-COMM-006` | Fork NOTICE, attribution at the tables, audit record per pin (`TASK-301`, `TASK-302`, `TASK-304`) | ADR-0003 | none |
| `FR-DIST-007` | Pin record with commit, snapshot hash, toolchain hashes (`TASK-290`, `TASK-293`) | ADR-0003, ADR-0005 | SDD-030 |
| `FR-DIST-012` | Redistribution review gate (`TASK-305`); nothing is redistributed meanwhile | ADR-0003, ADR-0005 | SDD-030 |
| `FR-RECOMP-016`, `FR-RECOMP-017` | A real pinned, verified, prepared engine and a synthetic build (`TASK-293` to `TASK-300`, `TASK-306`, `TASK-307`); the disc part is `TASK-308` | ADR-0002, ADR-0003 | SDD-030 |
| `FR-VISION-012`, `FR-UPD-005` | Upstream synchronisation routine with a recorded outcome even when nothing is merged (`TASK-304`) | ADR-0003 | none |

The matrix in `docs/prds/traceability.md` and the roadmap rows are updated by the orchestrator from the hand-off.

## 5. Scope and out of scope

### 5.1 In scope

- Fork publication commands, pin record and the recomputation procedure (`TASK-290`, `TASK-291`, `TASK-309`).
- Pin schema (`stage` field), the built-in pin entry, the drift test (`TASK-292` to `TASK-294`).
- `prepare`: verify and seed nine archives, run the engine's portable script and setup script, real toolchain directories, 12-digit layout, `verify` over the nine (`TASK-295` to `TASK-300`).
- Fork notices, attribution comments and the `ps2vuregtest` fix on fork branches (`TASK-301` to `TASK-303`).
- Synchronisation routine, redistribution review gate, local smokes (`TASK-304` to `TASK-308`).

### 5.2 Out of scope

- Engine behaviour changes for specific titles and the Guitar Hero III stall: EPIC-015.
- Distribution packaging, installer, signing and the offline-installer decision: EPIC-017 (blocked by the gate of `TASK-305`).
- Merging upstream commit `5ebcc59` (one commit ahead of the pin: a cache of translated code windows, 688 lines added): done later by the synchronisation routine with its own audit (D-041).
- The in-game menu runtime half: EPIC-021. This epic only keeps the fork buildable and attributed so that EPIC-021 can start from it.
- Linux and macOS preparation: the existing probe of system tools stays; no claim is made for those platforms.
- Any contact with the upstream project (ADR-0007): none is made or planned; contributions are decided case by case by the maintainers.

### 5.3 File scope

- This repository: `crates/reforgeon-engine/src/pin.rs`, new `src/builtin_pin.toml`, `src/prepare.rs`, `src/prepare_engine.rs`, `src/launcher.rs`, the file that holds `verify` (the senior finds its exact name), `src/lib.rs` (declarations only), `crates/reforgeon-engine/tests/`, `crates/reforgeon-core/src/layout.rs` and `src/engine_service.rs` (only for the engine directory name), and new files under `docs/engine/`.
- The fork (outside this repository): files named in `TASK-301` to `TASK-303`, on the two branches named in section 1. A fork change outside those files is a stop condition.
- Shared files: the root `Cargo.toml` is never edited. No dependency is added (`toml`, `serde`, `sha2` exist). `Cargo.lock` must not change; if it does, stop.
- Everything else is read-only, including the other `docs/` trees. SDD-030, the roadmap, the traceability matrix and `THIRD_PARTY_NOTICES.md` are edited by the orchestrator from the proposals in section 6.5 and the hand-off.

## 6. Design

### 6.1 Decisions

| Id | Question | Decision |
| --- | --- | --- |
| D-1 | Which commit is pinned first? | `955a125621343c5dfbb08d3e9724fea4d6bfb299` (audited, used by spike S1). Upstream `5ebcc59` is not taken now (D-041). |
| D-2 | What is the snapshot artifact? | A deterministic archive built from the commit and attached to a release of the fork under the tag `reforge-base-955a125`. The pin is the hash of the uploaded asset, not of a generated hosting archive (hosting archives are not guaranteed byte-stable). Both the hosting archive and the `git archive` source were measured to be stable on two runs; the generated archive hash is recorded only for information. |
| D-3 | How are the nine toolchain archives obtained? | `prepare` downloads each archive itself through its verified downloader, checks size and SHA-256, and copies the verified file into `engine/<commit12>/downloads/<file name>`. Both engine scripts accept a file saved by hand there instead of downloading (the portable script copies it and re-checks its pinned hash; the shared fetch helper of the other scripts does the same). So the scripts run with no network and no unverified byte, and the hash is checked twice by independent code. |
| D-4 | Run the engine's scripts or unpack in Rust? | Run the scripts (SDD-030 section 7.1 step 5). The portable script does work an archive extractor does not: it strips each archive's top folder, writes `.installed` markers, creates `bash.exe` from `sh.exe` and the BusyBox applet copies, and writes `env.ps1`. Re-implementing that would duplicate engine logic that can drift. The script is run with `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\portable.ps1 -Dir <tools\portable> -KeepArchives -ForApp`; the bypass applies to that one process only and the script comes from the already verified snapshot. |
| D-5 | How does the pin tell the two script groups apart? | A new optional pin field `stage` (`portable`, the default, or `setup`). It selects which script consumes the archive. It is not part of the canonical bytes of the toolchain manifest hash, so the hash proposed in section 6.3 is unaffected; the field is validated and covered by its own test. |
| D-6 | Directory name | `engine/<first 12 hexadecimal digits of the commit>/` on every platform (one rule, shorter paths, deterministic tests). The full commit stays in `.reforge-prepared.json`; a different full commit with the same 12 digits is refused (`RF-ENGINE-008`) instead of reused. |
| D-7 | `PATH` of the child | The real directories in the order of the engine's own `env.ps1`: `llvm-mingw\bin`, `cmake\bin`, `ninja`, `python`, `mingit\cmd`, `mingit\usr\bin`, `busybox`, then only the operating system's `System32` as the engine does. The `bash` program is `tools\portable\mingit\usr\bin\bash.exe`. |
| D-8 | `--native-only` | Always passed, never configurable. Without it `setup.sh` clones the Emscripten SDK from the network, which no pin covers. A test fails if any built command line for the setup or port script lacks it. |
| D-9 | Fork attribution policy | Conservative: credit Play! for the memory-swizzle tables as well as the MPEG tables; add an aggregate third-party notice with the ps2sdk Academic Free License 2.0 text; list the memory-card ECC source (mymc) as "licence to be confirmed"; credit the zlib-style notice for the inflate code wherever it is repeated. Comment-only changes in code files. |
| D-10 | When does the distributed pin move? | The attribution commits change the fork's head. Development and the smokes use the pin of `955a125`. Anything that is distributed later shall use the commit that carries the reviewed attribution (`TASK-309` records a second pin the same way as `TASK-293`). |
| D-11 | Is `reforgeon-core` touched? | Only for D-6 (the directory name) and its test. A handler or schema change there is a stop condition. |

### 6.2 What the first build showed (evidence, 2026-11-28)

These are local results on Windows 11 with the exact pinned tools; durations vary by machine.

| Step | Result |
| --- | --- |
| Portable toolchain script, six archives | 241 s, 283.5 MB downloaded, 1258.9 MB unpacked; every tool starts (clang 23.1.1, CMake 4.4.4, Ninja 1.13.2, Python 3.13.16, bash 5.3.15, BusyBox 1.38.0) |
| Setup script `--native-only` | 114 s; fetched wgpu-native, SDL2 and DXC (each checked against a pin in its own script), built `eerecomp` and `vurecomp` |
| Synthetic program build and run | 49 s to configure and build the runner (88 steps); a 120-frame run of a four-instruction program ended with "halted: frame limit reached" in about 5 s |
| Engine unit tests | seven targets built and run, all passed; `ps2vuregtest` fails to link (14 duplicate symbols with the runtime library): a test-only defect, fixed by `TASK-303` |
| Disk | the fork directory reached about 1.6 GB (toolchain 1.3 GB, libraries 94 MB, build 170 MB) |

Facts that shape the tasks:

- The engine's portable script lists **six** archives (llvm-mingw, CMake, Ninja, Python, MinGit, BusyBox), not four as the spike table says; SDD-030 already names MinGit and Python.
- The setup script fetches **three more** (wgpu-native, SDL2, DXC) and deletes the zips after unpacking, so an adapter cannot verify them afterwards. Hence D-3.
- The current adapter unpacks each toolchain archive to `tools/portable/<name>/` with its own extractor and `toolchain_dirs` returns one directory, `tools/portable/bin`. Neither matches the real layout (D-4, D-7). `launcher.rs` already says the layout was unknown until the fork existed.
- The built runner is machine-specific: with AVX2 present the build adds `-mavx2 -ffp-contract=off`. Build output is therefore never compared by hash across machines.
- The runner makes no network connection. Network use in the fork is limited to the fetch scripts, the opt-in patch lookup script and the engine's own graphical app, which the adapter never uses (ADR-0002).

### 6.3 The pin (proposal; hashes recomputed at task time)

The nine archives, in the order that is part of the toolchain manifest hash:

| Order | Name | Stage | File | Size (bytes) | SHA-256 |
| --- | --- | --- | --- | --- | --- |
| 1 | `llvm-mingw` | portable | `llvm-mingw-20260908-ucrt-x86_64.zip` | 190677197 | `1bcf74d06b724aeecaa6412ca85f5b26fb1da770e7cdcefa9263c9c5c3ad34b6` |
| 2 | `cmake` | portable | `cmake-4.4.4-windows-x86_64.zip` | 54400562 | `bace36e94b31c68ab6fa295f26dfa11219e0701cf7c94b0284a7d1cb13dac536` |
| 3 | `ninja` | portable | `ninja-win.zip` | 291570 | `07fc8261b42b20e71d1720b39068c2e14ffcee6396b76fb7a795fb460b78dc65` |
| 4 | `python` | portable | `python-3.13.16-embed-amd64.zip` | 11439094 | `97dae5274cc54867065e8d5a3226e48c35017ed332a0fdb0e27d5b5821961297` |
| 5 | `mingit` | portable | `MinGit-2.56.0.2-64-bit.zip` | 39806486 | `da35e72aa21c005a5a0d298cfbae110bc1609a815730ea0dde84b01a1b3cd3be` |
| 6 | `busybox` | portable | `busybox-w64u-FRP-6075-g169694ebd.exe` | 675840 | `6e263d154d8548d1eb936f65d1d8312c80df31c45974e48d6335e4dcc0f4f34c` |
| 7 | `wgpu-native` | setup | `wgpu-windows-x86_64-gnu-release.zip` (release `v29.0.1.1`) | 15532029 | `d471e3614733c1d4ddd61bfd19868356477d0d37bf531bf8c6cb64a7f579bd2a` |
| 8 | `sdl2` | setup | `SDL2-devel-2.32.10-mingw.zip` | 14260563 | `f15cff5fca62ec9381a016ef1d42a95c638cd72d2f226ba5781c76fe43dbd1ac` |
| 9 | `dxc` | setup | `dxc_2026_09_29.zip` (release `v1.9.2609`) | 32287592 | `ad31b1fc8443175d204f77a611fdb3ef2ec42759bdc2f1167368de24a4a7e7f1` |

The download locations are the ones already written in the engine's scripts (vendor release pages; Python from the Python Software Foundation's download area; BusyBox from its publisher's site). Verification against vendors, done during the build: the SHA-256 of each archive was recomputed locally and matches the pin in the script; for llvm-mingw, CMake, Ninja, MinGit, wgpu-native, SDL2 and DXC it also matches the digest published by the hosting service for the release asset, and CMake additionally matches its publisher's checksum file. Python and BusyBox publish no SHA-256, so those two rest on the project's pin alone (recorded as a residual risk). When pinning, also check the publisher's detached signature for the Python archive where one is published (`TASK-290` records the outcome, or that none exists).

Toolchain manifest hash (the canonical bytes of `canonical_toolchain()`: keys sorted, no whitespace, archives in the order above): with the first six only `41c9ad02c0a3aa96f6707839ba908fc162b2fa3031cec1279c32d9fbe5f85670`; with all nine `7b39ec1dc6b19b1d6b1ac801cfbe5e20ac26232bcafa91b84b055855c5161f8e`. The nine-archive value is the one the pin shall produce. These were computed once by a throwaway script; `TASK-293` recomputes them with an independent implementation in the test, and any difference is a stop condition.

Snapshot (informational, until the release asset exists): the hosting service's generated gzip archive of the commit is 1,582,490 bytes with SHA-256 `5920dc3b1b75dcc3b97309e6f1c6ab46b7dc2cb5ab5cb7e664cfbddf38edebfa`; `git archive --format=tar` of the commit is 5,806,080 bytes with SHA-256 `52e36b699a28b110aa2a0d4444ad09f7cb64a9e0e2a5488982b291bdc28ed432`. The pin takes the size and hash of the asset that `TASK-291` publishes.

### 6.4 The fork work

- **Notices (`TASK-301`).** One file `THIRD_PARTY_NOTICES.md` at the fork root, the original `LICENSE` untouched, and an aggregate list that names, per component: licence, copyright holder, what was taken, the files and line ranges. Proposed text (the owner and counsel review it; nothing here is legal advice):
  - Fork statement: fork of the native recompiler (MIT; copyright 2026 Samir Nuri and exoteric33) which is built on the web recompiler by Samir Nuri (MIT); original notices kept.
  - Play! (BSD 2-clause, copyright 2006-2026 Jean-Philip Desjardins): the MPEG-2 VLC, DCT coefficient and scan tables in `runtime/src/ipu/tables.hpp` and, conservatively, the memory swizzle tables in `runtime/src/gs/gs.cpp` (lines 139 to 147), whose 32-bit and depth block tables are value-identical to Play!'s; full text stays in `runtime/src/ipu/NOTICE` and is repeated.
  - puff.c (zlib-style licence, copyright 2002-2013 Mark Adler): the inflate decoder and its code tables in `runtime/src/gs/gpu/gpu.cpp` (the notice at lines 1431 to 1453; repeated tables near lines 1494 and 1761).
  - ps2sdk (Academic Free License 2.0, full text included): IOP module behaviour, export numbers and structure layouts reimplemented in `runtime/src/iop/` (`cdvd.cpp`, `cdvdfsv.cpp`, `io.cpp`, `libs.cpp`, `romdir.cpp`, `sif.cpp`, `hw.cpp`), `runtime/src/disc.cpp` and `runtime/src/gs/gs.cpp`.
  - mymc by Ross Ridge (memory card ECC and layout; the file says public domain, the repository licence could not be confirmed; credit the author by name): `runtime/src/iop/sio2.cpp` lines 252 to 285 and `scripts/mcformat.py`. Marked "licence to be confirmed".
  - MAME and libchdr (BSD 3-clause, copyright Aaron Giles, MAMEdev and contributors): `tools/ps2_disc_toolkit/containers.py` already carries this notice for the CHD v5 layout and the LZMA dictionary alignment (so it is a carried notice, not "read only"); the notices file repeats it and lists the file. The same header names the maxcso CSO specification (ISC licence, Unknown Brackets) and Booster's CISO header: list both as format provenance, with the ISC text if any code was taken and "licence to be confirmed" otherwise.
  - Written for the fork, no licence to carry: the on-screen font of `host/quickmenu.cpp` (the file says so); state it so that a later reader does not search for one.
  - Specifications used without copying code: ISO/IEC 13818-2, RFC 1951, RFC 8878, RFC 9639, the LZMA specification, ECMA-119, ECMA-130, public PlayStation hardware documentation.
  - GPL statement: no GPL code is in the fork (`scripts/mcformat.py` says no GPL code was read or used; `TASK-301` re-checks this with a search of the tree and records the result). The GPL-2.0 components of the toolchain are MinGit (Git) and BusyBox; they are downloaded by the user's machine and never distributed by this project. If a later epic distributes either one, the corresponding source (or a written offer valid for three years naming the exact source archive and its hash) and the full GPL-2.0 text become a condition recorded in `TASK-305`; the same applies to any LGPL or GPL piece inside llvm-mingw. Until then no source offer is owed and none is made.
  - Downloaded at build time and not distributed: llvm-mingw, CMake, Ninja, Python, MinGit, BusyBox, wgpu-native, SDL2 and DirectX Shader Compiler (Microsoft's own terms apply).
  - The notice states that the fork distributes none of the downloaded tools. The file keeps one section per licence text (MIT, BSD 2-clause, BSD 3-clause, zlib-style, AFL-2.0) so that a binary release can ship it unchanged.
- **Comments (`TASK-302`).** A short comment at each table named above that points to the notice, plus the repeated notice for the inflate tables in `gpu.cpp`. Comment-only: a check shows that the diff has no changed code token (section 8, verification).
- **Test fix (`TASK-303`).** `tests/test_vu_regression.cpp` defines symbols that the runtime library also provides, so linking against the library fails. The senior finds the root cause (a stub that became stale, or a missing exclusion), fixes it in the test or its target, and shows that `ninja ps2vuregtest` links and the test passes. No runtime behaviour changes.
- **Branch hygiene.** Each fork task is one commit on its branch from `reforgeon/base`, with a Conventional Commit message. No pull request to the upstream is opened in this epic.

### 6.5 Proposed change to SDD-030 section 5.1 (not an edit)

The example in section 5.1 does not match what `pin.rs` parses. The orchestrator replaces it with the real shape, extended by D-5. The senior of `TASK-292` proves the text by parsing it in a test.

```toml
schema_version = 1

[[pins]]
kind = "native-recomp"
commit = "<40 hex digits>"

[pins.snapshot]
name = "ps2-reforge-engine"
file = "ps2-reforge-engine-<commit12>.tar.gz"
url = "<https location of the release asset>"
sha256 = "<64 hex digits>"
size_bytes = 0          # exact size of the asset; required when url is set

[[pins.toolchain.windows]]   # one table per archive, in the order of section 6.3
name = "llvm-mingw"
file = "llvm-mingw-20260908-ucrt-x86_64.zip"
url = "<vendor release location>"
sha256 = "<64 hex digits>"
size_bytes = 0
stage = "portable"          # or "setup"; default "portable"
```

Also proposed for SDD-030: section 7.1 steps 5 and 6 describe the pre-seeded `downloads/` folder (D-3); section 3 lists the six plus three archives; open question O-4 is closed by this pin; open question O-2 is closed by D-6; section 8.1 uses the real directory list (D-7); the drift test of section 5.1 covers nine archives (`TASK-294`).

### 6.6 Synchronisation routine (summary; the document is `TASK-304`)

- Cadence: review upstream commits at least once a month and before each fork release; record an outcome even when nothing is merged.
- Look-up without contact: compare through the fork's own repository (a compare of the pin against the upstream default branch through the fork's hosting page), never by writing to the upstream.
- Merge rule: merge or cherry-pick only commits that were read in full; every merge gets the provenance checklist of the audit record (headers, files named like another emulator's, third-party directories, new tables, new network code); a commit that adds code of unknown origin is not merged.
- Audit record per pin: upstream base commit, fork commit, date, reviewer, checklist result, notices updated (yes or no), hashes of the new snapshot asset, and a link to the pin record. The record is a file in `docs/engine/`.
- Branch discipline: `reforgeon/base` is never rebased and never force-pushed; upstream changes enter by merge or cherry-pick commits, so every pinned commit stays reachable. A tag `reforge-base-<commit7>` is never moved or re-created; a correction is a new tag. An upstream rebase or force-push affects only the next look-up, never an existing pin, because a pin names a full commit of the fork and the hash of a release asset.
- Pin update procedure (each step is written in the audit record): (1) fetch the new fork commit into a clean clone and check that the full 40-digit commit equals the one reviewed; (2) build the deterministic archive twice with the `TASK-290` command and compare the two SHA-256 values; (3) the orchestrator tags and uploads the asset; (4) download it anonymously over HTTPS and compare size and SHA-256 with step 2; (5) if a data line of the scripts changed, update the nine archives from the scripts, compare each new digest with the vendor page, and recompute the toolchain manifest hash with the independent test writer; (6) edit `builtin_pin.toml` and run `cargo test -p reforgeon-engine --test builtin_pin --test drift`; (7) keep the previous pin entry so that prepared directories stay valid.
- Upstream disappears (deleted, made private, relicensed or taken down): the fork and its release assets are the source of truth and nothing in `prepare` contacts the upstream. The maintainers keep an offline `git bundle` of each pinned commit (its SHA-256 is in the pin record, created by `TASK-290`). A relicensing applies only to commits after the change; a takedown notice goes to counsel and stops merges and releases until answered.
- The fork or its asset disappears: `prepare` fails closed with `RF-ENGINE-002` (a different file cannot match the hash). Recovery is to re-publish the archive from the bundle and check that its SHA-256 equals the pin; if it differs the pin is replaced through the update procedure, never edited in place.
- First entry: pin `955a125`; upstream `5ebcc59` seen, not merged.

### 6.7 Redistribution review gate (summary; the document is `TASK-305`)

One table, one row per component, with columns: component, version, licence, source of the licence text, distribution form considered (as is, trimmed, source only), obligations, review status (`not reviewed`, `allowed`, `blocked`), reviewer and date. Components: the fork itself, llvm-mingw (including the trimmed copy that the engine's player-folder script would make), CMake, Ninja, Python, MinGit, BusyBox, wgpu-native, SDL2 and DXC. Gate: EPIC-017 shall not package, mirror or ship any row whose status is not `allowed`. Until then the repository ships none of them, which is already true.

## 7. Public contracts

Names a later epic may rely on. Anything not listed is internal.

- `reforgeon_engine::pin::ArchiveStage` (`Portable`, `Setup`), `PinnedArchive::stage: ArchiveStage` (default `Portable`; not part of the canonical toolchain bytes), `EnginePin::short_commit(&self) -> &str` (the first 12 digits).
- `PinSet::builtin() -> PinSet` returns the embedded pin document (`src/builtin_pin.toml`) with exactly one pin for `native-recomp` and `955a125...`, until `TASK-309` adds the second.
- `reforgeon_engine::launcher::toolchain_dirs(engine_root: &Path) -> Vec<PathBuf>` returns the seven directories of D-7 in order; `bash_path(engine_root: &Path) -> PathBuf` returns the Windows bash program.
- `reforgeon_core` layout `engine_dir(commit: &str)` maps a full commit to `engine/<first 12 digits>`; the other name rules of the existing function stay.
- `.reforge-prepared.json` keeps `schema_version = 1` and the full commit; the toolchain list has nine records in pin order. No new error code is introduced: pin and hash problems use `RF-ENGINE-002`, `RF-ENGINE-003`, `RF-ENGINE-008` (registered codes only).
- Documents: `docs/engine/pin-record.md`, `docs/engine/upstream-sync.md`, `docs/engine/redistribution-review.md`, `docs/engine/smoke-without-disc.md`.

## 8. Tasks

Task rules: one objective, one independent commit, tests with or before the code, an exact verification command and an expected result. Commit message: Conventional Commits with the trailer `Refs: EPIC-016 TASK-NNN`. Commands run from the repository root unless a row says "in the fork". Fork tasks commit in the fork clone on the named branch; nothing is pushed by a senior.

### 8.1 Group A: publication and pin record

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-290` | Write `docs/engine/pin-record.md`: the fork location, commit, the exact commands the orchestrator runs to create the tag `reforge-base-955a125` and the release asset (`git archive` with a fixed prefix piped to a gzip without timestamp, the hash command, the upload and re-download check), the nine archives with URLs, sizes, hashes and the vendor cross-checks, the `git bundle` backup command with the bundle's SHA-256, and the recomputation procedure for the toolchain manifest hash | `docs/engine/pin-record.md` | In the fork: build the archive twice with the documented command and compare `sha256sum` of both; in this repository: `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc docs/engine/pin-record.md` | Both archive hashes are equal; `git bundle verify` passes; the document names the hash and size; lint exits 0 |
| `TASK-291` | MANUAL (orchestrator): run the commands of `TASK-290` (tag, release, asset upload); download the asset again anonymously over HTTPS; record the final URL, size and SHA-256 in `docs/engine/pin-record.md` (the orchestrator commits the numbers) | `docs/engine/pin-record.md` | `curl -fsSL <asset url> -o <temp file>` then `sha256sum <temp file>` | The hash equals the one in the record; the tag points to `955a125`; no other tag or branch is moved |

### 8.2 Group B: pin and drift test

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-292` | Add the optional `stage` field to the archive table (`portable` default, `setup`), reject unknown values, keep the canonical toolchain bytes unchanged, and add a test that parses the section 6.5 example | `crates/reforgeon-engine/src/pin.rs`, `crates/reforgeon-engine/tests/pin_stage.rs` | `cargo test -p reforgeon-engine --test pin_stage` | Passes: default is portable; `stage = "other"` is rejected with `RF-ENGINE-008`; the canonical bytes of a pin with and without `stage` are equal |
| `TASK-293` | Embed the built-in pin (`src/builtin_pin.toml`, `include_str!`) with the commit, the asset URL, size and hash from `TASK-291`, and the nine archives of section 6.3; `PinSet::builtin()` parses it; the test recomputes the toolchain manifest hash with its own canonical writer and also checks that every `url` is `https`, that sizes are non-zero, that no hash is a placeholder and that the nine names are unique | `crates/reforgeon-engine/src/pin.rs`, `crates/reforgeon-engine/src/builtin_pin.toml`, `crates/reforgeon-engine/tests/builtin_pin.rs` | `cargo test -p reforgeon-engine --test builtin_pin` | Passes; the independently computed manifest hash equals `EnginePin::toolchain_manifest_sha256()` and equals the value in `pin-record.md`; removing one archive makes the test fail |
| `TASK-294` | Drift test: fixtures carry only the data lines of the pinned scripts (names, files, URLs, sizes, hashes of the six portable tools and the three setup scripts' pins), copied from the pinned commit with its MIT notice; a small parser (no new dependency) compares them with the built-in pin; the test also fails when the fixture header names another commit than the pin | `crates/reforgeon-engine/tests/drift.rs`, `crates/reforgeon-engine/tests/fixtures/fork-pins/` | `cargo test -p reforgeon-engine --test drift` | Passes; changing one hash digit in the pin or the fixture fails it; the failure message names the archive |

### 8.3 Group C: `prepare` and layout (Rust)

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-295` | `prepare` downloads all nine archives through its downloader with a size bound from the pin, verifies size and SHA-256 before use, and copies each verified file to `engine/<commit12>/downloads/<file>` (D-3); a non-HTTPS URL and a redirect to a non-HTTPS URL are refused before any byte is written; a mismatch deletes the download and fails with `RF-ENGINE-002` before anything is unpacked or any script runs | `crates/reforgeon-engine/src/prepare.rs`, `crates/reforgeon-engine/src/prepare_engine.rs`, `crates/reforgeon-engine/tests/prepare_seed.rs` | `cargo test -p reforgeon-engine --test prepare_seed` | Passes with a local file source: nine seeded files, one corrupted archive per case is rejected for each of the nine, the partial directory is removed, offline mode with an empty cache fails with `RF-NET-001`; an `http://` pin URL and an https-to-http redirect are refused (if the existing downloader cannot refuse the redirect, stop and report; it is not fixed inside this task) |
| `TASK-296` | Run the engine's portable script (D-4) as a supervised child process with the scrubbed environment: Windows only; fixed arguments; progress lines of the script become `engine.download.progress` events; afterwards check the six markers and the six probe files against the pin; the Rust toolchain extraction path is removed for Windows and kept only for the fake engine fixtures | `crates/reforgeon-engine/src/prepare_engine.rs`, `crates/reforgeon-engine/src/launcher.rs`, `crates/reforgeon-engine/tests/prepare_portable.rs` | `cargo test -p reforgeon-engine --test prepare_portable` | Passes with a fixture script that records its arguments and creates the markers: arguments equal the documented list, nothing outside `engine/<commit12>/` is written, a missing marker fails with `RF-ENGINE-003`; no real PowerShell is run by the test |
| `TASK-297` | Run the setup script after seeding with `--native-only` always (D-8): check the exit code, that `build/tools/eerecomp` and `vurecomp` exist, that the three library folders exist and that the seeded `downloads/` copies were not replaced; no network is used | `crates/reforgeon-engine/src/prepare_engine.rs`, `crates/reforgeon-engine/src/launcher.rs`, `crates/reforgeon-engine/tests/prepare_setup.rs` | `cargo test -p reforgeon-engine --test prepare_setup` | Passes: every command line built for the setup or port script contains `--native-only`; a build without the flag is impossible through the public API; a failing script exit maps to a prepare failure with the log kept |
| `TASK-298` | Real child `PATH`: `toolchain_dirs` returns the seven directories of D-7 and `bash_path` the MinGit bash; build and run specs use them; a test compares the list with the `PATH` assignment text in the fixture of `TASK-294` | `crates/reforgeon-engine/src/launcher.rs`, `crates/reforgeon-engine/tests/toolchain_dirs.rs` | `cargo test -p reforgeon-engine --test toolchain_dirs` | Passes; the order equals the engine's `env.ps1`; no directory outside `engine/<commit12>/tools/portable` except the system directory |
| `TASK-299` | 12-digit engine directory (D-6) in `reforgeon-core`, with the collision refusal and the migration rule (a directory named with a full commit from an earlier build is ignored, never deleted) | `crates/reforgeon-core/src/layout.rs`, `crates/reforgeon-core/src/engine_service.rs`, `crates/reforgeon-core/tests/engine_dir.rs` | `cargo test -p reforgeon-core --test engine_dir` | Passes: 12-digit name, two commits sharing 12 digits are refused with `RF-ENGINE-008`, non-plain names still rejected |
| `TASK-300` | `verify` covers the nine: re-hash the seeded archives and the tree, check the markers and library folders, report each failure separately, and mark the tree drifted without re-hashing when a file is missing or resized (existing rule) | the file that holds `verify` in `crates/reforgeon-engine/src/`, `crates/reforgeon-engine/tests/verify.rs` | `cargo test -p reforgeon-engine --test verify` | Passes: one changed seeded archive and one deleted marker are each reported by name; a clean prepared tree verifies |

### 8.4 Group D: fork branches (prepared locally, pushed by the orchestrator)

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-301` | In the fork, branch `reforge/attribution` from `reforgeon/base`: add `THIRD_PARTY_NOTICES.md` with the text of section 6.4, the AFL-2.0 licence text, and reference it from the `README.md` credits; leave `LICENSE` byte-identical | fork: `THIRD_PARTY_NOTICES.md`, `README.md` | In the fork: `git diff --stat reforgeon/base -- LICENSE` and `git diff --name-only reforgeon/base` | `LICENSE` has no diff; only the two files changed; every component of section 6.4 has an entry with paths; the result of `git grep -il "GNU General Public" reforgeon/base` is recorded and each match is explained in the file |
| `TASK-302` | Same branch, second commit: attribution comments at the tables of section 6.4 and the repeated notice for the inflate tables; comment-only | fork: `runtime/src/gs/gs.cpp`, `runtime/src/gs/gpu/gpu.cpp`, `runtime/src/ipu/ipu.cpp`, `runtime/src/ipu/tables.hpp`, `runtime/src/ipu/NOTICE`, `runtime/src/iop/sio2.cpp`, `runtime/src/iop/spu2.cpp`, `scripts/mcformat.py` | In the fork: `git diff -U0 reforgeon/base -- runtime scripts` filtered to added or removed lines that are not comments, then the build of `TASK-307` steps 1 to 3 and `ninja ps2idctexacttest ps2iopdecodetest` plus running them | The filter prints nothing; the build and both tests give the same results as at `955a125` (idct: 4,085,684 blocks, 0 differ; iop decode: 0 failed of 325 checks) |
| `TASK-303` | In the fork, branch `reforgeon/fix-vuregtest` from `reforgeon/base`: fix the duplicate symbols so that `ps2vuregtest` links and passes | fork: `tests/test_vu_regression.cpp` and/or its target in `CMakeLists.txt` | In the fork, in the portable shell: `ninja -C build/synth/native ps2vuregtest` then run `ps2vuregtest.exe` | Links with no duplicate symbol; the test exits 0; the runtime library sources are unchanged (`git diff --stat reforgeon/base -- runtime recomp` empty) |

### 8.5 Group E: documents, smokes and gates

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-304` | Write `docs/engine/upstream-sync.md` per section 6.6: cadence, look-up without contact, merge rule, audit checklist, record template and the first record (pin `955a125`; upstream `5ebcc59` seen, not merged, reason, next review date) | `docs/engine/upstream-sync.md` | `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc docs/engine/upstream-sync.md` | Lint exits 0; the checklist has the five audit items of section 6.6; the first record is filled; it also holds the branch discipline, the pin update procedure and the upstream-disappears and fork-disappears cases of section 6.6 |
| `TASK-305` | Write `docs/engine/redistribution-review.md` per section 6.7 with the table (obligations column names the GPL-2.0 source offer for MinGit and BusyBox and the notice texts of the others), every row `not reviewed`, the licence source for each, and the gate sentence for EPIC-017 | `docs/engine/redistribution-review.md` | `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc docs/engine/redistribution-review.md` | Lint exits 0; ten rows; no row says `allowed` |
| `TASK-306` | LOCAL SMOKE (needs the network, on the maintainers' machine, not in CI): with the real built-in pin run `reforgeon engine prepare` into a fresh data directory, then `reforgeon engine verify` and `reforgeon engine status`; record durations, byte counts and the exit codes as aggregates in `docs/engine/pin-record.md`; run `prepare` a second time offline | `docs/engine/pin-record.md` | `reforgeon engine prepare`, `reforgeon engine verify --json`, `reforgeon --offline engine prepare` | First run exit 0; verify exit 0 with nine archives and the tree checked; the offline run exit 0 without network access; no file outside the data directory |
| `TASK-307` | SYNTHETIC BUILD SMOKE (no disc): `docs/engine/smoke-without-disc.md` documents the steps run during the first build: write a four-instruction program with a fixed-size ELF header (text and byte values in the document, no game data), translate it with the prepared `eerecomp`, configure and build the runner, run 120 frames, and check the expected log lines; execute them against the prepared engine of `TASK-306` and record aggregates | `docs/engine/smoke-without-disc.md` | The documented commands; then `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc docs/engine/smoke-without-disc.md` | The run ends with "halted: frame limit reached" and exit 0; the document lists durations; lint exits 0 |
| `TASK-308` | MANUAL (owner only, real disc, ADR-0004): the acceptance smoke check of the roadmap, step 5 of the manual list: `reforgeon engine prepare`, identify, library add, analyze, build, run and report for the control title on the owner's own image; the owner records only the level reached and aggregate timings. It is not automated and no disc data leaves the owner's machine | none | The roadmap's acceptance smoke check commands | Level and timings recorded by the owner; no hash, path or content in any repository file |
| `TASK-309` | BLOCKED until the fork branches of `TASK-301` to `TASK-303` are reviewed and pushed: repeat `TASK-290` to `TASK-293` for the reviewed tip (tag, asset, second pin entry, record); the first pin stays | `docs/engine/pin-record.md`, `crates/reforgeon-engine/src/builtin_pin.toml`, `crates/reforgeon-engine/tests/builtin_pin.rs` | `cargo test -p reforgeon-engine --test builtin_pin` | Two pins, each with its own recomputed hashes; the audit record of `TASK-304` has the second entry |

All twenty identifiers of the block are used.

## 9. Test strategy

- **Rust, without network or the real engine** (`TASK-292` to `TASK-300`): unit and integration tests with a local file source, a fixture script that records its command line, the existing fake-engine support, temporary data directories. No real PowerShell, `curl` or `tar` is run by tests (the existing rule of `prepare.rs`).
- **Independent computation**: the manifest hash is recomputed in the test with its own canonical writer; the nine hashes are compared with a fixture taken from the pinned scripts, not with the pin itself (`TASK-294`).
- **Negative cases**: one corrupted archive per archive, a missing marker, a missing library folder, a same-12-digits collision, a command line without `--native-only`.
- **Fork work** is checked in the fork: comment-only filter, build and the two unit tests that exist at `955a125`, the repaired `ps2vuregtest`.
- **Local smokes** (`TASK-306`, `TASK-307`) need the network or the real toolchain; they are recorded as aggregates and are not part of the automated acceptance. `TASK-308` is the owner's.
- Not covered: Linux and macOS, the real-disc build, the run-time compilation path, reproducibility of binaries across machines (AVX2 flags make them machine-specific).

## 10. Security

- **Supply chain.** Every downloaded byte is checked against a pin compiled into the program before use; nine archives plus the snapshot. The commit can only come from the pin set (`RF-ENGINE-008`). The scripts then re-check the same hashes on the seeded files, so a compromised download cannot reach an execution step. Python and BusyBox have no vendor-published SHA-256: residual risk, recorded.
- **Execution of fetched code.** The only scripts run are those inside the verified snapshot; PowerShell is started with a per-process policy bypass and fixed arguments, an empty inherited environment except the few variables Windows needs, and a per-run scratch directory. No administrator right, no registry change, no `PATH` change outside the child.
- **Network surface.** `prepare` is the only network consumer; the scripts run offline thanks to the seeded files. `--native-only` removes the Emscripten clone. The runner has no network code; the optional patch lookup and the auto-test downloader in the fork stay unused and are not called by the adapter.
- **Privacy.** Logs of `prepare` hold archive names, sizes and hashes only. No disc data enters any task except `TASK-308`, which is the owner's. Evidence is aggregates.
- **Licences.** The fork is MIT with the original notices; third-party material is credited per section 6.4; nothing is redistributed before the gate of `TASK-305`.

## 11. Performance

No budget at this stage. For information, the measured first-use cost is about 4 minutes for the portable tools and 2 minutes for the setup script on the reference machine, plus the download time; the adapter shall not add a second full download (seeding reuses the cache). The `TASK-306` record shows the real durations.

## 12. Cross-platform

- **Windows 11 x86-64**: the platform of all acceptance evidence for this epic.
- **Linux x86-64 and macOS ARM64**: configured only. The existing probe of system tools stays; the pin has a `windows` toolchain table only; no claim of support. `--native-only` is passed on every platform. A path-length and non-ASCII-path check of the 12-digit layout is part of `TASK-306` (SDD-030 open question O-2) and is recorded, not assumed.
- Path handling follows the existing plain-name rules; file names inside archives are listed and validated before extraction by the existing code.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0, no output |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0, no failed or ignored test added by this epic |
| AC-4 | The built-in pin parses and its manifest hash is independently recomputed | `cargo test -p reforgeon-engine --test builtin_pin` | Passes; hash equals the record |
| AC-5 | Drift against the engine scripts' data | `cargo test -p reforgeon-engine --test drift` | Passes; one altered digit fails it |
| AC-6 | All nine archives are verified before use, in `prepare` and `verify` | `cargo test -p reforgeon-engine --test prepare_seed --test verify` | Passes, one failing case per archive |
| AC-7 | `--native-only` is always present | `cargo test -p reforgeon-engine --test prepare_setup` | Passes |
| AC-8 | Real toolchain directories and 12-digit layout | `cargo test -p reforgeon-engine --test toolchain_dirs` and `cargo test -p reforgeon-core --test engine_dir` | Pass |
| AC-9 | No dependency added, no `unsafe` | `git diff --stat` for `Cargo.toml` and `Cargo.lock`; search for `unsafe` in `crates/` | No change; no match |
| AC-10 | Documents lint clean | `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc "docs/engine/*.md"` | Exit code 0 |
| AC-11 | Fork branches meet their checks | `TASK-301` to `TASK-303` verification commands | As listed |
| AC-12 | Real prepare and synthetic smoke recorded as aggregates | `TASK-306`, `TASK-307` | Evidence in `docs/engine/` |
| AC-13 | Disc smoke | `TASK-308` | Owner's record; not part of the senior acceptance |
| AC-14 | No game data, local path or secret in the diff | inspection | None (hand-off statement) |

## 14. Required evidence

Command outputs with test counts before and after; the toolchain manifest hash as computed by the test next to the one in the pin record; the size and hash of the release asset as downloaded again; the fork `git diff --stat` for each branch and the comment-only filter result; the build and test outputs of the fork at the end of `TASK-302` and `TASK-303`; the local smoke aggregates (durations, byte counts, exit codes); the statement that `Cargo.lock` is untouched. Evidence is metadata only, never game content.

## 15. Definition of done

- Every task committed separately, in order, each green on its own (fork tasks: one commit each on their branch, left unpushed).
- Every acceptance criterion run again at the final commit and passing.
- No file outside the file scope changed (`git diff --stat` against the branch point).
- Public contracts of section 7 exist with exactly the listed names.
- Hand-off written; no background process left running; the fork directory is left as it is, with its build outputs ignored by the fork's own ignore file.
- Documentation proposals for the orchestrator: the SDD-030 changes of section 6.5, the roadmap status of EPIC-016 and blocker B-1, the traceability rows, `THIRD_PARTY_NOTICES.md`, and a `CHANGELOG.md` entry.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The published release asset differs from what was measured | Low | The pin must be redone | The pin takes the hash of the uploaded asset after an anonymous re-download (`TASK-291`) |
| A vendor removes or replaces an archive | Medium over time | `prepare` fails with `RF-ENGINE-002` | The pin record keeps the URLs; a mirror policy is part of the public-phase decision of ADR-0005 |
| Python and BusyBox have no vendor checksum | Certain | Only the project's pin vouches for them | Recorded; reviewed in `TASK-305`; the hash is re-checked by the script |
| The scripts change behaviour in a later fork commit | Medium | Drift between adapter and scripts | The drift test and the audit checklist of `TASK-304` |
| A 12-digit collision | Very low | Wrong directory reuse | Refusal with `RF-ENGINE-008` (`TASK-299`) |
| Third-party material cannot stay under MIT (for example the swizzle tables or the card ECC) | Unknown | Part of the fork would have to be rewritten or dropped | ADR-0003 reconsideration condition; counsel review; the gate of `TASK-305` blocks distribution |
| The setup script's library pins age (wgpu-native, SDL2, DXC) | Medium | A new fork commit is needed | Each such change is a new pin through the sync routine |
| Windows security software flags the downloaded compiler | Medium | First-run failures | Documented (ADR-0005 risks); no mitigation here |
| Binaries are machine-specific because of AVX2 flags | Certain | No cross-machine hash comparison | Documented; evidence uses aggregates and levels |

## 17. Stop conditions

The senior stops and reports (reason, what was tried, options, recommendation) instead of improvising when:

- A premise of this epic is false: a cited file or line range in the fork differs, the pinned scripts differ from the data in section 6.3, or the independent manifest hash differs from the recorded one.
- A change outside the file scope, or a dependency outside the allow-list, would be needed.
- A task still fails after three reasoned attempts at its cause.
- A test would have to be disabled, skipped or weakened to pass.
- The release asset or the tag is not available when `TASK-293` needs it (the task waits for `TASK-291`; the senior never invents a hash or uses a placeholder).
- A downloaded archive does not match its pin, or a vendor page contradicts a recorded digest.
- Any step would need real game data, a BIOS, contact with the upstream project, or a push.
- A fork change that is not comment-only appears in `TASK-302`, or a runtime change appears in `TASK-303`.

## 18. Rollback

- This repository: the branch is discarded before integration, or the integrated commits are reverted in reverse order. `PinSet::builtin()` returns to the empty set; the fake-engine tests keep working.
- Fork: the unpushed branches are discarded. A pushed tag or release asset is removed by the orchestrator; a pin that was already released with a user's prepared engine makes a revert unsafe for that data directory only (a prepared engine directory is named by the commit and is never reused for another pin).
- `docs/engine/` files are deleted with the epic.

## 19. Parallelisation

- Groups B and C wait for `TASK-291` only for the final hash of `TASK-293`; `TASK-292` and `TASK-294` to `TASK-300` can proceed with a clearly marked test fixture and are finished once the real asset hash is available.
- Group D is independent of groups B and C (different repository) and can run beside them with a separate senior.
- Disjoint from EPIC-021 (launcher half touches `reforgeon-core` settings and `process.rs`); `TASK-299` touches `layout.rs` and `engine_service.rs` only, and shall be integrated before any EPIC-021 task that builds an engine directory.
- EPIC-017 waits for `TASK-305` and for `TASK-309`. EPIC-015 waits for the fork branches being merged into the fork's base.
- The orchestrator integrates in order: `TASK-290`, push (`TASK-291`), then groups B and C, then group D after its review, then `TASK-309`.

## 20. Hand-off for review

The reviewer receives only: this epic, its acceptance criteria, the public contracts, the diff against the branch point and the final commit identifier; for the fork, the two branch diffs. The senior's hand-off lists:

- The commits, one per task, with the verification result of each (fork commits listed apart).
- Each acceptance criterion as pass or fail with the command output summary.
- The dependency changes (none expected) and the statement about `Cargo.lock`.
- Deviations from the epic with the reason, and open questions.
- What was not verified (Linux, macOS, real disc, run-time compilation path).

Review severities: BLOCKER, CRITICAL, HIGH, MEDIUM, LOW, NIT, PRE-EXISTING. Approval applies to one commit.

## 21. Open questions

| Id | Question | Recommendation |
| --- | --- | --- |
| O-1 | Task block of this epic | Closed: the roadmap keeps `TASK-290` to `TASK-309` here and moved EPIC-020 to `TASK-410` to `TASK-429`; nothing to renumber |
| O-2 | Run the engine's portable script (D-4) or re-implement its steps in Rust? | Run the script, as SDD-030 says |
| O-3 | Should the pin carry a `stage` field (D-5) or should the library archives be a separate table? | The field: smaller change, same canonical bytes |
| O-4 | One 12-digit rule on all platforms (D-6) or Windows only, as SDD-030 section 5 says? | All platforms; update SDD-030 |
| O-5 | The second pin after attribution (D-10): the reviewed tip of `reforgeon/base`, or a separate release branch? | The reviewed tip of `reforgeon/base`, tagged the same way |
| O-6 | Who reviews the fork notice text (maintainers, counsel before the public phase)? | Maintainers now; counsel before `TASK-305` rows move to `allowed` |
| O-7 | Which command lints documents locally? | Closed: `bunx markdownlint-cli2@0.24.2 --config .markdownlint.jsonc <files>` (the project command) |
