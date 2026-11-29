# Engine fork: upstream synchronisation routine

How the project keeps its engine fork in step with the upstream project it was forked from, without ever contacting that project, and how every pinned commit is audited. Applies to ADR-0003 consequences 4, 5 and 7. Nothing here is legal advice.

## 1. Rules in one place

- The fork is `github.com/AlexGalhardo/ps2-reforge-engine`. The built-in pin names a full commit of the fork and the SHA-256 of a release asset of the fork (`docs/engine/pin-record.md`). Nothing in `reforgeon engine prepare` contacts the upstream.
- No contact with the upstream project is made or planned (ADR-0007). Contributions, if any, are decided case by case by the maintainers.
- `reforge/base` is never rebased and never force-pushed. Upstream changes enter by merge or cherry-pick commits, so every pinned commit stays reachable.
- A tag `reforge-base-<commit7>` is never moved or re-created. A correction is a new tag.
- A pin is never edited in place. A change is a new pin entry made through the procedure of section 5, and the previous entry stays so that prepared directories stay valid.
- Only the orchestrator or a maintainer pushes branches, tags and release assets.

## 2. Cadence

- Review the upstream commits at least once a month and before each fork release.
- Record an outcome every time, even when nothing is merged (section 4).

## 3. Look-up, merge rule and audit checklist

### 3.1 Look-up without contact

Compare through the fork's own repository: open the compare page of the pinned fork commit against the upstream default branch on the fork's hosting page (a read-only view of what the fork already knows about its upstream). Never write to the upstream, never open an issue or a pull request there, never fetch it into a clone that holds credentials.

### 3.2 Merge rule

- Merge or cherry-pick only commits that were read in full.
- A commit that adds code of unknown origin is not merged.
- Every merge gets the checklist of section 3.3, filled in the audit record.
- An upstream rebase or force-push affects only the next look-up. It never affects an existing pin, because a pin names a full commit of the fork and the hash of a release asset.

### 3.3 Provenance checklist (five items)

Run it on every candidate commit or range, and write the result in the record.

1. **Headers.** Every new or changed file: copyright and licence headers present and compatible; no header removed.
2. **File names like another emulator's.** New files whose names or layout match another emulator's sources.
3. **Third-party directories.** New directories that hold copied third-party code, data or binaries.
4. **New tables.** New lookup tables, coefficient tables or constant blocks, compared with known permissive and copyleft sources.
5. **New network code.** Any new code that opens a connection or downloads something; the runner must keep making no network connection.

Also check, per commit: `git grep -il "GNU General Public"` finds nothing outside `THIRD_PARTY_NOTICES.md`, and every match in that file is explained. This search finds licence texts only. It does not find a comment that names copyleft code as a source, so also search the tree for the names of known copyleft projects. And `THIRD_PARTY_NOTICES.md` of the fork is updated when the answer to items 1 to 4 changes what is credited.

## 4. Audit record

One record per pin, kept in this file, newest first. The record names: upstream base commit, fork commit, date, reviewer, checklist result, whether the notices were updated, the hashes of the new snapshot asset, and a link to the pin record.

### 4.1 Template

```text
Pin: <fork commit, 40 digits>      Tag: reforge-base-<commit7>
Upstream base seen: <commit>       Upstream commits reviewed: <range or count>
Date: <yyyy-mm-dd>                 Reviewer: <maintainer>
Checklist: 1 headers <ok|issue>; 2 names <ok|issue>; 3 directories <ok|issue>; 4 tables <ok|issue>; 5 network <ok|issue>
GPL grep of the tree: <empty|matches explained>
Notices updated: <yes|no>          Notices file commit: <commit>
Snapshot asset: <file>, <size> bytes, SHA-256 <hash>
Toolchain manifest SHA-256: <hash>
Pin record: docs/engine/pin-record.md
Outcome: <merged | seen, not merged | nothing new>, reason, next review date
```

### 4.2 Records

