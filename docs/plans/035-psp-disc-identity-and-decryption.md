# EPIC-035: PlayStation Portable disc images, identity and decryption

## Summary

- First epic of the second console ([ADR-0016](../adrs/0016-psp-runtime-and-user-keys.md)). After it, the launcher and the command line recognise a PlayStation Portable disc image, show its title and identifier, add it to the library, and can produce the decrypted boot executable in a private working directory when the user has provided a key file.
- It adds the console's disc formats (plain and compressed images, and the package container) to the disc crate, a `Console` implementation for identification, and a small crate for the public decryption scheme.
- **No key enters the repository.** The key material comes from a file the user places in the data directory. Tests use keys and encrypted modules that the test code generates.
- It adds no recompiler and no runtime: a PlayStation Portable title stays at "identified" until EPIC-036 to EPIC-038.
- It is new code in new modules and one new crate, so it can run beside PlayStation 2 work once EPIC-031 delivery 1 has created the console registry.

## 1. Metadata

| Field | Value |
| --- | --- |
| Epic | `EPIC-035` |
| Name | PlayStation Portable disc images, identity and decryption |
| Phase | M-F |
| Milestone | M-F |
| Priority | P2 (after the PlayStation 2 milestones; may start early when capacity is idle) |
| Size | M |
| Owner role | Rust systems; security review mandatory |
| Status | `TODO` |
| Depends on | 031 delivery 1 (console registry, public container API); 028 |
| Crates touched | `reforgeon-disc` (new modules), new crate `reforgeon-psp-crypto`, `reforgeon-core` (key file location, registration), narrow callers in the command line and the launcher |
| Branch | `epic/035-psp-disc-identity` |
| Target release | not assigned |
| Wave | parallel with PlayStation 2 platform epics |
| Task identifier block | `TASK-710` to `TASK-729` |

## 2. Objective

`reforgeon identify <image>` and `reforgeon library add <image>` work for a PlayStation Portable image and report the console, the disc identifier, the title and the region; `reforgeon keys status` says whether a usable key file is present; and the core can hand the next stage a decrypted boot module, or a stable error that says exactly what is missing.

## 3. Value

It is the entry gate of the second console and the first real user of the console registry. It also settles, in code and tests, the project's legal position on keys.

## 4. Requirements covered

| Requirement | Covered how | ADR | SDD |
| --- | --- | --- | --- |
| ADR-0016 section 3 (keys) | `TASK-717` to `TASK-722` | `ADR-0016` | new `SDD-060` |
| ADR-0016 section 4 (formats) | `TASK-711` to `TASK-715` | `ADR-0016` | `SDD-010` |
| `.agents/rules/game-data.md`, keys section | `TASK-722` | `ADR-0004` | none |

## 5. Scope and out of scope

### 5.1 In scope

- Compressed disc images of this console behind the sector-source seam, with bounded decompression.
- The package container that wraps downloadable and game-sharing content, as a container the reader can open.
- Reading the console's metadata files for identification: the parameter file with title and identifier, and the disc's own identifier file.
- Detecting whether the boot module is encrypted, already decrypted, or zero-filled, from its header.
- The decryption scheme for executable modules, with keys looked up by the tag in the module header.
- The key file: format, location, validation, and the command that reports its status.
- A `Console` implementation and its registration.

### 5.2 Out of scope

- Any other use of the console's cryptography (save data, firmware, network).
- Firmware files as input: refused with a stable code.
- Analysis of the decrypted module beyond its headers (EPIC-036).
- Downloading, bundling or linking to key material.

### 5.3 File scope

`crates/reforgeon-disc/src/psp/` and container modules; `crates/reforgeon-psp-crypto/` (new); `crates/reforgeon-core/src/` key-file location, console registration and the "decrypted module" accessor; one command in `crates/reforgeon-cli/`; one notice in `crates/reforgeon-app/`; `docs/sdds/`.

## 6. Design

