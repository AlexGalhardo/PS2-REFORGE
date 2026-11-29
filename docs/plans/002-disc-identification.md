# EPIC-002: Disc identification

## Summary

- Wave A, parallel with 003, 004, 005 and 007. Crate touched: `reforgeon-disc` only.
- Delivers the only code that opens a user's disc image: ISO and CHD reading, ISO 9660, `SYSTEM.CNF`, the `Identity` record (serial, region, version, boot executable), streaming SHA-256 and a bounded, cancellable export to a plain ISO.
- Every byte of an image is hostile: all sizes, counts, depths and offsets are bounded before use, nothing panics, nothing is written next to the source.
- Fifteen tasks (`TASK-010` to `TASK-024`), each one commit, tests with or before the code, synthetic fixtures built in test code only.
- Divergences between SDD-010, SDD-000 and the existing code are resolved in section 6; the error codes follow the SDD-000 registry.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-002` |
| Name | Disc identification |
| Phase | 1 First Native Execution |
| Milestone | M1a |
| Priority | P0 (critical path: `identify`, `library add`, private disc copy) |
| Size | L |
| Owner role | Senior, Rust systems (parsers, hostile input) |
| Status | `TODO` |
| Depends on | `EPIC-001` (done) |
| Crates touched | `crates/reforgeon-disc/` only |
| Branch | `epic/002-disc-identification` |
| Target release | `v0.1.0` |
| Wave | A |
| Task identifier block | `TASK-010` to `TASK-029` (`TASK-010` to `TASK-024` used) |

## 2. Objective

After this epic, `reforgeon-disc` can take a path, decide by content (never by extension) whether it is a plain ISO or a CHD, walk the ISO 9660 structure under hard limits, parse `SYSTEM.CNF`, return an `Identity` with a validated `GameId`, hash the file by streaming with progress and cancellation, and write the logical disc as a plain ISO to any `Write`. All of it is proven against synthetic images produced by test-support builders and against a catalogue of malformed images.

## 3. Value

Closes the C1 evidence path (disc identified) and supplies the two primitives that Wave B needs: `identify` for `reforgeon identify` and `library add`, and `export_iso` for the private, read-only disc copy that keeps the user's original away from the engine.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| `FR-IMPORT-001` | ISO and CHD accepted (CLI and library wiring in Wave B) | none | SDD-010 |
| `FR-IMPORT-002` | `GameId` and `disc_version` from `SYSTEM.CNF`, never from the file name | none | SDD-010 |
| `FR-IMPORT-003` | Read-only open, tests that the source is unchanged (the engine side is EPIC-004) | ADR-0002 | SDD-010 |
| `FR-IMPORT-004` | Stable codes `RF-DISC-001` to `RF-DISC-008` for unreadable, truncated, unsupported, non-PS2 images | none | SDD-010 |
| `FR-IMPORT-005` | Streaming SHA-256 with bounded memory and progress | none | SDD-010 |
| `FR-RECOMP-002` | Boot executable bytes readable under a size cap (consumed by EPIC-003 through core) | ADR-0002 | SDD-010 |
| `NFR-SEC-001`, `NFR-SEC-002` | No `unsafe`, no panics, bounded parsing, malformed-image tests | ADR-0006 | SDD-010 |
| `NFR-SEC-003` | Disc names are data; never joined to host paths | ADR-0006 | SDD-010 |

## 5. Scope and out of scope

### 5.1 In scope

- Image detection by magic bytes; plain ISO (2048-byte sectors); CHD without parent, DVD-style and CD-style, uncompressed and the codecs the pinned `chd` crate supports.
- ISO 9660: volume descriptor scan, primary volume descriptor, directory records, path lookup, bounded reads.
- `SYSTEM.CNF` parsing on bytes, with caps.
- `Identity`, `Region` table, `Media`, `Sha256Hex`.
- Streaming SHA-256 and `export_iso`.
- Test-support builders behind the Cargo feature `test-support`.

### 5.2 Out of scope

- Raw 2352-byte dumps, BIN/CUE, archives (reported as unsupported with `RF-DISC-002`), UDF and Joliet, file listings, any persistence.
- The hash cache keyed on size and modification time (EPIC-007), `identity.json` writing (EPIC-007), staging the private copy (core, Wave B), `identify` command wiring (Wave B).
- Coverage-guided fuzzing targets (the SDD asks for them; adopting a fuzzing tool needs the dependency review; property tests cover totality in this epic).

### 5.3 File scope

- May edit: everything under `crates/reforgeon-disc/` (sources, tests, `Cargo.toml`).
- Root `Cargo.toml` is never edited. `Cargo.lock` changes only through `cargo` when adding `sha2` and `chd` (dependencies) and `proptest` and `tempfile` (dev-dependencies) to `crates/reforgeon-disc/Cargo.toml`; list them in the hand-off.
- Not allowed: any other crate, including adding `features = ["test-support"]` to another crate's manifest (Wave B does that).

## 6. Design

Follow SDD-010 for structure, limits and algorithms. Where sources disagree, the following decisions bind this epic.

| Id | Divergence | Decision |
| --- | --- | --- |
| D-1 | Error codes: SDD-010 section 7 uses `RF-DISC-010`, `-011`, `-021` to `-024`, `-030`; SDD-000 section 8.1 registers `RF-DISC-001` to `-008` with other meanings | SDD-000 wins. Mapping in the table below. The orchestrator updates SDD-010 section 7 after integration |
| D-2 | Names: SDD-010 `DiscIdentity`, `hash`, `DiscLimits`, `Media::Unknown`, `Region::{Korea, Asia}`; SDD-000 `Identity`, `sha256`, `ReadLimits`, `Media::{Cd, Dvd}`, `Region::NtscK` | Types and methods use the SDD-000 names `Identity`, `sha256`, `Region::{NtscU, Pal, NtscJ, NtscK, Unknown}`, `Media::{Cd, Dvd}`; the limits struct is `DiscLimits` (SDD-010; SDD-000 `ReadLimits` is a pseudocode name). `Media` is `Dvd` when the logical size exceeds 360,000 sectors, else `Cd`; CHD container style does not override it |
| D-3 | `game_id` is `Option` in SDD-010 and mandatory in SDD-000 | Mandatory (`GameId`). A boot name without a valid serial is `RF-DISC-006` |
| D-4 | `GameId::parse` (SDD-000) versus the existing `GameId::new` and `GameId::from_serial` | Keep the existing API; do not rename. `serial_to_game_id` and `canonical_serial` are not added; `GameId::from_serial` is the canonical conversion |
| D-5 | `parse_system_cnf(&[u8])` (SDD-010) versus the existing `SystemCnf::parse(&str)` | Keep `SystemCnf::parse(&str)` and add the free function `parse_system_cnf(bytes: &[u8]) -> Result<SystemCnf, DiscError>` that enforces the caps and calls it |
| D-6 | The traits for cancellation and progress | `&AtomicBool` and `&mut dyn FnMut(u64, u64)` as in SDD-010; no `CancelToken` type |
| D-7 | Errors | Hand-written enum and `Display`, as the existing crates do; no `thiserror` in this epic. `DiscError::code()` returns `Option<&'static str>`; `None` only for `Cancelled`, which has no code (SDD-000 section 8.2 rule 4). The mapping from code to exit code lives in `reforgeon-core` (EPIC-007), not here |