```text
Pin: 955a125621343c5dfbb08d3e9724fea4d6bfb299      Tag: reforge-base-955a125
Upstream base seen: 5ebcc59 (one commit ahead of the pin: a cache of translated code windows, 688 lines added)
Upstream commits reviewed: the one above, by its description and size only; not read in full
Date: 2026-11-28                                   Reviewer: maintainers (first entry written by the engine epic)
Checklist: not applicable to the pin itself (the pinned commit was audited before the first spike); the unmerged upstream commit was not audited
GPL grep of the tree: empty (one mention in scripts/mcformat.py says no GPL code was used)
Notices updated: yes, on the branch reforge/attribution, not yet part of this pin (see below)
Snapshot asset: ps2-reforge-engine-955a12562134.tar.gz, 1576484 bytes, SHA-256 09c55b930f2e4913d13588c30be1201c35857322e62d5c12b618a30e1c99caa6
Toolchain manifest SHA-256: 7b39ec1dc6b19b1d6b1ac801cfbe5e20ac26232bcafa91b84b055855c5161f8e
Pin record: docs/engine/pin-record.md
Outcome: seen, not merged. Reason: the pin is the audited commit used by the first spikes, and a merge needs its own audit. The attribution commits change the fork's head, so anything distributed later shall use the commit that carries the reviewed attribution (a second pin entry). Next review date: 2026-12-28
```

### 4.3 Source prepared for the engine import (EPIC-026 `TASK-492`)

**Status: prepared locally, NOT approved and NOT published. The import is blocked.** Nothing here is a pin, a tag, an approval or a legal conclusion. The import waits until every open item below is resolved and recorded and the independent reviews are done.

```text
Source candidate: 301f007d2079cf17e0b70b16a041c28453208c8b   (a local branch of a fresh clone, not pushed, no tag)
Built from: the pinned commit 955a125 and the heads of the two unmerged fork branches, e3d07ac and 28dd251, joined by two merge commits
Added on top: the libchdr licence text and its holder (Romain Tisserand) in tools/ps2_disc_toolkit/containers.py and in the new
              section 5.6 of THIRD_PARTY_NOTICES.md (section 5.3 is now only for MAME); the revisions of the mymc and ps2sdk memory-card sources
              that the author of the candidate reports, in the notices table
Ancestors: e3d07ac yes, 28dd251 yes (both as merge parents)
Inventory: docs/engine/licence-inventory.md, command of TASK-491 with --candidate set to the source candidate
Tag: not created. Name proposed by the plan: reforgeon-import-<commit7>, after approval.
```

The candidate and the merges it contains exist only in a local clone. They are **not published**: no remote branch of that clone contains the candidate, and no tag points at it. Its copy of the fork's branches has `reforge/base` at `955a125` and the two unmerged heads at `e3d07ac` and `28dd251`. Nothing was fetched for this review, so a later change in the fork would not show.

#### What the inventory found

The scan read 326 commits and 1171 blobs (317 in the candidate tree, 854 only in history). It found no submodule. It **blocks** the import:

| Blocking item | Candidate tree | Blobs with a history reason |
| --- | --- | --- |
| Notices line 17 (ps2sdk, AFL 2.0). The licence is one that `.agents/rules/licensing.md` never allows as a source of code, and the row says that whether `mcman` code was copied is not recorded. The row names the directory `runtime/src/iop/`, so every file there is covered, also files that the row does not name one by one | 23 files | 160 |
| Notices line 18 (mymc, licence to be confirmed) | `runtime/src/iop/sio2.cpp` and `scripts/mcformat.py` | 4 |
| Notices line 20 (maxcso and CISO, licence to be confirmed if any code was taken) | `tools/ps2_disc_toolkit/containers.py` | 1 |
| Names in refused or unconfirmed rows that are not paths of the candidate tree: lines 17 (9 names), 18 (5), 20 (1) and 38 (1). The table below says what each one refers to | 4 rows, 5 reasons | not counted for history |
| Refused or unconfirmed terms outside the tables of the notices file. They are headings, licence text and statements about the review, which no recorded check covers | 10 places | not counted for history |
| The notices file holds the text of the AFL, and no person is recorded as having checked that file | 1 file | 2 older versions |
| The old game patch under `docs/urban-reign/` | not in the tree | 2 |

