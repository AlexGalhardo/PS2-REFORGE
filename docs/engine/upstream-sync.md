# Engine fork: upstream synchronisation routine

How the project keeps its engine fork in step with the upstream project it was forked from, without ever contacting that project, and how every pinned commit is audited. Applies to ADR-0003 consequences 4, 5 and 7. Nothing here is legal advice.

## 1. Rules in one place

- The fork is `github.com/AlexGalhardo/ps2-reforge-engine`. The built-in pin names a full commit of the fork and the SHA-256 of a release asset of the fork (`docs/engine/pin-record.md`). Nothing in `reforgeon engine prepare` contacts the upstream.
- No contact with the upstream project is made or planned (ADR-0007). Contributions, if any, are decided case by case by the maintainers.
- `reforgeon/base` is never rebased and never force-pushed. Upstream changes enter by merge or cherry-pick commits, so every pinned commit stays reachable.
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

**Status: prepared locally, NOT approved.** Nothing here is a pin, a tag or an approval. The import waits until the open items below are cleared and the independent reviews are done.

```text
Source candidate: 301f007d2079cf17e0b70b16a041c28453208c8b   (a local branch of a fresh clone, not pushed, no tag)
Built from: the pinned commit 955a125 and the heads of the two unmerged fork branches, e3d07ac and 28dd251, joined by two merge commits
Added on top: the libchdr licence text and its holder (Romain Tisserand) in tools/ps2_disc_toolkit/containers.py and in sections 5.3 and 5.6 of
              THIRD_PARTY_NOTICES.md; the checked revisions of the mymc and ps2sdk memory-card sources in the notices table
Ancestors: e3d07ac yes, 28dd251 yes (both as merge parents)
Inventory: docs/engine/licence-inventory.md, command of TASK-491 with --candidate set to the source candidate
Open items that block the import (all in the inventory report):
  1. runtime/src/iop/sio2.cpp and scripts/mcformat.py: the ECC and card-layout rules cite mymc and the ps2sdk memory card module (mcman, AFL 2.0)
     as sources. mymc: the three files that the code cites say "Public Domain" in their headers (ps2dev/mymc, commit db5d9e1c141c...), but that
     repository has no licence file. mcman: Copyright (c) 2009 jimmikaelkael, Academic Free License 2.0; whether code was copied is not recorded,
     and ADR-0001 rules out AFL code as a source of code. BLOCKED: neither origin can be proven from the repository.
  2. tools/ps2_disc_toolkit/containers.py: the notices row for the CISO/maxcso container driver says "no code is known to be taken; licence to
     be confirmed if any is". The inventory treats that row as unconfirmed.
History (methods A and B only): the old game patch under docs/urban-reign/ and four old versions of the memory-card files.
Tag: not created. Name proposed by the plan: reforgeon-import-<commit7>, after approval.
Fork tests: scripts/test_memcard.py --checker-only passed (disc-free, no build). The C++ tests were not run: the runtime build needs the
wgpu-native headers, which come from a download outside this task.
```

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