Error code mapping (SDD-000 code, when it is raised):

| Code | Raised when |
| --- | --- |
| `RF-DISC-001` | The file cannot be opened or read; image changed while being read (size or modification time differ); any I/O error that is not a hash read |
| `RF-DISC-002` | Neither CHD magic nor `CD001` at sector 16; raw sector dump; archive; CHD with a parent, an unsupported version or an unsupported codec |
| `RF-DISC-003` | `CD001` found but no primary volume descriptor; `SYSTEM.CNF` missing; only `BOOT` without `BOOT2` (PlayStation 1 disc); boot executable not found in the root directory |
| `RF-DISC-004` | Both-endian mismatch, block size other than 2048, record overflowing its sector, directory cycle, extent beyond the end of the image, truncated image |
| `RF-DISC-005` | CHD decoding failed: corrupt hunk, checksum mismatch, impossible map |
| `RF-DISC-006` | `SYSTEM.CNF` found but the boot name yields no valid serial, or the name has wildcard or path characters |
| `RF-DISC-007` | Any `DiscLimits` bound exceeded (depth, entries, directory size, image size, hunk size, file read cap, `SYSTEM.CNF` size) |
| `RF-DISC-008` | A read error occurred while streaming the hash |

Layout planned inside the crate (one module per concern): `error.rs`, `limits.rs`, `source.rs` (sector sources), `iso9660.rs`, `chd.rs`, `image.rs` (`DiscImage`), `identity.rs`, `hash.rs`, `export.rs`, `test_support.rs` (feature-gated), existing `game_id.rs` and `system_cnf.rs`.

