# SDD-060: PlayStation Portable disc images, identity and module decryption

## Summary

- Status: Proposed draft (EPIC-035 `TASK-710`). Nothing here is implemented; every interface is planned and every limit is an initial value to be tuned.
- It specifies how `reforgeon-disc` reads this console's compressed disc images and package container, identifies a title, and how the new leaf crate `reforgeon-psp-crypto` and `reforgeon-core` classify, decrypt and protect the boot module with a key file the user supplies ([ADR-0016](../adrs/0016-psp-runtime-and-user-keys.md)).
- **The project never contains, downloads, generates, guesses or links to a key.** This document contains no key, no part of one and no instruction to obtain one. Tests use keys that the test itself generates.
- Only two formats have a permitted source that was read: the compressed images of section 5.2. The package container, the metadata files, the module header, the cipher scheme, the integrity codes, the key lengths and firmware recognition have **no permitted source found**; each is marked `BLOCKED` (section 3.4) and nothing was filled from memory.
- Shared names (`ConsoleId`, `TitleId`, error codes, exit codes, file formats) are defined in [SDD-000](000-shared-definitions.md); the additions this document needs are listed in its companion draft and marked where they depend on EPIC-031.
- Requirement areas covered: FR-IMPORT, FR-LIB (identity part), FR-CLI (`identify`, `keys status`), NFR-SEC, NFR-PRIV, NFR-PERF.

## 1. Purpose and scope

### 1.1 Purpose

Turn a file chosen by the user into a verified statement of fact about a PlayStation Portable title (console, identifier, title, region, state of the boot module), and, when the user has provided a key file, produce the decrypted boot module in a private working directory or a stable error that says exactly what is missing. This is the entry gate of the second console and the evidence for compatibility level C1 of that console. A title stays at "identified" until EPIC-036 to EPIC-038.

### 1.2 In scope