A file can be in more than one row. A covered file is **not shown to contain copied code**: the inventory reads what the notices say and does not compare code. It also does not show that the other files are free of third-party code. History reasons block methods A and B. The maintainer chose method C ([decision 2](../plans/026-decisions.md)), which imports no history.

#### What the files say about their sources

Read with git at both commits. Line numbers are for `955a125` / `301f007`; one number means the same line in both. This is what the files **say**. No code was compared with any upstream. A citation does not show that code was copied, and a file without one is not shown to be free of third-party code. `955a125` has no `THIRD_PARTY_NOTICES.md`, so notices lines are at `301f007` only.

| Files | What the files say | What the notices say | Not checked by anyone |
| --- | --- | --- | --- |
| `runtime/src/iop/sio2.cpp` | The ECC code names functions of mymc and `mcman` (252 and 284-285 / 254 and 286-287). Other comments name `mcman` for card behaviour and ps2tek for two card commands. Only the candidate adds a credit with the public-domain claim and the AFL (252-253) | Lines 17 and 18 | Whether any code comes from mymc or `mcman` |
| `scripts/mcformat.py` | Its header names mymc files and calls mymc public domain. It also names `mcman` files and functions, with the AFL, and says that no GPL code was read or used (13-18). Comments through the file name functions, constants and structures of both. **The self-test compares with eight values that its comment gives as the first entries of a table in `mcman`** (451-452 / 454-455). Only the candidate adds a credit (27-28) | Lines 17 and 18. They do not mention these values | The same, and where the eight values come from |
| `tools/ps2_disc_toolkit/containers.py` | The CHD layout and the dictionary alignment "follow" MAME and libchdr (1-3 / 1-4). At the pin there is one licence notice, with the MAME holder. The candidate also has the libchdr notice with its holder (36-39). The CSO reader uses "public" CISO v1/v2 header and block-index rules, and names Booster and maxcso (ISC) as their source (37-38 / 68-69) | Lines 19 and 20. Line 20 says that no code is known to be taken from maxcso or CISO | Whether code comes from any of these projects. The libchdr notice was not compared with the upstream file |
| The 11 files that line 17 lists by name | Each cites ps2sdk for behaviour, numbers or layouts. `cdvd.cpp`, `hw.cpp`, `io.cpp`, `libs.cpp`, `romdir.cpp`, `sif.cpp` (all in `runtime/src/iop/`), `runtime/src/disc.cpp` and `runtime/src/kernel.cpp` also name the AFL. `runtime/src/iop/cdvdfsv.cpp`, `runtime/src/gs/gs.cpp` and `runtime/src/gs/gif.cpp` do not. No comment found says that ps2sdk code was copied. `gs.cpp` also credits its block tables to Play! (candidate only, 139-141; notices line 15) | Line 17: behaviour, numbers and layouts were reimplemented, "not copied code" | That statement |
| The other 12 files in `runtime/src/iop/`, which line 17 covers only through the directory | `sio2.cpp`: see above. The other 11 do not name ps2sdk or `mcman`: `cpu.cpp`, `hw.hpp`, `io.hpp`, `iop.hpp`, `kernel.cpp`, `kernel.hpp`, `romdir.hpp`, `sif.hpp`, `sio2.hpp`, `spu2.cpp` and `spu2.hpp`. `spu2.cpp` names public hardware documentation | Line 17, through the directory name | Whether line 17 should cover each file |