1. **Sources.** Formats and the decryption scheme are implemented from public documentation and from the permissively licensed references listed in `docs/references.md` (read as specification; a ported unit keeps its notice and gets a provenance record). GPL sources are not read for this epic.
2. **Containers.** Compressed images implement the existing sector-source trait: an index of block offsets, per-block decompression with a hard cap on output size and on index size. The package container exposes its inner files by name with bounded offsets.
3. **Identity.** The identifier and title come from the parameter file; the disc identifier file is a cross-check. Text is decoded strictly and length-capped. A disc that matches no console returns the registry's "not recognised".
4. **Module state.** A small parser of the module's plain header classifies it and reads the key tag, the decrypted size and the mode. It never reads past the declared sizes.
5. **Decryption crate.** A pure function: (encrypted module bytes, key provider) to decrypted bytes or a typed error. It verifies the integrity codes before returning data, so a wrong key is an error, never garbage. No I/O, no logging of key or plaintext.
6. **Key file.** One file under the data directory, TOML, with entries of tag and key in hexadecimal. The reader validates lengths and rejects unknown fields. The launcher never creates, downloads or edits it. `keys status` prints, per tag a disc needs, "present" or "missing", never a key byte.
7. **Fixtures.** Test code generates a random key, encrypts a synthetic module with the same scheme, and checks the round trip. A test fails if any byte sequence from a list of known published keys appears in the repository.

## 7. Public contracts

| Contract | Change |
| --- | --- |
| `ConsoleId` value for this console | Registered in `SDD-000` |
| `reforgeon_psp_crypto::decrypt_module`, trait `KeyProvider` | New |
| Key file path and format | New section in `SDD-000` and `SDD-060` |
| Error codes: key file missing, key for tag missing, integrity check failed, firmware input refused, module zero-filled | Registered in `SDD-000` |
| Command `keys status [<GameId>]` | New |

## 8. Tasks

Commit trailer: `Refs: EPIC-035 TASK-NNN`.

| Task | Objective | Files | Verify (exact command) | Expected result |
| --- | --- | --- | --- | --- |
| `TASK-710` | Design document and shared definitions: formats, identity, key file, error codes | `docs/sdds/060-psp-disc-and-keys.md`, `SDD-000` | markdownlint | Sources cited with licence and date |
| `TASK-711` | Dependency request for the cipher and integrity-code crates (exact versions, licences, review) | the request record the dependency rule requires | maintainer approval recorded | Approved, or the task stops here |
| `TASK-712` | Compressed image reader, first format, behind the sector source | `crates/reforgeon-disc/src/` | `cargo test -p reforgeon-disc cso` | Reads a synthetic image built in the test; caps enforced |
| `TASK-713` | Compressed image reader, second format | same | `cargo test -p reforgeon-disc zso` | Same |
| `TASK-714` | Package container reader | `crates/reforgeon-disc/src/` | `cargo test -p reforgeon-disc pbp` | Lists and reads inner files of a synthetic container; hostile offsets refused |
| `TASK-715` | Fuzz targets or property tests for the three readers | `crates/reforgeon-disc/tests/` | `cargo test -p reforgeon-disc psp_containers_prop` | Never panics; memory bounded |
| `TASK-716` | Identification: parameter file and disc identifier file; `Console` implementation | `crates/reforgeon-disc/src/psp/` | `cargo test -p reforgeon-disc psp_identity` | Synthetic disc identified; malformed files give stable codes |
| `TASK-717` | Module header parser and state classification | `crates/reforgeon-psp-crypto/src/header.rs` | `cargo test -p reforgeon-psp-crypto header` | Encrypted, decrypted and zero-filled recognised |
| `TASK-718` | Decryption function with integrity verification | `crates/reforgeon-psp-crypto/src/` | `cargo test -p reforgeon-psp-crypto round_trip` | Generated key and module round-trip; a wrong key is a typed error |
| `TASK-719` | Key file reader and `KeyProvider` | `crates/reforgeon-core/src/keys.rs` | `cargo test -p reforgeon-core key_file` | Valid file loads; wrong lengths, unknown fields and oversized files refused |
| `TASK-720` | Core accessor: decrypted boot module into the build's private directory | `crates/reforgeon-core/src/` | `cargo test -p reforgeon-core psp_boot_module` | File written with restrictive permissions; missing key gives its code |
| `TASK-721` | `keys status` command and the launcher's missing-key notice | `crates/reforgeon-cli/`, `crates/reforgeon-app/` | their test suites | Output names tags as present or missing; never prints key bytes |
| `TASK-722` | Leak tests: keys and plaintext never in logs, events, reports or diagnostic bundles; no published key in the tree | `crates/reforgeon-core/tests/`, `tools/release/` | `cargo test -p reforgeon-core key_leak` and the release content check | Pass |
| `TASK-723` | Register the console; identify, add, scan and library display for the new console | `crates/reforgeon-core/src/`, command line and launcher | `cargo test --workspace psp_library` | A synthetic disc appears in the library with its console |
| `TASK-724` | Firmware and unsupported inputs refused | `crates/reforgeon-disc/src/psp/` | `cargo test -p reforgeon-disc psp_refuse` | Stable codes |
| `TASK-725` | **Manual, maintainer:** identify the PlayStation Portable discs the maintainer owns; with an own key file, check that the boot module decrypts | none | `reforgeon identify`, `keys status`, `analyze` headers only | Metadata recorded; nothing from the disc is published |
| `TASK-726` | Documentation: what a key file is, that the project cannot provide one, where it goes | `docs/` user page source, glossary | markdownlint | No link to key material |