- Compressed disc images of this console behind the sector-source seam, with bounded decompression (section 5.2).
- The package container that wraps downloadable and game-sharing content, as a container the reader can open (section 5.3; `BLOCKED`).
- Reading the console's parameter file and disc identifier file for identification (section 6; `BLOCKED` for the layouts).
- Classifying the boot module as encrypted, already decrypted or zero-filled from its header (section 7).
- Decrypting executable modules with keys looked up by the tag in the module header, with integrity verification (section 8; `BLOCKED` for the scheme).
- The key file: format, location, validation, memory handling and the command that reports its status (section 9).
- A `Console` implementation and its registration (the interface is EPIC-031's).

### 1.3 Out of scope

- Any other use of the console's cryptography (save data, firmware, network).
- Firmware, BIOS and system software as input: refused (section 11).
- Analysis of the decrypted module beyond its headers (EPIC-036).
- Downloading, bundling, generating, deriving or linking to key material, and any document or tool that helps to obtain it.
- Recompilation, runtime, graphics and audio (EPIC-036 to EPIC-038).

## 2. Requirements covered

| Requirement | Obligation placed on this design | Where |
| --- | --- | --- |
| ADR-0016 section 3 (keys) | Own implementation of the scheme; keys come from a user file; no download; an already decrypted module is accepted without a key; keys, decrypted modules and derived data are local-only; tests use generated keys; firmware refused | 8, 9, 11, 14, 16 |
| ADR-0016 section 4 (formats) | Compressed images and package container behind the sector-source seam; identification from the console's own metadata files | 5, 6 |
| `.agents/rules/game-data.md`, keys section | No key or decrypted module in a commit, log, event, report, prompt or diagnostic bundle; a real key in a fixture is a release blocker | 9.6, 14, 16 |
| `.agents/rules/security.md` | Every parser has size, depth, time and memory limits; no panic on hostile input | 12, 14 |
| `.agents/rules/licensing.md` | Port nothing; no ADR-0013 pilot exists for this epic; no copyleft source read | 3 |
| ADR-0004 | Metadata only in agent contexts; tools return aggregates by default | 15 |
| EPIC-035 section 7 | `ConsoleId` value, `reforgeon_psp_crypto::decrypt_module`, trait `KeyProvider`, key file path and format, error codes, command `keys status` | 8, 9, 10 |

## 3. Sources and status of facts

### 3.1 Classification

Each technical statement in this document carries one of these classes (`.agents/rules/documentation.md`):

| Class | Meaning here |
| --- | --- |
| Fact (F) | Stated by a permitted source that was read; the source id is given |
| Developer claim (C) | Stated by a project document or a third-party author that was not re-read or not independently confirmed |
| Decision (D) | Taken by the plan, an ADR or this draft; no external source is needed or claimed |
| Assumption (A) | Needed to continue, with no source; a test or a maintainer answer must confirm it |
| Blocked (B) | Needs a permitted source that was not found; nothing is specified and no value is given |

A decision of this draft is "Proposed" until the maintainer approves it.

### 3.2 Source register

Consulted on 2026-11-29 over HTTPS with a generic client, with no account and no token. "Read" means that the text was read in full unless the row says otherwise.

| Id | Source (title, edition or version) | Address | Licence or terms | Where read | What it supports, exactly | What it does not support |
| --- | --- | --- | --- | --- | --- | --- |
| S1 | `README.md` of the `maxcso` repository, commit `961f232cf99d` (2024-01-26, default branch at the time of reading) | `https://raw.githubusercontent.com/unknownbrackets/maxcso/master/README.md` | Repository licence ISC (`LICENSE.md`, copyright 2014 Unknown W. Brackets); the README has no separate terms | Fetched and read in full | That CSO has versions and that ZSO uses LZ4; that block sizes other than 2048 exist and are not read by every program; that DAX is another format | Any byte layout; any limit |
| S2 | `README_CSO.md` of the same commit (blob `70289991fba6`) | `https://raw.githubusercontent.com/unknownbrackets/maxcso/master/README_CSO.md` | As S1 | Fetched and read in full | CSO version 1 header (little endian, 24 bytes of fields), index entry count and meaning, offset shift, uncompressed flag, raw deflate with a 15-bit window, final index entry; CSO version 2 as an experimental proposal | Behaviour on hostile input; real-world variance beyond the "may contain any values" remarks; any limit |
| S3 | `README_ZSO.md` of the same commit (blob `45e5f4025041`) | `https://raw.githubusercontent.com/unknownbrackets/maxcso/master/README_ZSO.md` | As S1 | Fetched and read in full | ZSO header and index (same shape as CSO version 1), magic, LZ4 blocks, uncompressed flag; the document calls the format "not final, and experimental" | The LZ4 block syntax; any limit |
| S4 | ISO 9660 as already used by [SDD-010](010-disc.md) section 5.3 | as recorded in SDD-010 | as recorded there | Not re-read for this draft | The existing reader of plain volumes | Whether this console's volumes are ISO 9660 (assumption A-1) |
| S5 | RFC 1951, DEFLATE Compressed Data Format Specification 1.3 (May 1996), named by S2 | `https://www.rfc-editor.org/rfc/rfc1951` | IETF Trust legal provisions; not checked here | Not read | Would define the raw deflate stream that S2 names | Everything, until read; a decoder is a dependency request item (section 5.2.4) |
| S6 | `lz4_Block_format.md` of the `lz4` repository (revised 2026-10-26, last change to the file 2026-10-27) | `https://raw.githubusercontent.com/lz4/lz4/dev/doc/lz4_Block_format.md` | The repository says every file outside `lib/` is GPL-2.0-or-later unless stated otherwise; this file states no other terms | Only the title block (the first 12 lines) was read; **the rest was not read** | Nothing | Everything: under `.agents/rules/licensing.md` a copyleft text is not a source for an implementation. The LZ4 syntax is `BLOCKED` (B-9) |
| S7 | PlayStation development wiki pages on the container, the metadata files and the module format | `https://psdevwiki.com/psp/` | Not checked | **Not read**: the server answered HTTP 403 to the generic client on 2026-11-29 and no workaround was tried. The site is not in `docs/references.md`, its terms were not checked, and a community wiki can host pages that list key material, so a maintainer decision is needed before any use | Nothing | Everything in B-1 to B-8 |
| S8 | Project documents: EPIC-035, EPIC-031, ADR-0001, ADR-0004, ADR-0006, ADR-0013, ADR-0015, ADR-0016, SDD-000, SDD-010, SDD-040, `.agents/rules/*`, `docs/references.md`, `docs/research/03-catalogo-de-referencias.md` | the repository, baseline commit `a5198d0` | Project | Read in full, except where a section was not needed | Decisions, rules and recorded second-hand claims | Format or algorithm facts, except as quoted claims (class C) |

Sources named by ADR-0016 or the catalogue that were **not opened**, and why:

| Source | Licence per the catalogue | Why not opened | What it would be needed for |
| --- | --- | --- | --- |
| `docs/DECRYPT.md` of the MIT toolkit `sp00nznet/psprecomp` | MIT | The briefing forbids reading decryption-tool source, and the documentation of such a tool cannot be checked beforehand for key material, which must never be opened. The maintainer decides whether documentation alone may be read (question Q-1) | B-5, B-6 |
| `uofw/uofw` | MIT-style `COPYING` | Firmware reverse-engineering source that includes the modules that perform decryption; same reason | B-1, B-2, B-5 |
| `pspdev/pspsdk`, `overdrivenpotato/rust-psp` | BSD-3-Clause, MIT | The briefing excludes `pspsdk` source; `rust-psp` is its Rust counterpart | B-1, B-3, B-4 |
| PPSSPP, `pspdecrypt`, `ps2sdk` and any GPL or unlicensed tool | GPL family, none, AFL-2.0 | Forbidden | none |

### 3.3 Coverage

| Topic | Permitted source read | Section | State |
| --- | --- | --- | --- |
| CSO (versions 0 and 1) layout and rules | S2 | 5.2 | Specified (F), limits are decisions |
| CSO version 2 | S2 (experimental proposal) | 5.2 | Detected and refused as an unsupported variant (D) |
| ZSO layout | S3 | 5.2 | Layout specified (F); block decoding blocked by B-9 |
| Raw deflate decoding | S5 not read | 5.2.4 | Dependency decision, not a format gap |
| Package container layout | none | 5.3 | `BLOCKED` (B-1) |
| Volume layout of this console's discs (paths of metadata and boot files) | none | 6.1 | `BLOCKED` (B-2); the volume being ISO 9660 is assumption A-1 |
| Parameter file layout | none | 6.2 | `BLOCKED` (B-3) |
| Disc identifier file layout | none | 6.3 | `BLOCKED` (B-4) |
| Module header, tags, state markers, decrypted size, mode | none | 7 | `BLOCKED` (B-5) |
| Cipher scheme, integrity codes, key lengths | none | 8 | `BLOCKED` (B-6) |
| Firmware and system software recognition | none | 11 | `BLOCKED` (B-7); default-deny does not need it |
| Region mapping | none | 6.6 | `BLOCKED` (B-8); region is `unknown` meanwhile |
| LZ4 block syntax | S6 (not usable) | 5.2 | `BLOCKED` (B-9) |

### 3.4 Blocked register

| Id | Missing source for | Tasks that wait | What can proceed |
| --- | --- | --- | --- |
| B-1 | Package container layout and its variants, including variants that carry their own protection | `TASK-714`, part of `TASK-715` | The reader's interface, the bounded-offset rules and the property tests on those rules (section 5.3) |
| B-2 | Where the parameter file, the identifier file and the boot module sit on the volume, and their names | `TASK-716`, `TASK-720` | The strict text rules, the cross-check rule, the identity record shape |
| B-3 | Parameter file layout | `TASK-716` | Size and string caps |
| B-4 | Disc identifier file layout | `TASK-716` | Size and string caps |
| B-5 | Module header fields, tag width and position, which values mark encrypted, decrypted, and what "mode" means | `TASK-717`, `TASK-718`, `TASK-720`, `TASK-721` (tag listing) | The state enum, the zero-filled rule (own definition), the error model |
| B-6 | The cipher steps, the integrity codes, key lengths per tag | `TASK-718`, `TASK-719` (length table), `TASK-711` (which crates) | The crate boundary, `KeyProvider`, the never-return-garbage rule, key file parsing apart from key length |
| B-7 | How a firmware or system-software package looks | part of `TASK-724` | Default-deny refusal (section 11) |
| B-8 | Region derivation | part of `TASK-716` | `region: unknown` |
| B-9 | LZ4 block syntax from a permitted source (or a dependency decision) | `TASK-713` | The ZSO header and index validation, which are specified by S3 |
| B-10 | Not a source gap: raw deflate decoder (and LZ4 decoder) are dependencies the plan did not request | `TASK-712`, `TASK-713` | Header and index validation, block-store paths with the "uncompressed" flag |

A task that waits on a blocked item stops at that item and says so. It does not ship a stub that returns plausible data ([Rust rules](../../.agents/rules/rust.md)): the unfinished path returns an explicit "not implemented" error and stays tracked.

## 4. Design overview

```text
path --> DiscImage::open --> sniff content --+--> plain volume reader (SDD-010) --------+
                                             +--> CsoSource / ZsoSource ----------------+--> SectorSource (2048-byte sectors)
                                             +--> PackageSource (BLOCKED, B-1) ---------+
SectorSource --> volume reader --> identity files (BLOCKED B-2..B-4) --> PspIdentity --> Console::identify

Console::read_boot_executable --> bytes (bounded)          (reforgeon-disc, psp module)
bytes --> reforgeon_psp_crypto::classify_module --> ModuleState                    (leaf crate, pure)
bytes + KeyProvider --> reforgeon_psp_crypto::decrypt_module --> DecryptedModule   (leaf crate, pure)
reforgeon-core::keys: key file --> validated KeyStore (implements KeyProvider)     (core, the only reader of the key file)
reforgeon-core: DecryptedModule --> builds/<TitleId>/<BuildId>/work/ (private, deleted with the build)
```

Design rules:

1. **Content, not extension.** The format is chosen by content; the extension is a hint for messages only (as SDD-010 section 3).
2. **Default-deny.** An input is accepted only when it is a recognised container whose volume carries the identity files. Everything else is refused with a stable code (section 11).
3. **Pure crypto crate.** `reforgeon-psp-crypto` does no file, network or log I/O and has no workspace dependency. It receives bytes and a `KeyProvider` and returns bytes or a typed error.
4. **One reader of the key file**, in `reforgeon-core`. The disc crate never sees a key; the crypto crate never sees a path.
5. **Never garbage.** `decrypt_module` returns data only after every integrity check of the scheme passed. A wrong key is an error.
6. **No key in any value that can be formatted.** Errors, events, reports and logs carry tags (public metadata) and lengths, never key bytes (section 9.6).
7. **Layering unchanged.** `reforgeon-disc` depends on no workspace crate (SDD-010 section 3). `reforgeon-core` may depend on `reforgeon-psp-crypto`. The module state is computed by core from the bytes that `Console::read_boot_executable` returns, so the disc crate does not depend on the crypto crate (question Q-6).

## 5. Disc and container formats

### 5.1 Detection

By content, in this order. The magic values of the first two rows are facts (S2, S3); the others are SDD-010 rows.

| Test | Result |
| --- | --- |
| First 4 bytes are the ASCII text `CISO` | Compressed image, family "CSO" (section 5.2) |
| First 4 bytes are the ASCII text `ZISO` | Compressed image, "ZSO" |
| Magic of the package container | `BLOCKED` (B-1): until a source is approved the container is not detected and such a file falls to the last row |
| First 8 bytes `MComprHD` | CHD, read by the existing reader. An image of this console may arrive as CHD; identification then proceeds on the logical sectors (A-2) |
| `CD001` at sector 16 | Plain volume (SDD-010) |
| Anything else | Not recognised: the unsupported-format code of the existing reader (`RF-DISC-002`) |

### 5.2 Compressed images (CSO, ZSO)

Both implement the sector-source trait of EPIC-031 `TASK-612` (name defined there; SDD-010 calls it `SectorSource`). They are read-only, seekable, and decode one block at a time.

#### 5.2.1 Header (F: S2, S3)

All fields are little endian. The header has 24 bytes (4 + 4 + 8 + 4 + 1 + 1 + 2).

| Offset | Size | Field | Rule from the source | Rule of this design |
| --- | --- | --- | --- | --- |
| 0 | 4 | magic | `CISO` (CSO) or `ZISO` (ZSO) | Anything else: not this reader |
| 4 | 4 | `header_size` | CSO: "does not always contain a reliable value". ZSO: always `0x18` | CSO: ignored. ZSO: any other value is an unsupported variant. The data layout always uses 24 |
| 8 | 8 | `uncompressed_size` | Total size of the original image | `1 ..= max_logical_bytes`, else a limit error; zero is malformed |
| 16 | 4 | `block_size` | CSO: usually 2048; ZSO: usually 2048. Other sizes exist and some programs cannot read them (S1) | Power of two in `2048 ..= max_block_bytes`, else an unsupported variant |
| 20 | 1 | `version` | CSO: 0 or 1 for the layout described; 2 for the experimental layout. ZSO: always 1 | CSO 0 or 1: accepted. CSO 2: unsupported variant (D). ZSO other than 1: unsupported variant |
| 21 | 1 | `index_shift` | Left shift applied to index values | `0 ..= max_index_shift`, else an unsupported variant |
| 22 | 2 | unused | CSO: "may contain any values". ZSO: always 0 | Ignored for both (tolerant reader; D) |

#### 5.2.2 Index (F: S2, S3)

- The index follows the header. It has `ceil(uncompressed_size / block_size) + 1` entries of 4 bytes.
- The low 31 bits of an entry, shifted left by `index_shift`, give the position of the block's stored bytes in the file. A block's stored length is the next entry's position minus this one. With a non-zero shift, the stored length may be larger than the data because of padding between blocks.
- Entries must be non-decreasing. Reordering and deduplication of blocks are not supported.
- The high bit says the block is stored uncompressed. Otherwise a CSO block is raw deflate with a 15-bit window and no zlib header (S2), and a ZSO block is LZ4 (S3).
- The final entry marks the end of the data and "normally" the end of the file.

#### 5.2.3 Validation rules of this design (D)

All arithmetic is checked. Validation runs before any block is decoded.

```rust
// pseudocode, planned: own rules, no algorithm from a source is involved
fn open_compressed(file, limits) -> Result<Source, PspError> {
    require file_len <= limits.max_container_bytes;                 // RF-PSP-003
    let header = read_exact(file, 0, 24)?;                           // short file: RF-PSP-002
    check magic, header_size (ZSO), version, block_size, index_shift;  // RF-PSP-001 on unsupported values
    require 1 <= uncompressed_size <= min(limits.max_logical_bytes, disc_limits.max_logical_bytes); // RF-PSP-003
    let entries = ceil_div(uncompressed_size, block_size) + 1;
    require entries <= limits.max_index_entries;                    // RF-PSP-003, before allocating
    let data_start = 24 + 4 * entries;                              // checked
    require data_start <= file_len;                                 // RF-PSP-002
    read the index in one bounded read (at most max_index_bytes);
    let mut previous = data_start;
    for entry in index {
        let position = (entry & 0x7FFF_FFFF) << index_shift;       // u64, checked
        require position >= previous;                               // non-decreasing, never before the data
        require position <= file_len;                               // RF-PSP-002
        previous = position;
    }
    require last position <= file_len;
    // per block, at read time:
    //   stored_len = next - this; require stored_len <= block_size + (1 << index_shift) + max_block_slack;
    //   expected_out = block_size, or the remainder for the last block;
    //   an uncompressed block must have stored_len >= expected_out;
    //   a compressed block must decode to exactly expected_out bytes and consume at most stored_len.
}
```

Block read rules:

1. A sector read maps to one block (`block_size` is a multiple of 2048 and at least 2048, so a sector never straddles blocks). A read past `uncompressed_size` is the existing end-of-image error.
2. The decoder gets an output buffer of exactly `expected_out` bytes. It may not write more; fewer bytes or trailing stored bytes are `RF-PSP-002`. This bounds every decompression by `block_size`, whatever the ratio of the input.
3. The last index entry is checked against the file length, but trailing bytes after it are tolerated (the source says "normally EOF").
4. A small least-recently-used cache of decoded blocks, bounded by `block_cache_bytes`, serves repeated reads. Identification reads only the blocks that hold the volume descriptor, the root directory and the identity files.
5. Streaming hash and export: the image hash is of the container file as stored, like CHD in SDD-000 section 2.1. Export to a plain image decodes blocks in order and checks the cancellation flag between blocks.

#### 5.2.4 Decoders (B-9, B-10)

- CSO needs a raw deflate decoder and ZSO needs an LZ4 block decoder. Neither is in the dependency allow-list. `flate2` is already in the lock file through `chd`, but a direct dependency still needs approval. The plan's `TASK-711` covers only the cipher and integrity-code crates (contradiction C-8); the companion dependency request raises both decoders.
- Until a decoder is approved, `TASK-712` and `TASK-713` can implement and test everything in 5.2.1 to 5.2.3, including blocks stored uncompressed, and the compressed path returns an explicit "decoder not available" error. They shall not ship a decoder written from memory or from a copyleft text (S6).
- Test fixtures need an encoder side. A raw deflate "stored" block and an LZ4 sequence made only of literals are valid streams that the test builder can write by hand from the formats, but they do not exercise real compression. Real compressed fixtures need a dev-only encoder, a separate approval.

### 5.3 Package container (BLOCKED, B-1)

No permitted source for the layout was found. The plan's decisions (class D) that survive without it:

- The reader exposes inner files by name, with offsets and lengths bounded by the container length: every `offset + length` is computed with checked arithmetic and must not exceed the file length (`RF-PSP-002` otherwise).
- Inner entries are read through the same bounded reader as ordinary files; a name is data and is never joined to a host path (SDD-010 section 8).
- Limits: `max_package_entries`, `max_package_entry_bytes` (section 12).
- A container whose inner content is marked as protected by anything other than the module scheme of section 8 is refused as an unsupported variant, never opened (ADR-0015 rule 3; question Q-5).
- Entries that overlap each other or the header are rejected only if the layout source says they cannot (not decided here).

What cannot be written: the magic, the header fields, the entry names, the entry order, how a variant is told from another. `TASK-714` stops at this item.

### 5.4 Plain volume (A-1)

Assumption A-1: the logical volume of a plain image of this console is ISO 9660 and the existing reader of SDD-010 reads it through the sector source. The plan implies it ("plain and compressed images behind the sector-source seam") but no permitted source was read. A test on a synthetic volume confirms the plumbing, not the claim. If the assumption is false, section 6 changes.

## 6. Identification

### 6.1 Flow (D)

1. Open the container (section 5), build the sector source, open the volume.
2. Look up the parameter file and the disc identifier file at fixed paths (names and directories `BLOCKED`, B-2). No directory walking: at most `max_lookup_depth` path components, each looked up in one directory read under SDD-010's directory limits.
3. Read each file under its size cap, decode, and take the identifier, the title and the region.
4. Cross-check the identifier from both files (section 6.4).
5. Build `PspIdentity` and return it through `Console::identify` (EPIC-031). A volume that carries none of the files returns the registry's "not recognised" result (code defined by EPIC-031), not a PSP error. A volume that carries one file but not the other, or malformed ones, returns `RF-PSP-004`.

Identification reads only the blocks it needs and never hashes, as in SDD-010.

### 6.2 Parameter file (BLOCKED, B-3)

Layout unknown. Bounds that do not depend on it (D): size cap `max_param_bytes`; at most `max_param_entries` entries; every text value is decoded under section 6.5; offsets and lengths inside the file are checked against the file length before use; unknown entries are ignored, not an error.

### 6.3 Disc identifier file (BLOCKED, B-4)

Layout unknown. Bounds (D): size cap `max_disc_id_bytes`; text under section 6.5.

### 6.4 Cross-check (D)

The identifier found in the parameter file and the one in the disc identifier file shall be equal after the same normalisation. A mismatch is `RF-PSP-004`; the title identifier is not produced from either one alone. This follows the plan ("the disc identifier file is a cross-check"). Which one wins when only one is present is not decided: the plan says the identifier comes from the parameter file, so a missing disc identifier file is `RF-PSP-004` until the maintainer says otherwise (question Q-4).

### 6.5 Text rules (D)

Applies to every string taken from the disc.

- Decoded strictly. The encoding of each field is `BLOCKED` with the layouts (B-3, B-4); a byte sequence that is not valid in the specified encoding is `RF-PSP-004`. No lossy replacement.
- Length cap: identifier at most 32 bytes, title at most 128 characters (`max_title_chars`). Longer values are `RF-PSP-004`, not truncated.
- Rejected: control characters, line breaks, bidirectional controls, NUL, `/`, `\`, `:` in the identifier. The title may not contain control or bidirectional characters either.
- The identifier shape (the pattern behind `TitleId`) is defined with B-4. Until then the only bounds are: printable ASCII, 4 to 32 bytes, no separator. These bounds are safety rules, not claims about real identifiers.
- The title is display text. It is never used as a path, a key, a file name or a command-line argument. The library's user-editable title (SDD-000 section 11.7) keeps working as before.

### 6.6 Region (BLOCKED, B-8)

No region table is written. `region` is `unknown` until a permitted source supplies the mapping. A region table is data, not per-game logic, and gets its own review as in SDD-010 section 5.5.

### 6.7 Identity record (D, depends on EPIC-031)

The record is the `identity.json` of SDD-000 section 11.3 after EPIC-031 `TASK-616`, with the values of this console:

| Field | Value for this console |
| --- | --- |
| `console` | `psp` (proposed `ConsoleId` value; EPIC-031 `TASK-610` owns the field) |
| title identifier | The `TitleId` pair of EPIC-031; the console-specific part from section 6 |
| `region` | `unknown` until B-8 |
| `title` | The strictly decoded title, or null |
| `image.format` | `iso`, `chd`, `cso` or `zso` (the container's own name); the package container's name is added with B-1 |
| `module_state` | `encrypted`, `decrypted`, `zero-filled` or `unrecognised`, filled by core (section 7) |

The record holds no file listing, no hash of the module, no key tag value beyond what section 9.8 allows, and no host path (SDD-000 section 11.2 and ADR-0004).

## 7. Module header and states

### 7.1 States (D)

| State | Meaning | Action |
| --- | --- | --- |
| `decrypted` | The bytes already are a plain module | Used as is, no key needed (ADR-0016 section 3 rule 3) |
| `encrypted` | The header names a tag and the scheme applies | Decrypt with the key for that tag |
| `zero-filled` | Every byte of the file is zero | `RF-PSP-007`. The project cites a claim that the plain boot file on a retail disc is zero-filled (class C, ADR-0016 context, from the documentation of a third-party toolkit that was not re-read); the real boot module is then another file (B-2) |
| `unrecognised` | None of the above | `RF-PSP-006` |

The classification is a pure function of the first bytes of the module and its length. It never reads past the declared sizes, never allocates from a declared size without checking it against `max_module_bytes`, and never looks at the key file.

### 7.2 Own rules (D)

```rust
// pseudocode, planned: ordering and bounds are this design's own; the recognisers are BLOCKED (B-5)
fn classify_module(bytes: &[u8]) -> ModuleState {
    if bytes.is_empty() || bytes.len() > MAX_MODULE_BYTES   -> Unrecognised (limit error raised by the caller)
    if every byte of bytes == 0                             -> ZeroFilled     // own definition, needs no source
    if header_says_plain(bytes)                             -> Decrypted      // BLOCKED: B-5
    if header_says_protected(bytes)                         -> Encrypted      // BLOCKED: B-5
    else                                                    -> Unrecognised
}
```

The zero-filled test streams over the slice and stops at the first non-zero byte. The two header recognisers and the fields they read (tag, decrypted size, mode) are `BLOCKED`. No header layout is written in this document.

### 7.3 Header fields the design needs (B-5)

Whatever the layout is, the parser shall expose exactly: the **tag** (an opaque value used only to look up a key; public metadata), the **declared decrypted size**, and the **mode**. Each is checked against `max_module_bytes` and against the real length before use; an inconsistent header is `RF-PSP-006`. The width of the tag is unknown (assumption A-3: a hexadecimal text of at most 16 digits is enough to store it; the key file parser caps tag text at 16 digits).

## 8. Decryption and integrity

### 8.1 Public contract (D, names from EPIC-035 section 7)

```rust
// pseudocode, planned: names and responsibilities only
pub fn decrypt_module(
    module: &[u8],
    keys: &dyn KeyProvider,
    limits: &ModuleLimits,
) -> Result<DecryptedModule, CryptoError>;

pub trait KeyProvider {
    fn has_key(&self, tag: ModuleTag) -> bool;
    fn key_for(&self, tag: ModuleTag) -> Result<SecretKeyRef<'_>, KeyError>;
}
```

- `DecryptedModule` owns the bytes. Its `Debug` prints the length only; it is not `Serialize` and has no `Display`.
- `SecretKeyRef` borrows from the provider for the duration of the call. It has no `Debug` output of the bytes, no `Display`, no `Serialize`, no `Clone`, no `PartialEq`, no `Hash` and no accessor that returns an owned copy outside the crate.
- `CryptoError` and `KeyError` carry the code, the tag and counts. They never carry key bytes, plaintext bytes or ciphertext bytes (section 9.6).
- The function is pure: no file, network, clock or log access.

### 8.2 Order of operations (D)

```rust
// pseudocode, planned: the order is the design's rule; the steps themselves are BLOCKED (B-6)
fn decrypt_module(module, keys, limits) {
    require module.len() <= limits.max_module_bytes;               // RF-PSP-003
    match classify_module(module) {
        Decrypted    => return Ok(copy_bounded(module)),            // no key is asked for
        ZeroFilled   => return Err(RF-PSP-007),
        Unrecognised => return Err(RF-PSP-006),
        Encrypted    => {}
    }
    let header = parse_header(module)?;                              // RF-PSP-006, sizes checked
    let key = keys.key_for(header.tag)?;                             // RF-KEY-004 when missing
    let mut out = allocate_exactly(header.decrypted_size, limits);   // never more than max_module_bytes
    run the scheme's steps into `out`;                               // BLOCKED
    verify every integrity code of the scheme over the result;       // BLOCKED
    if any check fails { wipe(out); return Err(RF-PSP-008) }         // no partial output, no hint which step failed beyond a stage name
    Ok(DecryptedModule(out))
}
```

Rules:

1. Every integrity check passes before data leaves the function. There is no "best effort" output.
2. The failure of a check is `RF-PSP-008` ("wrong key or damaged module"); the two causes are not told apart, because telling them apart would be an oracle on the key. The detail names the tag and the stage, never bytes.
3. Comparison of authentication codes uses the constant-time comparison of the approved MAC crate (`verify`), not `==`.
4. The output size is fixed by the validated header and never grows past `max_module_bytes`. If the scheme contains a decompression step (unknown, B-6), an output cap and a ratio cap apply in addition (section 12, `max_module_expansion_ratio`).
5. Memory use is bounded by the input plus the output plus a constant.
6. Nothing is logged by this crate. Callers log the outcome code only.

### 8.3 What is blocked (B-6)

The cipher steps, the order of the integrity codes, the key sizes and the use of the tag. No algorithm name is written here because no permitted source names one. The plan says that the cipher steps have "published test vectors of the standard algorithms"; which standard algorithms is the content of B-6 and of the dependency request. `TASK-718` waits for it.

## 9. Key file and key provider

### 9.1 Location and ownership (D)

- One file, `psp-keys.toml`, directly inside the data directory (resolved by `reforgeon_core::data_dir::resolve`, SDD-040 section 4.1). There is no flag, environment variable or setting that points to another path, and none that carries key text. Tests choose the location with `--data-dir`.
- The file is created by the user. The launcher and the command line never create, download, edit, rename, copy or delete it, and never open it for writing.
- It is excluded from diagnostic bundles, reports, exports and the release content check by name.

### 9.2 Format (D, plan section 6 item 6)

TOML, UTF-8, with `schema_version`. The placeholders below are not values.

```toml
schema_version = 1

[[key]]
tag = "<hexadecimal tag>"
key = "<hexadecimal key bytes>"
```

Rules:

| Rule | Value |
| --- | --- |
| File size | At most `max_key_file_bytes` (64 KiB), checked on the open handle before reading |
| Entries | At most `max_key_entries` (256) |
| `schema_version` | Must be 1. A newer value is `RF-LIB-003` (SDD-000 section 10.2 rule 2); a missing or lower value is `RF-KEY-003` |
| Unknown fields | Rejected at every level (`RF-KEY-003`) |
| `tag` | 1 to 16 hexadecimal digits, upper or lower case, no prefix, no spaces (A-3). Duplicate tags are `RF-KEY-003` |
| `key` | Hexadecimal text, upper or lower case, no prefix, no spaces. The decoded length shall be one of the lengths the scheme allows for that tag (`BLOCKED`, B-6). Until B-6 is answered the table is empty and every entry is refused with `RF-KEY-003` (no silent acceptance) |
| Everything else | Comments and whitespace as TOML allows. Nothing is evaluated, included or downloaded from the file |

### 9.3 Reading and permissions (D)

1. Look at the path without following links; a link, a reparse point or a file that is not regular is `RF-KEY-002`. Open it, and confirm on the handle that it is the file that was looked at (device and inode on Unix), as `read_regular_capped` does for stored JSON (SDD-040 section 4.2). A change between the two looks is tried again at most four times, then `RF-IO-001`.
2. Check the size on the handle against `max_key_file_bytes` before reading; larger is `RF-KEY-002`. This also refuses any firmware, BIOS or archive that a user points at the key path by mistake: they are megabytes.
3. Unix: the file shall be owned by the current user and shall not be writable by group or others, else `RF-KEY-002`. If it is readable by group or others the read continues and the warning `RF-KEY-W01` is recorded (the user's own key is not our secret; a writable file is a tampering risk). Whether to refuse a group-readable file is question Q-7.
4. Windows: access control lists are not inspected (no safe API without a new dependency or `unsafe`). The checks are the link, reparse point and regular-file screening, confinement to the data directory (`RF-IO-004`), and the user-private default location of the data directory (SDD-040 section 4.1). A user-chosen `--data-dir` outside a private location is the user's decision. This is a stated residual.
5. A missing file is `RF-KEY-001`; it is not an error for a disc whose module is already decrypted.
6. The file is parsed into owned values and the raw buffer is overwritten before it is dropped (best effort, section 9.5). Parse failures never echo the file text: the detail is the line number and the rule that failed.

### 9.4 `KeyProvider` in core (D)

`reforgeon-core::keys` implements `KeyProvider` over the parsed file (`KeyStore`). It loads on demand, at the start of a decryption or a `keys status`, never at start-up, and drops the store when the job ends. The store is not shared across jobs, not cached on disk and not held by the library, the settings or the scheduler.

### 9.5 Memory handling (D)

- Key bytes live in a `SecretKey` type with the properties of section 8.1 (no formatting, no copy, no comparison with `==`) and are overwritten on drop.
- The crates forbid `unsafe` ([ADR-0006](../adrs/0006-unsafe-policy.md)). A guaranteed wipe (one that the optimiser cannot remove) needs the `zeroize` crate or a different technique; this is raised in the dependency request as an optional item. Without it the overwrite is best effort, and no test can prove it. This is a stated residual.
- Intermediate text (the hexadecimal strings produced by the TOML parser) is decoded at once into the secret type and the string is overwritten. Copies made inside the parser are not controlled (residual).
- A `DecryptedModule` is game data, not a key. It is written once to the build's private directory (section 9.7) and the in-memory copy is dropped as soon as the write is done.
- Nothing is swapped, locked or pinned in memory (no `unsafe`, no platform call). Swap files, hibernation and crash dumps are outside the design (residual).

### 9.6 What never carries a key (D, enforced by `TASK-722`)

A key, a part of a key, a hash of a key, plaintext module bytes and ciphertext bytes never reach:

| Surface | How it is enforced by construction | How a test checks it |
| --- | --- | --- |
| Log lines (`logs/`, stderr) | Secret types have no formatting; the crates do not log; callers log codes | The leak test runs a full flow with `REFORGEON_LOG=trace` and scans every log file and captured stderr |
| Errors (`Display`, `Debug`, `source` chains) | Error variants hold codes, tags, lengths and line numbers only | The leak test forces every `RF-KEY-*` and `RF-PSP-*` error and scans the formatted text |
| Events (`job.*`) | `job.started` carries sanitised `args` (SDD-000 section 7.2); `job.failed.detail` is built from the error's allow-listed fields | The test scans the JSON Lines stream of `--json` runs |
| Reports and `identity.json` / `analysis.json` | Records are built from allow-lists of fields | The test scans the files after a flow that decrypts |
| Diagnostic bundles | The bundle builder lists files by allow-list; `psp-keys.toml` and `builds/` are not on it | The test builds a bundle in a data directory that holds a key file and a decrypted module and scans it |
| Cache and temporary files | Keys are never written; `cache/` holds no module; temporary files of the module use the private build directory only | The test lists every file under the data directory after a flow and scans for the generated key and module bytes |
| Command lines of child processes | No option takes key text; the engine gets a path to the module, never bytes | The test captures the argument vector and environment of the fake engine |
| Panic messages | No panics on external data; `Debug` of secrets is redacted | The test panics on purpose inside a keyed call (test builds only) and scans the output |

The scan looks for the generated canary key in every form a program can print it: raw bytes, lower and upper case hexadecimal, base64, with separators removed, and any run of at least 8 consecutive key bytes in any of those forms. The same scan runs over the generated plaintext module.

### 9.7 The decrypted module on disk (D, `TASK-720`)

- Path: `builds/<TitleId>/<BuildId>/work/`, the build's private directory (SDD-000 section 11.2). Never `cache/`, never `games/`.
- Created with exclusive creation and, on Unix, mode `0600` set at creation (not afterwards), through the standard library's `OpenOptionsExt::mode`. On Windows it inherits the user-private directory (residual as in 9.3).
- Written to a temporary name in the same directory, flushed and renamed, so no reader sees a partial module. If an integrity check fails nothing is written.
- Deleted with the build; a failed build removes it too. `library remove` and the build cleanup use explicit path lists (SDD-040 section 12). Excluded from diagnostic bundles and from every report.
- Its absolute path is not logged (SDD-000 section 7.2 rule on messages).

### 9.8 `keys status [<TitleId>]` (D, `TASK-721`)

Planned row for SDD-000 section 6.2. The argument is the console-qualified title identifier of EPIC-031 (the plan writes `GameId`, contradiction C-5).

Without an argument it reports the file; with one it reports, for the tags that the title's boot module needs, `present` or `missing`.

```json
{
  "schema_version": 1,
  "file": { "state": "present", "entries": 2, "code": null },
  "title": "<TitleId>",
  "module_state": "encrypted",
  "tags": [ { "tag": "<hex>", "state": "present" } ]
}
```

- `file.state` is `missing`, `present`, `refused` (with `RF-KEY-002`) or `invalid` (with `RF-KEY-003`). `entries` is a count.
- `present` means "the file holds an entry for this tag". It does not say that the key is correct; only a decryption's integrity checks can say that (question Q-8 asks whether a later verified state is wanted).
- The command prints tags (public metadata read from the module header) and states. It never prints a key byte, a key length, an offset into the file or the file's absolute path.
- Exit code 0 when the report was produced, whatever the states; a usage or I/O failure uses the usual codes.
- A missing key during `build` is `RF-KEY-004` with the launcher's plain-language notice: what the file must contain and where it goes. The notice never links to a place to get a key (ADR-0016 section 3 rule 2).

### 9.9 Tests use synthetic keys (D)

The test code creates the key itself, from a seeded generator written in the test support module (no dependency), at run time. The key never appears in a source file or a fixture file. The synthetic module is encrypted in the test with the same scheme (this needs B-6). A marker type, `SyntheticKey`, is the only way to build a key in test code, so a review can find every key in the tree by that name. A key in a fixture, a prompt or a commit is a release blocker (`.agents/rules/game-data.md`).

## 10. Errors and exit codes

New areas `KEY` and `PSP` and the rows below are the proposals of the companion SDD-000 additions. Numbers are the next free in each new area; EPIC-031's disc codes are not touched.

| Code | Meaning | Exit |
| --- | --- | --- |
| `RF-KEY-001` | The key file `psp-keys.toml` is missing | 13 |
| `RF-KEY-002` | The key file was refused: a link or special file, over the size cap, owned by another user or writable by others (Unix) | 30 |
| `RF-KEY-003` | The key file is malformed: not TOML, missing or low `schema_version`, unknown field, bad hexadecimal, a key length the scheme does not allow, a duplicate tag, too many entries | 13 |
| `RF-KEY-004` | The file holds no key for the tag that the module needs | 13 |
| `RF-PSP-001` | Unsupported variant of a container (a version, block size or shift outside the supported set, or a protected package) | 11 |
| `RF-PSP-002` | A container is malformed (short header, index out of order or out of the file, a block that fails to decode or decodes to the wrong size, an entry outside the container) | 10 |
| `RF-PSP-003` | A `PspLimits` bound was exceeded (any size, count, offset span, depth, text length or module size of section 12) | 10 |
| `RF-PSP-004` | The identity files are missing, malformed, not strictly decodable, or disagree | 12 |
| `RF-PSP-005` | The input is firmware, BIOS or other system software and is refused | 11 |
| `RF-PSP-006` | The boot module header is not recognised, or is inconsistent with the module's length | 10 |
| `RF-PSP-007` | The boot module is zero-filled | 10 |
| `RF-PSP-008` | An integrity check failed: wrong key or damaged module | 13 |

Warning code (SDD-000 section 8.3): `RF-KEY-W01`, the key file is readable by group or others.

Exit code 13 is new: "A key file is missing or invalid, or no key fits" (a contract change; question Q-3). `RF-KEY-002` uses 30 because it is a file-validation failure like `RF-IO-007`. Exit codes 10, 11 and 12 keep their meanings; the current text of code 12 ("Not a PS2 disc") is EPIC-031's to generalise. When several errors apply, the first one that stopped the job decides the exit code (SDD-000 section 6.3).

Rules:

1. Messages never contain key bytes, plaintext, host paths other than the `image_path` the user typed, or file contents. `detail` may carry the tag, a length, a line number and a stage name.
2. `RF-PSP-008` does not tell a wrong key from a damaged module (section 8.2 rule 2).
3. Cancellation is not an error (SDD-000 section 8.2 rule 4).

## 11. Refused inputs

Refusal is by **allow-list**: only the shapes of section 5 are accepted, so anything else, including a firmware package, a BIOS dump or an archive, is refused without the program having to recognise it.

| Input | Result |
| --- | --- |
| Not a recognised container and not a plain volume | `RF-DISC-002` (the existing unsupported-format code) |
| A recognised container whose volume lacks the identity files | The registry's "not recognised" (EPIC-031) |
| Firmware, BIOS or system software that is recognised as such | `RF-PSP-005`. How such a file looks is `BLOCKED` (B-7); until then this code is raised only where the container source (once approved) marks the content as system software |
| A package container variant that carries its own protection | `RF-PSP-001` (never opened) |
| Raw sector dumps, archives (zip, 7z, rar), images that declare a parent | `RF-DISC-002`, as SDD-010 section 5.1 and 5.2 |
| CSO version 2 (experimental) and any other unsupported version | `RF-PSP-001` |
| A path to the key file, a TOML file or any text file given as an image | `RF-DISC-002`; the message never echoes content |
| A link, device, pipe or directory in place of the image | `RF-DISC-001` as today (the existing open rules) |
| An image over any limit | `RF-PSP-003` |
| A file larger than `max_key_file_bytes` at the key path | `RF-KEY-002` |

The decrypt path never accepts a module "supplied beside the disc" (ADR-0016 section 3 rule 3, second half): the plan has no task, command or location for it (question Q-9). Nothing is designed for it here.

## 12. Limits

Every value is initial, to be tuned, and has a test at the limit (passes) and one above (fails with the code shown). Values are decisions (D); none comes from a source. `DiscLimits` of SDD-010 also applies and the stricter bound wins.

| Name | Value | Bounds | Code |
| --- | --- | --- | --- |
| `max_container_bytes` | 8 GiB | Size of a compressed image or package file | `RF-PSP-003` |
| `max_logical_bytes` | 4 GiB | `uncompressed_size` of a compressed image | `RF-PSP-003` |
| `max_block_bytes` | 256 KiB | `block_size`; also the largest decode buffer | `RF-PSP-001` |
| `max_index_shift` | 8 | `index_shift` | `RF-PSP-001` |
| `max_index_entries` | 2,097,153 | Entries (4 GiB at 2048-byte blocks, plus one) | `RF-PSP-003` |
| `max_index_bytes` | 8 MiB | Bytes of the index read into memory | `RF-PSP-003` |
| `max_block_slack` | 64 bytes | Stored length over `block_size + (1 << index_shift)` | `RF-PSP-002` |
| `block_cache_bytes` | 16 MiB | Decoded-block cache | n/a |
| `max_decoded_per_read` | one block | Output of one decode call; equals `expected_out` | `RF-PSP-002` |
| `max_package_entries` | 64 | Inner entries of a package container (B-1) | `RF-PSP-003` |
| `max_package_entry_bytes` | 64 MiB | Bytes read from one inner entry | `RF-PSP-003` |
| `max_lookup_depth` | 4 | Path components looked up on the volume | `RF-PSP-003` |
| `max_param_bytes` | 64 KiB | Parameter file | `RF-PSP-003` |
| `max_param_entries` | 256 | Entries of the parameter file | `RF-PSP-003` |
| `max_disc_id_bytes` | 4 KiB | Disc identifier file | `RF-PSP-003` |
| `max_identifier_bytes` | 32 | Identifier text | `RF-PSP-004` |
| `max_title_chars` | 128 | Title text | `RF-PSP-004` |
| `max_module_bytes` | 64 MiB | Module input and declared decrypted size | `RF-PSP-003` |
| `max_module_expansion_ratio` | 32 (only if B-6 shows a decompression step) | Output over input | `RF-PSP-003` |
| `max_key_file_bytes` | 64 KiB | Key file | `RF-KEY-002` |
| `max_key_entries` | 256 | `[[key]]` tables | `RF-KEY-003` |
| `max_tag_digits` | 16 | Hexadecimal digits of a tag (A-3) | `RF-KEY-003` |
| Time | Cooperative cancellation between blocks, between files and before each decryption; no wall-clock budget is invented | | none |

Ratio and depth: a compressed block's output is always exactly `expected_out`, so the ratio of any one block is bounded by `block_size` over the smallest stored length, and total output by `max_logical_bytes`. The only decompression bound that depends on a source is the module expansion ratio, which exists only if B-6 shows such a step. The volume's directory depth is SDD-010's `max_dir_depth`.

`PspLimits::clamped()` lowers any caller-supplied value to a hard ceiling before use, as `DiscLimits::clamped()` does (SDD-010 section 7, TD-017).

## 13. Layers and crates

| Crate | Change | Depends on | `unsafe` |
| --- | --- | --- | --- |
| `reforgeon-disc` | New `psp` module (identity, `Console` implementation) and container modules (`cso`, `zso`, package) | No workspace crate; the approved decoder crates (B-10) | `forbid` (ADR-0006) |
| `reforgeon-psp-crypto` (new, created by `TASK-717`) | `header` (state classifier), `decrypt_module`, `KeyProvider`, secret types, `CryptoError` | No workspace crate; the crates approved by `TASK-711` | `forbid`; dependencies may contain `unsafe` (ADR-0006 rule 2) |
| `reforgeon-core` | `keys.rs` (reader and `KeyStore`), the boot-module accessor, registration, `key_leak` tests | `reforgeon-disc`, `reforgeon-psp-crypto` | `forbid` |
| `reforgeon-cli` | `keys status` | `reforgeon-core` only | `forbid` |
| `reforgeon-app` | Missing-key notice | `reforgeon-core` only | `forbid` (Slint exception as today) |

The root `Cargo.toml` uses `members = ["crates/*"]`, so the new crate is picked up without editing it. A new crate is created only by the task that needs it (YAGNI): `TASK-717`.

## 14. Threats

| Id | Threat | Mitigation | Test |
| --- | --- | --- | --- |
| T-1 | Hostile index: huge entry count, offsets out of order or past the end, overlapping blocks | Section 5.2.3: count and byte caps before allocation; monotonic and in-file checks; checked arithmetic | `cso`, `zso`, property test |
| T-2 | Decompression bomb | Output is exactly one block per call; total bounded by the logical size; cache bounded | `cso`, `zso` limit tests |
| T-3 | Hostile package offsets and names | Checked `offset + length`; names are data; entry and byte caps | `pbp` (B-1) |
| T-4 | Hostile text (control, bidirectional, overlong, invalid encoding) | Section 6.5 strict decoding, caps, no truncation | `psp_identity` |
| T-5 | Key file replaced by a link or swapped between check and open | Handle-based checks and bounded retry (section 9.3) | `key_file` |
| T-6 | Key or plaintext leaks through a log, error, event, report, bundle, cache, command line or panic | Section 9.6 | `key_leak` |
| T-7 | Tampered or group-writable key file | Owner and write-bit checks on Unix; residual on Windows | `key_file` |
| T-8 | A wrong key produces garbage that is treated as a module | Integrity checks before output; one error for both causes | `round_trip` |
| T-9 | A timing channel on the key or on the code comparison | Tags are public; the code comparison is constant time through the approved MAC crate | review; not measured |
| T-10 | Oversized or inconsistent module header | Section 7.3 checks against `max_module_bytes` and the real length | `header` |
| T-11 | The decrypted module outlives the build, or is readable by others | Section 9.7 | `psp_boot_module` |
| T-12 | The user supplies firmware or a BIOS dump | Default-deny (section 11) | `psp_refuse` |
| T-13 | Supply chain: a cipher or decoder crate is malicious or vulnerable | Pinned exact versions, `Cargo.lock`, `cargo-deny` licence and advisory checks, review in the dependency request | CI |
| T-14 | Key-shaped text lands in the repository | `TASK-722`; the mechanism is question Q-2 | `key_leak`, release content check |
| T-15 | An agent context receives decrypted content | ADR-0004: tools print metadata only; no command prints module bytes; `TASK-725` records metadata only | review |
| T-16 | Swap, hibernation, crash dumps and memory forensics | Not covered (no `unsafe`, no platform calls); stated as residual | none |

## 15. Privacy

- No network access is used or added. Nothing in this design is sent anywhere.
- No telemetry. The tag of a module is public metadata and may appear in `keys status`; the key never does.
- Diagnostic bundles, reports and exports hold metadata only (ADR-0004; SDD-000 sections 5 and 11.2). The key file and the decrypted module are excluded by construction.
- A user's key file is the user's data. The project cannot provide one, does not say where to get one and never links to one. The user documentation of `TASK-726` says what the file is, that the project cannot supply it and where it goes, and contains no link to key material.
- The title text and identifier are short strings and are metadata. No disc hash goes in public documents (`.agents/rules/documentation.md`).

## 16. Test plan

Every fixture is built in test code: images, containers, metadata files, keys and modules. No disc, BIOS, firmware, key or decrypted module enters the repository or CI. Test names follow the plan's commands.

| Area (command filter) | Cases |
| --- | --- |
| `cso`, `zso` (`TASK-712`, `TASK-713`) | A builder writes a header, an index and blocks (stored blocks, and compressed ones once an encoder is approved). Round trip of every sector. Each limit of section 12 at the limit and one above. Mutations: bad magic, version 2, ZSO header size, block size 1000 and 3000 and 4 MiB, shift 9, size zero, entry count that does not match, index out of order, offset past the end, last entry beyond the file, a block that decodes short or long, trailing bytes in a block, a file shorter than its index, a stored block shorter than the block size. Index read by reading only the blocks needed (counting reads). |
| `pbp` (`TASK-714`) | `BLOCKED` (B-1). The bounded-offset rules are tested against a layout-neutral synthetic container as soon as a layout exists. |
| `psp_containers_prop` (`TASK-715`) | Property tests (`proptest`) over arbitrary bytes and over mutated valid images for the readers: never panic, memory bounded by the limits, errors carry a code. |
| `psp_identity` (`TASK-716`) | `BLOCKED` for layouts. Strict-text rules, caps and the cross-check are tested on synthetic inputs once layouts exist. |
| `header` (`TASK-717`) | Zero-filled, empty, oversize and truncated inputs now; encrypted and decrypted markers after B-5. |
| `round_trip` (`TASK-718`) | `BLOCKED` (B-6): generated key and module, same scheme both ways; a wrong key is `RF-PSP-008`; every integrity code flipped one at a time gives `RF-PSP-008`; truncation gives `RF-PSP-006` or `RF-PSP-008`, never a panic; known-answer tests for the standard primitives use the published vectors of their standard, never console keys. |
| `key_file` (`TASK-719`) | Valid file loads; missing is `RF-KEY-001`; link, directory, over-size file are `RF-KEY-002`; unknown field at every level, newer and lower `schema_version`, bad hexadecimal, duplicate tag, too many entries, key of a wrong length are refused; Unix owner and mode cases; error texts contain no file content; a changing file reports `RF-IO-001`. |
| `psp_boot_module` (`TASK-720`) | The module is written with mode `0600` on Unix, atomically, only after the integrity checks pass, and deleted with the build; a missing key gives `RF-KEY-004` and writes nothing. |
| keys status (`TASK-721`) | Output lists tags as present or missing for a synthetic title; never prints key bytes, lengths or absolute paths; JSON shape; launcher notice text has no link. |
| `key_leak` (`TASK-722`) | Section 9.6 matrix with the generated canary key and module. |
| `psp_library` (`TASK-723`) | A synthetic disc is identified, added, scanned and listed with its console. Depends on EPIC-031. |
| `psp_refuse` (`TASK-724`) | Section 11 rows: raw dump, archive, parent image, CSO version 2, key file as image, oversized image, link. |

Fuzzing: coverage-guided fuzzing is a separate tool decision (SDD-010 section 8); property tests are the plan's deliverable. Fixture builders are exposed to other crates' tests through the same `test-support` feature mechanism as SDD-010 section 10.

## 17. Trace

| Requirement or acceptance item | Sections | Tasks | Verification | Open items |
| --- | --- | --- | --- | --- |
| Design document and shared definitions | all, companion additions | `TASK-710` | markdownlint | Review by security and compiler specialists; B-1 to B-10 |
| Dependency request | companion request | `TASK-711` | maintainer approval recorded | Algorithm unnamed (B-6); decoders (B-10) |
| Compressed image, first format | 5.2 | `TASK-712` | `cargo test -p reforgeon-disc cso` | B-10 |
| Compressed image, second format | 5.2 | `TASK-713` | `cargo test -p reforgeon-disc zso` | B-9, B-10 |
| Package container | 5.3 | `TASK-714` | `cargo test -p reforgeon-disc pbp` | B-1 |
| Property tests for the readers | 12, 16 | `TASK-715` | `cargo test -p reforgeon-disc psp_containers_prop` | B-1 for the third reader |
| Identification and `Console` | 6 | `TASK-716` | `cargo test -p reforgeon-disc psp_identity` | B-2, B-3, B-4, B-8; EPIC-031 |
| Module header and states | 7 | `TASK-717` | `cargo test -p reforgeon-psp-crypto header` | B-5 |
| Decryption with integrity checks | 8 | `TASK-718` | `cargo test -p reforgeon-psp-crypto round_trip` | B-6, `TASK-711` |
| Key file and `KeyProvider` | 9.1 to 9.5 | `TASK-719` | `cargo test -p reforgeon-core key_file` | B-6 for key lengths |
| Core accessor, private directory | 9.7 | `TASK-720` | `cargo test -p reforgeon-core psp_boot_module` | B-2, B-5, B-6 |
| `keys status`, launcher notice | 9.8 | `TASK-721` | their test suites | B-5 for tag listing; C-5 |
| Leak tests, no key in the tree | 9.6, 14 | `TASK-722` | `cargo test -p reforgeon-core key_leak` and the release content check | Q-2 (C-1) |
| Console registration and library | 6.7 | `TASK-723` | `cargo test --workspace psp_library` | EPIC-031 delivery 1 |
| Firmware and unsupported inputs refused | 11 | `TASK-724` | `cargo test -p reforgeon-disc psp_refuse` | B-7 for recognition |
| The maintainer's own discs (manual) | none | `TASK-725` | not done by an agent | Manual |
| User documentation | 15 | `TASK-726` | markdownlint | No link to key material |
| AC-4 no `unsafe` in new code | 13 | all | workspace `unsafe` scan | none |
| AC-5 no key in the tree, logs or bundles | 9.6 | `TASK-722` | as above | Q-2 |

## 18. Contradictions in the plan, and questions

Reported, not resolved.

### 18.1 Contradictions and gaps

| Id | Finding | Where |
| --- | --- | --- |
| C-1 | EPIC-035 section 6 item 7 asks for a test that fails if "any byte sequence from a list of known published keys appears in the repository". That list is itself key material kept in the repository, which ADR-0016 section 3 rule 4, `game-data.md` and AC-5 forbid. Two ways to satisfy the intent without the list are in Q-2; this draft chooses neither | Plan 6.7; ADR-0016; `game-data.md` |
| C-2 | EPIC-035 section 4 maps the formats to `TASK-711` to `TASK-715`, but `TASK-711` is the dependency request and the format tasks are `TASK-712` to `TASK-716` | Plan 4 and 8 |
| C-3 | Plan section 6 item 1 and ADR-0016 name an MIT toolkit's documentation as the reference for the scheme; the briefing for this draft forbids reading decryption tools. The only recorded source for B-5 and B-6 is therefore not available without a decision (Q-1) | Plan 6; ADR-0016 section 2 |
| C-4 | EPIC-031 section 5.3 says the shared definitions are edited only by the first task of each delivery, and EPIC-035 `TASK-710` also edits `SDD-000` | EPIC-031 5.3; EPIC-035 8 |
| C-5 | `keys status [<GameId>]`: `GameId` is the PlayStation 2 serial form in SDD-000 section 2.1, and EPIC-031 introduces `TitleId` | Plan 7; SDD-000 2.1 |
| C-6 | Plan section 12 relies on "the existing path screening" for key-file permissions on Windows, and section 10 and `TASK-720` ask for restrictive permissions on the decrypted module there. No mechanism for access control lists is planned | Plan 10, 12 |
| C-7 | SDD-010 section 3 says the disc crate depends on no workspace crate, while the plan puts the module header parser in `reforgeon-psp-crypto` and lists state detection under identification. This draft keeps the dependency out of the disc crate (core classifies) | Plan 5.1, 8; SDD-010 3 |
| C-8 | `TASK-711` covers cipher and integrity-code crates only. `TASK-712` and `TASK-713` need raw deflate and LZ4 decoders, which no rule approves | Plan 8; `dependencies.md` |
| C-9 | The package container "wraps downloadable and game-sharing content" (plan 5.1). Some such content may be protected; ADR-0015 rule 3 excludes titles that cannot be read without defeating active protection. Recognising and refusing protected variants needs the B-1 source | Plan 5.1; ADR-0015 |
| C-10 | ADR-0016 section 3 rule 3 accepts "a decrypted executable supplied beside the disc"; no task, command, location or flag exists for it | ADR-0016; Plan 8 |
| C-11 | SDD-000 section 6.3 defines exit code 12 as "Not a PS2 disc" and code 10 for malformed boot executables; a second console needs these generalised, which is EPIC-031's change | SDD-000 6.3 |

### 18.2 Questions for the maintainer

| Id | Question | Recommendation |
| --- | --- | --- |
| Q-1 | May documentation alone (not source code) of the MIT toolkit named in ADR-0016 be read for B-5 and B-6, behind a guard that stops at the first key-shaped text and records only its address? Or is a different permitted public documentation to be named? | Allow a documentation-only read by one named reviewer, under the guard, with the source id, address and date recorded. Without it `TASK-717` and `TASK-718` stay blocked |
| Q-2 | How is "no published key in the tree" checked without storing a list of keys? (a) A shape scanner for key-sized hexadecimal and base64 runs in code, fixtures, docs and release content, with a short allow-list for non-key values; (b) generated-canary scans only, plus the file-name exclusion of the key file; (c) the plan's list, accepted as an exception by the maintainer | (a) plus (b). (c) contradicts the repository's own rule |
| Q-3 | Add exit code 13 ("key file missing or invalid, or no key fits")? | Yes: the launcher and scripts need to tell this from an image error |
| Q-4 | If the disc identifier file is missing but the parameter file is valid, is that `RF-PSP-004` or an accepted identification with a warning? | `RF-PSP-004` until real discs show otherwise (`TASK-725`) |
| Q-5 | Are protected package variants refused outright? | Yes, as `RF-PSP-001`, never opened |
| Q-6 | Core classifies the module state from the bytes that `Console::read_boot_executable` returns, so the disc crate does not depend on the crypto crate. Is that the intended layering? | Yes. It keeps SDD-010 section 3 true |
| Q-7 | On Unix, refuse or warn on a key file that is readable by group or others? | Warn (`RF-KEY-W01`) and refuse only writable-by-others or foreign-owned files |
| Q-8 | Should `keys status <title>` offer a verified state through a trial decryption? | Not in this epic; a flag needs a row in SDD-000 section 6.2 first |
| Q-9 | Where does a decrypted executable "supplied beside the disc" go, and how is it passed? | A separate task after the first delivery; not designed here |
| Q-10 | May `ConsoleId` for this console be `psp`, and may `reforgeon-psp-crypto` depend on nothing else in the workspace? | Yes to both |

## 19. Not verified

- No permitted source was found for B-1 to B-8; none of those layouts or algorithms was checked against a real file or a real disc.
- The statements of S1 to S3 are the maintainers' own documentation of formats that have no formal standard (class C, confidence medium). The versions of the programs that write real files were not checked.
- A-1 (the volume is ISO 9660), A-2 (an image may arrive as CHD) and A-3 (a tag fits 16 hexadecimal digits) are assumptions.
- All limit values are initial. No throughput, memory or time was measured.
- Nothing was built, run or fuzzed. No code exists for this document.
- The title text rules cannot be completed before B-3 and B-4.