First line that cites ps2sdk in each of the 11 files: `cdvd.cpp` 50, `cdvdfsv.cpp` 57, `io.cpp` 32, `libs.cpp` 266, `romdir.cpp` 26, `sif.cpp` 149 and `hw.cpp` 257 (all in `runtime/src/iop/`), `runtime/src/disc.cpp` 28, `runtime/src/gs/gs.cpp` 75, `runtime/src/gs/gif.cpp` 129 and `runtime/src/kernel.cpp` 551. These lines are the same at both commits.

**The 286 `no-marker` files.** The label means only that the inventory's patterns found no licence text. It does not show where a file comes from. A search of these files at both commits found sources that no row of the notices gives for them:

- **ps2sdk, in 16 test files.** 12 also name the AFL: `cdvd_sc_rc`, `disc_layers_ilink`, `fileio_layouts`, `ioman_drivers`, `iop_boot_flags`, `iop_romdir`, `iop_tales`, `loadfile_elf`, `sif_bind_wait`, `sif_call_overlap`, `sif_dma_intr` and `spu2_core0`. Four do not: `cdvd_stream_stat`, `iop_reboot_empty`, `sif_spr_dma` and `sif_unhandled_cmd`. All are `tests/<name>.cpp`.
- **PCSX2, named for how the hardware behaves, in three files:** `runtime/include/ps2/vu_ops.hpp` (158, which names a part of PCSX2), `runtime/src/vu_micro.cpp` (573) and `runtime/src/gs/gs.cpp` (582 / 585). `gs.cpp` is not a `no-marker` file: it is in line 17, but for ps2sdk. PCSX2 is copyleft, and the search for GPL text does not find these comments. They do not say whether anyone read PCSX2 code or only watched how it behaves.
- **libchdr, "read" to learn the CHD rules, with nothing copied:** `scripts/chd.py` (20-21), `recomp/chdunpack/chdunpack.cpp` (11-12) and `recomp/chdunpack/codecs.cpp` (3-4). Line 19 names only `containers.py`.
- **ps2tek, as public documentation of GS memory and registers:** `runtime/src/gs/gpu/hwcache.cpp` (1) and `runtime/src/gs/gpu/hwstat.cpp` (1). The notices mention "public PlayStation hardware documentation" in general (section 2.1), but do not name ps2tek. `docs/references.md` records it as a source without a licence that is read online and not copied.

One name is not a citation: `runtime/src/disc_bundle.cpp` (356-366 and 393) and `runtime/include/ps2/disc_bundle.hpp` (67) use `ps2recomp` as the name of a cache folder. A different, GPL-3.0 project has the same name (`docs/references.md`). The shared name does not show where any code comes from. The two files are the same at both commits.

This search looked for names that are known to matter. It cannot show that no other file has an unnamed source.

**Other points about the notices file.** It belongs to the fork, so this review did not change it.

- Some of its line numbers are for the pin. At `301f007`, the block tables in `gs.cpp` are at 142-150 (line 15 says 139-147). The length and distance tables in `gpu.cpp` are at 1496-1499 and 1765-1768 (line 16 says 1494-1498 and 1761-1764).
- Line 18 gives lines 252-285 of `sio2.cpp`. At `301f007` these lines hold the credit and the ECC calculation. They leave out the ECC check (286-296), which has its own mymc and `mcman` citation.
- Its GPL check (section 4) is correct for `reforge/base` at `955a125`. At `301f007`, the same search also finds the notices file itself, and the word GPL is also in that file.

#### Names that the inventory could not resolve

These results say what a name refers to. They do **not** clear a row.