Dependencies (exact versions, recorded in `Cargo.lock`; verify the version is the latest stable on the day of the work and not a pre-release): `sha2` (observed stable `0.11.2`), `chd` (observed stable `0.4.0`); dev-only `proptest` (`1.12.0`), `tempfile` (`3.27.0`). Use `default-features = false` where the crate allows it. No other dependency.

## 7. Public contracts

Wave B (EPIC-007 wiring, EPIC-004 staging in core, EPIC-005 `identify`) relies on exactly these items, exported from `reforgeon_disc`:

```rust
// planned; crate reforgeon-disc
pub enum ImageFormat { Iso, Chd }
pub enum Region { NtscU, Pal, NtscJ, NtscK, Unknown }          // as_str(): "NTSC-U", "PAL", "NTSC-J", "NTSC-K", "unknown"
pub enum Media { Cd, Dvd }                                       // as_str(): "cd", "dvd"
pub struct Sha256Hex(/* 64 lowercase hex */);                    // as_str(), Display, FromStr
pub struct DiscLimits { /* fields of SDD-010 section 4 */ }      // Default per SDD-010
pub struct BootExecutable { pub name: String, pub size_bytes: u64 }
pub struct Identity {
    pub game_id: GameId, pub serial_raw: String, pub region: Region,
    pub disc_version: Option<String>, pub video_mode: Option<String>,
    pub boot_executable: BootExecutable, pub volume_id: String, pub media: Media,
    pub image_format: ImageFormat, pub image_size_bytes: u64,
}
pub struct ExportReport { pub bytes_written: u64, pub sha256: Sha256Hex }
pub struct DirEntry { pub name: String, pub is_dir: bool, pub size_bytes: u64 }

pub struct DiscImage { /* opaque, Send, read-only */ }
impl DiscImage {
    pub fn open(path: &Path, limits: &DiscLimits) -> Result<DiscImage, DiscError>;
    pub fn format(&self) -> ImageFormat;
    pub fn file_size(&self) -> u64;
    pub fn logical_sectors(&self) -> u64;
    pub fn identify(&self) -> Result<Identity, DiscError>;
    pub fn list_dir(&self, path: &str) -> Result<Vec<DirEntry>, DiscError>;
    pub fn read_file(&self, path: &str, max_len: u64) -> Result<Vec<u8>, DiscError>;
    pub fn sha256(&self, progress: &mut dyn FnMut(u64, u64), cancel: &AtomicBool) -> Result<Sha256Hex, DiscError>;
    pub fn export_iso(&self, out: &mut dyn Write, progress: &mut dyn FnMut(u64, u64), cancel: &AtomicBool) -> Result<ExportReport, DiscError>;
}
pub fn parse_system_cnf(bytes: &[u8]) -> Result<SystemCnf, DiscError>;

pub enum DiscError { /* variants per the mapping table; Cancelled has no code */ }
impl DiscError { pub fn code(&self) -> Option<&'static str>; }   // Display carries no host path
```