`TASK-727` to `TASK-729` are spare.

## 9. Test strategy

Every fixture is built in test code: images, containers, metadata files, keys and encrypted modules. Property tests for all parsers. Round-trip and known-answer tests for the cipher steps use published test vectors of the standard algorithms, not console keys.

## 10. Security

- All inputs are hostile: caps on index sizes, block sizes, decompressed sizes, file counts and string lengths, each with a test.
- Key bytes live in memory only for the call, are never formatted into an error or a log, and the key file is excluded from diagnostic bundles.
- The decrypted module is game data: private directory, restrictive permissions, deleted with the build.
- The review of this epic includes the security specialist before integration.

## 11. Performance

Identification of a compressed image reads only the blocks it needs. Decrypting a module of a few megabytes takes well under a second; no budget beyond that.

## 12. Cross-platform

Pure Rust with no system dependency; tested on Windows and Linux in CI. Key-file permissions are checked on Unix and by the existing path screening on Windows.

## 13. Acceptance criteria

| Id | Criterion | Command | Expected outcome |
| --- | --- | --- | --- |
| AC-1 | Formatting is clean | `cargo fmt --all --check` | Exit code 0 |
| AC-2 | No lint warnings | `cargo clippy --workspace --all-targets -- -D warnings` | Exit code 0 |
| AC-3 | Whole workspace passes | `cargo test --workspace` | Exit code 0 |
| AC-4 | No `unsafe` in the new code | the workspace `unsafe` scan | Pass |
| AC-5 | No key in the tree, logs or bundles | `cargo test -p reforgeon-core key_leak` and the release content check | Pass |
| AC-6 | A synthetic disc is identified and added | `cargo test --workspace psp_library` | Pass |
| AC-7 | The maintainer's own discs are identified | `TASK-725` | Recorded |

## 14. Required evidence

Test counts, the dependency approval, the list of caps with their values, and the metadata of `TASK-725`.

## 15. Definition of done

Tasks `710` to `726` done; AC-1 to AC-7 pass; `SDD-060` matches the code; the security review approved the final commit.

## 16. Risks

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| A real key lands in a fixture or a prompt | Low | Critical | `TASK-722`; generated keys only; review |
| The registry interface does not fit this console | Medium | Medium | Request the change in EPIC-031's interface while it is young, with the reason |
| A format variant in the wild is not covered | Medium | Low | Stable "unsupported variant" code; record the variant by its header fields only |
| The dependency request is refused | Low | High | The task stops; an own implementation of the standard cipher is a separate decision |

## 17. Stop conditions

Stop and report when: a key or a decrypted module would have to enter a test, a prompt or the repository; a GPL source would have to be read; a format needs a dependency that is not approved; firmware would be needed.

## 18. Rollback

Unregister the console: images of it return to "not recognised". The new crate and modules have no dependants outside this console.

## 19. Parallelisation

`712` to `715` (containers), `716` (identity) and `717` to `718` (crypto crate) have disjoint files and run in parallel. Core tasks `719` to `723` follow in sequence. The whole epic can run beside EPIC-032 to EPIC-034.

## 20. Hand-off for review

Security review is mandatory and covers parsers, key handling and the leak tests. Reviewers receive this epic, `SDD-060`, the diff and the final commit.
