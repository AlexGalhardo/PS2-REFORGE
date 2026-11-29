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

Also check, per commit: `git grep -il "GNU General Public"` stays empty, and `THIRD_PARTY_NOTICES.md` of the fork is updated when the answer to items 1 to 4 changes what is credited.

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
| Names in refused or unconfirmed rows that are not paths of the candidate tree: lines 17 (9 names), 18 (5), 20 (1) and 38 (1). Many are file names without their directory, commit ids or names of upstream files. On line 38 it is the word "tools", which is also the name of a directory. A person has to look each one up | 4 rows, 5 reasons | not counted for history |
| Refused or unconfirmed terms outside the tables of the notices file. They are headings, licence text and statements about the review, which no recorded check covers | 10 places | not counted for history |
| The notices file holds the text of the AFL, and no person is recorded as having checked that file | 1 file | 2 older versions |
| The old game patch under `docs/urban-reign/` | not in the tree | 2 |

A file can be in more than one row. A covered file is **not shown to contain copied code**: the inventory reads what the notices say and does not compare code. It also does not show that the other files are free of third-party code. History reasons block methods A and B. The maintainer chose method C ([decision 2](../plans/026-decisions.md)), which imports no history.

`runtime/include/ps2/pace.hpp` is the same file in the pinned commit and in the candidate. It has a table with one entry for a game serial, which `runtime/src/system.cpp` looks up at run time. This conflicts with the rules against game-specific code in the universal translator and runtime (`AGENTS.md`, `.agents/rules/architecture.md` and `.agents/rules/compiler.md`). The other files that the inventory lists as game-specific still need a person to classify them.

#### Open items that block the import

1. **`D-054`, open: the memory-card code.** `runtime/src/iop/sio2.cpp` and `scripts/mcformat.py` cite mymc and the ps2sdk memory card module (`mcman`) as sources. The origin of neither is settled, and the repository alone cannot settle it. The maintainer decides how to go on.
2. **`D-055`, open: the disc container reader.** For `tools/ps2_disc_toolkit/containers.py`, notices line 20 says that no code is known to be taken from maxcso or CISO, and that the licence is to be confirmed if any is. The maintainer decides how to go on.
3. Every other blocking item of the inventory: the other files of line 17, the names that are not in the tree, the text outside the tables and the AFL text in the notices file. Each needs a recorded result.
4. The game table in `runtime/include/ps2/pace.hpp`. It needs a decision and a change in the source, or a recorded exception.
5. The personal contact in the fork's README (section 6.5 of the [EPIC-026 plan](../plans/026-native-engine.md)).
6. The independent reviews of the origins and of the module facts.

None of these items is resolved. In particular, nothing in this section resolves `D-054` or `D-055`.

#### What was checked, and what is only reported

- **Checked with git in a local clone, read-only:** the commits, their parents and messages; the branches and tags; both libchdr notices with the name of their holder; the text of the notices rows; the `pace.hpp` blob and its use. A list made with `git rev-list --objects` held the same 326 commits and the same 1171 blobs as the inventory. Two runs on Windows and one on Linux gave the same report, byte for byte.
- **Reported by the author of the candidate, and not checked again:** the three mymc files that say "Public Domain" at `ps2dev/mymc` commit `db5d9e1c141c`, and that this repository has no licence file; the holder (jimmikaelkael, 2009) and the licence in the `mcman` headers; that `scripts/test_memcard.py --checker-only` passed. The security review did not download anything or run any code of the fork.
- **Not done:** the C++ tests. The build of the runtime needs the wgpu-native headers, which are a separate download. No code was compared with mymc, `mcman`, maxcso or CISO.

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