| Line | Name | What it refers to |
| --- | --- | --- |
| 17 | `cdvd.cpp`, `cdvdfsv.cpp`, `io.cpp`, `libs.cpp`, `romdir.cpp`, `sif.cpp`, `hw.cpp` | Files in `runtime/src/iop/`, the directory before the list. Only `hw.cpp` is also the name of another file (`runtime/src/hw.cpp`) |
| 17 | `mcman` | The memory card module of ps2sdk. It is not a path in the fork |
| 17 | `37a871c4b1def9489bea6bc16439095fa9edd355` | According to the row, the ps2sdk commit that was checked. This was not checked upstream |
| 18 | `ps2mc.py`, `ps2mc_dir.py`, `ps2mc_ecc.py` | Files of mymc. `scripts/mcformat.py` (14-15) names the same files. They are not in the fork |
| 18 | `https://github.com/ps2dev/mymc` | The upstream repository that the row and `scripts/mcformat.py` (15) name. It was not opened |
| 18 | `db5d9e1c141cbbc4ba4e374f73a0518a8d75b7ef` | According to the row, the mymc commit that was checked. This was not checked upstream |
| 20 | `v1/v2` | The two CISO header versions ("CISO v1/v2 header"). The slash makes it look like a path. It is not one |
| 38 | `tools` | **As a path, a false alarm.** The licence cell says "the licences of the bundled tools": the programs that come with MinGit. It does not mean the fork's `tools/` directory. No path in the candidate has MinGit in its name, and the row is in the table of downloads that the repository does not distribute. The row still has refused terms, and the review of that download is separate |

#### Game-specific files

This covers the files that the inventory lists as game-specific. All of them are the same at both commits. No serial, game name or table value is repeated here.

| File | Finding |
| --- | --- |
| `runtime/include/ps2/pace.hpp` | **Game-specific code in the runtime.** It holds a table with one entry, chosen by game serial. The rest of the file works for any game |
| `tests/pace.cpp` | **Partly game-specific.** It checks that table entry. Its other tests use made-up input |
| `scripts/gt4_core.py` | **Game-specific code in the normal build.** It unpacks the program of one game. `scripts/port.sh` (165-172) runs it when the disc has a file with one fixed name, unless an unpacked program is already there |
| `scripts/port.sh` | **Game-specific code in the normal build.** It contains the check described above. The text that looks like a serial (150) is only an example in a comment. The adapter runs this script for every build |
| `scripts/gow2_health.py` | **Game-specific development tool.** It reads fixed memory addresses of one game. The build does not use it |
| `scripts/hwmem.py` | **Game-specific development tool.** It has a fixed list of game scenes. The build does not use it |
| `tests/fileio_layouts.cpp` | Generic test. It uses a serial in a comment and in a made-up `SYSTEM.CNF`. It has no game-specific code |
| `host/main.cpp` | Example in a comment. The code reads the serial of any game, to use it as the window title |
| `runtime/include/ps2/disc_bundle.hpp`, `app/app.ps1`, `.github/ISSUE_TEMPLATE/playtest.yml` | Example in a comment or in placeholder text. No game-specific code |

In `system.cpp` (767-784), the value of `PS2_PACE` is used first if it is valid. Otherwise the table is used, and a game that is not in it has no limit. When the limit is on, `kernel.cpp` holds the game thread. The host can set `PS2_PACE` from a game's settings file, so the same limit can be set without the table.

The table and the step in `port.sh` both conflict with the rule that universal code contains no per-game logic (`AGENTS.md`, `.agents/rules/architecture.md`). The rule in `.agents/rules/compiler.md` covers only translation code, so it does not apply to them. Neither is fixed here. This review found no game-specific code in `recomp/`, but searches cannot rule it out. Other development scripts, such as `scripts/speedcheck.py`, `scripts/soundcheck.py` and `scripts/webspeed.mjs`, also have fixed scenes or default values for a game. The patterns of the inventory do not find them, so its list is not complete.

#### Open items that block the import