Existing items that stay unchanged: `GameId`, `GameIdError`, `SystemCnf`, `SystemCnfError`.

Test-support (feature `test-support`, also compiled for this crate's own tests): `test_support::IsoBuilder` (fields set by chained methods: serial, version, video mode, boot bytes, extra files, volume id, sector count; `build() -> Vec<u8>`, `write_to(&Path)`), `IsoBuilder::corrupt(Corruption)`, `test_support::ChdWriter`. Wave B epics may use them as dev-dependencies.

## 8. Tasks

Every task is one commit with the trailer `Refs: EPIC-002 TASK-NNN`. Commands run from the repository root.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-010` | Add `DiscError` with the code mapping of section 6, `code()` and host-path-free `Display`; add a test that every variant maps to a code string present in SDD-000 section 8.1 and that `Cancelled` maps to `None` | `src/error.rs`, `src/lib.rs` | `cargo test -p reforgeon-disc error` | New tests pass; no dependency added yet |
| `TASK-011` | Add the `test-support` feature and `IsoBuilder` producing a valid image (primary volume descriptor, root directory, `SYSTEM.CNF`, boot file with deterministic bytes, optional extra files); `write_to` uses only the standard library, no dependency is added in this task | `Cargo.toml` (feature only), `src/test_support.rs` | `cargo test -p reforgeon-disc --features test-support test_support` | Builder tests pass: sector 16 holds `CD001`, root directory parses back with a trivial reader inside the test |
| `TASK-012` | Add `DiscLimits` (defaults of SDD-010), the `SectorSource` trait, a plain-ISO file source with bounded reads, content-based format detection (CHD magic, `CD001`, raw-dump sync pattern) and `DiscImage::open` for ISO with read-only options (and the Windows deny-writer share mode when available, falling back with no error); add `tempfile` as a dev-dependency | `Cargo.toml`, `src/limits.rs`, `src/source.rs`, `src/image.rs` | `cargo test -p reforgeon-disc --features test-support open` | Tests pass: an `.iso`-named CHD is read as CHD detection result, a raw-dump fixture gives `RF-DISC-002`, a missing file gives `RF-DISC-001`, a file larger than `max_logical_bytes` (sparse) gives `RF-DISC-007` |
| `TASK-013` | Parse the volume descriptor sequence and the primary volume descriptor with the both-endian agreement check, block size 2048 and the `max_volume_descriptors` bound | `src/iso9660.rs` | `cargo test -p reforgeon-disc --features test-support iso9660::pvd` | Tests pass for: valid image; both-endian mismatch (`RF-DISC-004`); block size 4096 (`RF-DISC-004`); missing terminator within the bound; no type 1 descriptor (`RF-DISC-003`) |
| `TASK-014` | Parse directory records and implement bounded `list_dir` and `read_file` (extent range check, per-directory and per-image entry caps, depth cap, visited-extent cycle detection, name sanitising, `;1` suffix removal, case-insensitive match) | `src/iso9660.rs`, `src/image.rs` | `cargo test -p reforgeon-disc --features test-support iso9660::dir` | Tests pass for: lookup by path; directory loop (`RF-DISC-004`); extent beyond end (`RF-DISC-004`); a million-entry directory stopped by the cap (`RF-DISC-007`); names with separators or control bytes not returned; `read_file` over `max_len` fails before allocating (`RF-DISC-007`) |
| `TASK-015` | Add `parse_system_cnf(bytes)` with the size cap, 64-line cap, 1,024-byte line cap and the failure mapping (`BOOT` only and missing file give `RF-DISC-003`, wildcard or path characters give `RF-DISC-006`); keep `SystemCnf::parse(&str)` behaviour and its tests | `src/system_cnf.rs`, `src/lib.rs` | `cargo test -p reforgeon-disc system_cnf` | Existing tests still pass plus new cases: CRLF, LF, CR, BOM, tabs, lowercase keys, `BOOT` only, wildcard, 2,000-byte line, binary garbage, 17 KiB file |
| `TASK-016` | Add `Region` (table in `src/identity.rs` as data), `Media`, `BootExecutable`, `Identity` and `DiscImage::identify` for ISO: read `SYSTEM.CNF` from the root only, derive the identity, look up the boot executable in the root and check its extent | `src/identity.rs`, `src/image.rs`, `src/lib.rs` | `cargo test -p reforgeon-disc --features test-support identify` | Tests pass: serial, region, version, video mode, boot size from the builder; renaming the image file changes nothing; unknown prefix gives `Region::Unknown`; boot file absent gives `RF-DISC-003`; invalid serial gives `RF-DISC-006`; the table test asserts each prefix of SDD-000 section 2.2 |
| `TASK-017` | Add `Sha256Hex` and `DiscImage::sha256`: 4 MiB buffer, progress at most every 100 ms and always at the end, cancellation checked between buffers, read error gives `RF-DISC-008`, cancel gives `Cancelled`; add `sha2` | `Cargo.toml`, `src/hash.rs`, `src/image.rs` | `cargo test -p reforgeon-disc --features test-support hash` | Tests pass: digest of an empty file and of a known literal match published SHA-256 vectors written in the test; a 3 MiB file hashes to the same value as an independent in-test accumulation; cancel mid-hash returns within one buffer; progress ends at `done == total` |
| `TASK-018` | Add the read-only guarantee tests: for every public call (success and failure paths) record size, modification time and content hash of the source before and after, and assert no sibling file appears in the directory | `src/image.rs` (tests), `tests/read_only.rs` | `cargo test -p reforgeon-disc --features test-support --test read_only` | Test passes for `open`, `identify`, `list_dir`, `read_file`, `sha256`, and for each corrupt builder variant |
| `TASK-019` | Add `DiscImage::export_iso` for ISO: sequential copy to the `Write`, hashing the written bytes, size and modification time compared before and after (`RF-DISC-001` on change), cancellation, progress | `src/export.rs`, `src/image.rs` | `cargo test -p reforgeon-disc --features test-support export` | Tests pass: output equals the source byte for byte; `ExportReport.sha256` equals `sha256()`; a writer that fails midway returns an I/O error mapped to `RF-DISC-001`; a source modified during the copy (by a second handle in the test) is detected |
| `TASK-020` | Add `ChdWriter` (test-support, version 5, no parent, uncompressed hunks wrapping an `IsoBuilder` image; corrupt variants: bad hunk size, impossible map, parent set) and the CHD source for DVD-style images, with header checks against `max_chd_hunk_bytes` and `max_logical_bytes` before any hunk is decoded; add `chd`. If the crate demands header checksums, compute them inside `ChdWriter` | `Cargo.toml`, `src/chd.rs`, `src/source.rs`, `src/test_support.rs` | `cargo test -p reforgeon-disc --features test-support chd` | Tests pass: identification through a CHD yields the same `Identity` as the plain ISO (apart from format and size); parent gives `RF-DISC-002`; oversize hunk gives `RF-DISC-007`; corrupt hunk gives `RF-DISC-005` |
| `TASK-021` | Support CD-style CHD frames (2352 data bytes plus 96 subcode; data cut at offset 16 for mode 1 and 24 for mode 2 form 1; track metadata), a bounded least-recently-used hunk cache (`chd_cache_bytes`) and CHD `export_iso` (plain ISO output) | `src/chd.rs`, `src/test_support.rs` | `cargo test -p reforgeon-disc --features test-support chd_cd` | Tests pass: CD-style synthetic CHD identifies; `export_iso` of a CHD equals the source ISO bytes; cache never exceeds its bound (asserted through a test counter) |
| `TASK-022` | Add the limits matrix: one test at each `DiscLimits` bound (passes) and one above (fails with `RF-DISC-007`), plus the truncated-image and zero-length-record-storm cases | `tests/limits.rs` | `cargo test -p reforgeon-disc --features test-support --test limits` | One passing test per bound pair; runtime of the file under 10 seconds in a debug build |
| `TASK-023` | Add property tests with `proptest`: `GameId::from_serial` accepts every generated valid serial and its canonical form round-trips; `IsoBuilder` output with random serial and version identifies back to the same values; random bytes written to a temporary file never panic `DiscImage::open`, `identify`, `list_dir` or `parse_system_cnf` | `tests/properties.rs`, `Cargo.toml` | `cargo test -p reforgeon-disc --features test-support --test properties` | Tests pass; at least 256 cases per property; no panic |
| `TASK-024` | Freeze the contract: document every public item, add `tests/contract.rs` that uses only the items of section 7 end to end (open, identify, sha256, export) on a builder image, and run the documentation build | `src/lib.rs`, `tests/contract.rs` | `cargo doc -p reforgeon-disc --no-deps` and `cargo test -p reforgeon-disc --features test-support --test contract` | Documentation builds without warnings; contract test passes |

## 9. Test strategy

- Unit tests per module; integration tests in `tests/` using only public API.
- Fixtures: `IsoBuilder`, `Corruption` variants (both-endian mismatch, block size 4096, missing terminator, directory loop, extent beyond end, zero-length record storm, one million entries, names with separators, truncated tail), `ChdWriter` variants. Sparse files for the size caps. All in test code; no file is checked in.
- Properties (TASK-023) cover the invariants that tables do not: round trips and totality.
- Not covered: coverage-guided fuzzing, real retail CHD codecs beyond what `ChdWriter` can write (the maintainers run a local-only smoke check on their own images and record aggregates), throughput measurement (SDD-010 O-4; a measurement task belongs to a later epic).

## 10. Security

- Trust boundary: the whole image. Caps: the nine limits of SDD-010 section 4, enforced before allocation; every offset arithmetic is checked or saturating; slices come from `get(..)`; no recursion on directory depth (explicit stack with the depth cap).
- No function accepts a path for writing; `export_iso` writes to a caller-supplied `Write`; no temporary file is ever created next to the source.
- Disc names never become host paths; names with `/`, `\`, NUL or control characters are not returned.
- Errors and `Display` carry no host path and no disc content beyond the capped serial; `volume_id` is at most 32 printable ASCII characters.
- Proving tests: TASK-014, 018, 022 and 023.

## 11. Performance

- Identification cost is independent of image size (a few dozen sector reads). Test: identify on a 2 GiB sparse ISO completes in under 1 second in a debug build (assert in `tests/limits.rs`, TASK-022).
- Hash memory is bounded by the 4 MiB buffer; asserted by a test that hashes a 64 MiB sparse file while the test counts allocations of the buffer type (a constant, not growing).
- Throughput budget: none at this stage; it is measured later (SDD-010 O-4).

## 12. Cross-platform

- Paths use `std::path`; no assumption about separators. The Windows share-mode call is behind `cfg(windows)` and uses the safe `OpenOptionsExt`; other platforms use the default. Behaviour must be identical; tests do not depend on file locking.
- Acceptance evidence comes from Windows 11 x86-64. Linux and macOS results come from CI once the workflow runs; nothing is claimed as supported.
- Line endings in `SYSTEM.CNF` fixtures are explicit bytes, never platform newlines.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Workspace passes | `cargo test --workspace` | Exit code 0; the 28 foundation tests still pass; no ignored test |
| AC-4 | Crate tests with fixtures pass | `cargo test -p reforgeon-disc --features test-support` | Exit code 0 |
| AC-5 | No `unsafe` and no forbidden lint override | `cargo clippy -p reforgeon-disc --all-targets --features test-support -- -D warnings` and a search for `unsafe` and `allow(clippy::unwrap_used` outside `#[cfg(test)]` | Exit code 0; search finds nothing in non-test code |
| AC-6 | Only allowed dependencies | `cargo tree -p reforgeon-disc --depth 1` | Normal dependencies: `sha2`, `chd`; dev: `proptest`, `tempfile`; each with an exact pinned version in `Cargo.toml` |
| AC-7 | Only this crate changed | `git diff --stat <branch point>..HEAD` | Paths limited to `crates/reforgeon-disc/` and `Cargo.lock` |
| AC-8 | Contract present | `cargo test -p reforgeon-disc --features test-support --test contract` | Passes and compiles against the items of section 7 only |
| AC-9 | Read-only guarantee | `cargo test -p reforgeon-disc --features test-support --test read_only` | Passes for every public call |
| AC-10 | Docs build | `cargo doc -p reforgeon-disc --no-deps` | No warnings |

## 14. Required evidence

Outputs of AC-1 to AC-10 (summarised), test counts for `reforgeon-disc` before (8) and after, the dependency list with exact versions and the `Cargo.lock` diff summary, a note on which CHD codecs the pinned `chd` crate handled in `ChdWriter` tests (SDD-010 O-1), and the list of limits with their tested boundary values. Metadata only.

## 15. Definition of done

- All fifteen tasks committed, one commit each, each green on its own.
- All acceptance criteria pass on the final commit.
- No file outside `crates/reforgeon-disc/` and `Cargo.lock` changed.
- Section 7 contract exists with exactly those names.
- Hand-off written; no process left running.
- The hand-off proposes: SDD-010 section 7 update (D-1), a CHANGELOG entry under `[Unreleased] / Added`.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| The pinned `chd` crate cannot read a hand-written minimal CHD (checksums, metadata) | Medium | High (CHD support is part of M1a) | `ChdWriter` computes any required checksums; if the crate still rejects the file after three attempts, stop (section 17) and report options (fixture produced by a maintainer with `chdman` from synthetic data, or a minimal own CHD reader as a separate, approved epic) |
| CD-style CHD metadata handling differs from SDD-010 expectations (SDD O-1) | Medium | Medium | TASK-021 is separable; DVD-style (TASK-020) already gives a usable M1a path; report the gap |
| Hash time or memory is worse than expected on huge sparse files | Low | Low | Streaming design; tests use sparse files |
| `sha2` or `chd` API differs from what the SDD assumed | Medium | Low | Wrap them behind module-private functions so the public contract does not change |

## 17. Stop conditions

Stop and report (reason, attempts, options, recommendation) when:

- The `chd` crate rejects the synthetic CHD after three reasoned attempts, or its licence or `unsafe` use conflicts with ADR-0001 or ADR-0006.
- A required behaviour needs a dependency outside the allow-list.
- A change outside `crates/reforgeon-disc/` would be needed.
- Real disc data would be needed for a test.
- A test would have to be disabled or weakened.

## 18. Rollback

Discard the branch before integration. After integration, the orchestrator reverts the task commits in reverse order. The public contract is not consumed by any other crate until Wave B, so a revert before Wave B is safe; afterwards revert Wave B first.

## 19. Parallelisation

Runs with EPIC-003, 004, 005 and 007. The file scope is disjoint: no other Wave A epic edits `crates/reforgeon-disc/`. EPIC-004 keeps its existing dependency on `reforgeon-disc` for `GameId` only; this epic does not rename `GameId` or change `GameId::new`, `from_serial`, `as_str`. EPIC-007 re-exports `GameId` and relies on it staying in this crate. Wave B waits for this epic: `identify`, `library add` and the private disc copy.

## 20. Hand-off for review

The reviewer receives this epic, the acceptance criteria, section 7 and the diff of `epic/002-disc-identification` against its branch point. The hand-off lists: commits and verification results per task, AC-1 to AC-10 outcomes, dependency changes with exact versions and the `Cargo.lock` note, deviations (D-1 to D-7 as implemented), open questions (CHD codec coverage), and what was not verified (retail images, throughput, other operating systems).