1. **`D-054`, open: the memory-card code.** `runtime/src/iop/sio2.cpp` and `scripts/mcformat.py` cite mymc and the ps2sdk memory card module (`mcman`) as sources. The self-test of `scripts/mcformat.py` also uses eight values that its comment gives as entries of a table in `mcman`. The origin of neither file is settled, and the repository alone cannot settle it. The maintainer decides how to go on.
2. **`D-055`, open: the disc container reader.** For `tools/ps2_disc_toolkit/containers.py`, notices line 20 says that no code is known to be taken from maxcso or CISO, and that the licence is to be confirmed if any is. The maintainer decides how to go on.
3. Every other blocking item of the inventory: the other files of line 17, the rows with names that are not in the tree, the text outside the tables and the AFL text in the notices file. Each needs a recorded result. The table of names above is only evidence for that result.
4. The game table in `runtime/include/ps2/pace.hpp` and the game-specific step in `scripts/port.sh` that runs `scripts/gt4_core.py`. Each needs a decision and a change in the source, or a recorded exception.
5. The personal contact in the fork's README (section 6.5 of the [EPIC-026 plan](../plans/026-native-engine.md)).
6. The citations that the notices do not cover: ps2sdk in 16 test files, PCSX2 in three files, libchdr in three files and ps2tek in two files. Each group needs a recorded result.
7. The independent provenance review of the final source commit, and the choice of who compares code with which upstream. The review of origins and module facts recorded here compared no code, so it does not replace that work.

None of these items is resolved. In particular, nothing in this section resolves `D-054` or `D-055`.

#### What was checked, and what is only reported

- **Checked with git in a local clone, read-only:** the commits, their parents and messages; the branches and tags; both libchdr notices with the name of their holder; the text of the notices rows; the `pace.hpp` blob and its use; the citations, names, game-specific files and module facts described above. A list made with `git rev-list --objects` held the same 326 commits and the same 1171 blobs as the inventory. Two runs on Windows and one on Linux gave the same report, byte for byte.
- **Reported by the author of the candidate, and not checked again:** the three mymc files that say "Public Domain" at `ps2dev/mymc` commit `db5d9e1c141c`, and that this repository has no licence file; the holder (jimmikaelkael, 2009) and the licence in the `mcman` headers; that `scripts/test_memcard.py --checker-only` passed. The security review did not download anything or run any code of the fork.
- **Not done:** the C++ tests. The build of the runtime needs the wgpu-native headers, which are a separate download. No code was compared with mymc, `mcman` or any other part of ps2sdk, maxcso, CISO, PCSX2, MAME or libchdr.

## 5. Pin update procedure

Each step is written in the audit record.

1. Fetch the new fork commit into a clean clone and check that the full 40-digit commit equals the one that was reviewed.
2. Build the deterministic archive twice with the command of `docs/engine/pin-record.md` section 2.1 and compare the two SHA-256 values; they must be equal.
3. The orchestrator tags and uploads the asset (section 2.2 of the pin record).
4. Download the asset anonymously over HTTPS and compare size and SHA-256 with step 2 (section 2.3 of the pin record).
5. If a data line of the fork's scripts changed, update the nine toolchain archives from the scripts, compare each new digest with the vendor page, update the drift fixtures, and recompute the toolchain manifest hash with the shell procedure of section 5.1 of the pin record, then with the independent test writer.
6. Add the new entry to `crates/reforgeon-engine/src/builtin_pin.toml` and run `cargo test -p reforgeon-engine --test builtin_pin --test drift`.
7. Keep the previous pin entry so that prepared directories stay valid.

## 6. When something disappears

### 6.1 The upstream disappears

The upstream is deleted, made private, relicensed or taken down. The fork and its release assets are the source of truth, and nothing in `prepare` contacts the upstream. The maintainers keep an offline `git bundle` of each pinned commit (its SHA-256 is in the pin record). A relicensing applies only to commits after the change. A takedown notice goes to counsel and stops merges and releases until it is answered.

### 6.2 The fork or its asset disappears

`prepare` fails closed with `RF-ENGINE-002`: a different file cannot match the pinned hash. Recovery is to re-publish the archive from the bundle and check that its SHA-256 equals the pin. If it differs, the pin is replaced through the procedure of section 5, never edited in place.
