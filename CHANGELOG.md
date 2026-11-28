# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `reforge-analysis` executable analysis (EPIC-003): bounded ELF32 parsing of the boot program with segment, overlap and size checks, R5900 instruction classification and statistics, syscall stub detection, IOP module inventory with SHA-256 fingerprints, VU microcode candidates, `analyze_boot_executable` with limits, cancellation and warnings, the SDD-020 `analysis.json` blocks with a privacy test that keeps code bytes out, and linear-time defences against hostile inputs (bounded name scans, executable segments sharing file bytes rejected, distinct call targets in bounded memory). Adds `sha2`, `serde` and `serde_json` to the crate (exact pins).
- `reforge-core` orchestration (EPIC-007 delivery 2): `identify`, `library_add` and `analyze` over the disc and analysis crates with a hash cache and `analysis.json`; the engine service (`engine_status`, `engine_prepare`, `engine_verify`) and the `build` job with a private read-only disc copy verified against the recorded image hash from the exported bytes, the per-game and engine locks, and the build manifest read back; the `run` job with `runs.jsonl`; start-up recovery of interrupted jobs (game state restored, stale presence and cancel markers cleared, survivors terminated on Linux only when their boot-scoped start token matches). Lower-crate error codes pass through unchanged as `CoreError::Lower`.
- `reforge` commands wired to the core (EPIC-005 delivery 2, first part): `identify`, `analyze` (admitting an image path first), `library add|list|show|remove`, `engine status|prepare|verify`, `build`, `run`, `config` and `doctor` stream the core's events as JSON Lines or human text and exit with the codes of the shared definitions; usage errors are reported before the data directory is created. `report` still answers with the interim `RF-CLI-001` marker.
- `reforge-core` compatibility report (EPIC-006): levels C1 to C9 as evidence-backed records (C1 to C3 measured from identity, analysis and build; C4 to C9 only from attested evidence validated against the level table), cumulative evaluation that names the first failing level, `Core::report` and `Core::attest`, `compat-report.json` with a deterministic Markdown rendering built from an allow-list (no host paths, hashes or names of the user or machine), and the game-state transitions a report causes. An emulator fallback never counts as a static recompilation.
- `reforge report` wired to the core and the interim not-wired backend removed (EPIC-005 delivery 2): every command now reaches the core. The command line is covered by an exit-code matrix cross-checked against the SDD-000 registry, an end-to-end slice on the fake engine, golden outputs in both modes and a privacy scan of every output.
- SDD-000 section 8.3 registers the analysis warning codes `RF-ELF-W01` to `RF-ELF-W06`.

### Changed

- `engine verify` with a hash mismatch now fails the job with `RF-ENGINE-002` and exit 20 instead of finishing as succeeded with `ok: false`.

### Fixed

- BUG-003: `network.allow_toolchain_download = false` now blocks engine downloads with `RF-NET-001` (exit 50); before, only `--offline` and `REFORGE_OFFLINE` did. A corrupt configuration file now also fails `engine prepare`, `engine verify`, `build` and `run`.
- BUG-004: a symlink or junction planted in place of a fixed data-directory subdirectory is refused with `RF-IO-004` instead of being followed out of the tree; the data-directory root itself may still be a link.
- BUG-005: engine error messages no longer carry absolute host paths (build output refusals, curl failures, process start and termination errors).
- BUG-007: the test-only `lock_holder` helper is built only with the `test-support` feature, so release builds and `cargo install` no longer produce it.
- BUG-013: `SYSTEM.CNF` `VER` is kept only as short printable ASCII and `VMODE` only as `NTSC` or `PAL`; other values are recorded as absent instead of being stored raw.
- BUG-006: a command-line argument that is not valid Unicode is a usage error (`RF-CFG-004`, exit 2) instead of a panic.
- BUG-008: an empty `--data-dir` value is a usage error instead of turning the working directory into the data directory.
- BUG-009: for `analyze`, an existing file named like a `GameId` now wins over the library game, and the output says which reading was used.
- BUG-010: `doctor` now checks per-game `settings.toml` files and the `analysis.json` version, and runs on a readable but unwritable data directory, reporting `data-dir-writable` as failed (exit 1) instead of aborting with exit 30. A layout problem in the data directory (a link or a file in place of a fixed directory) keeps its own code instead of `RF-IO-006`.
- BUG-011: `analyze` refuses to replace a newer `analysis.json` (`RF-LIB-003`) and leaves it untouched; the version check and the write now happen under the game lock.
- BUG-012: an empty `REFORGE_OFFLINE` counts as unset, and offline mode from the variable is reported with source `env`.
- The CHD private copy is bounded to the size seen when the image was opened and refuses a file that grows, shrinks or is not a regular file (`RF-LIB-007`).
- BUG-002: a `reforge-core` stress test could turn a failure into an endless hang under heavy load; every wait in the core tests now has a deadline that fails with context, and the test-only shortened presence-lock wait is gone.

## [0.1.0] - 2026-11-28

### Added

- Stage 1 research documents in `docs/research/`: feasibility verdict and comparison of compilation back-ends, state of existing PS2 recompilers and emulators, hardware subsystems, game compatibility and initial test titles, reverse-engineering tooling, licensing, testing, Rust ecosystem, C++ interop, cross-platform tooling, Slint, FigCraft, security, release engineering and the Guitar Hero III ecosystem.
- `docs/research/spike-s1.md`: results of running an existing MIT-licensed recompiler on three test titles.
- `docs/references.md`: inventory of reference projects with licence, commit, restrictions and integration decision, plus the reuse policy.
- `docs/adrs/0001-project-license.md`: project licence (`MIT OR Apache-2.0` crates, GPL-3.0 application) and code provenance rule.
- `THIRD_PARTY_NOTICES.md`.
- Specification documents: shared definitions and SDDs for the disc, analysis, engine-adapter, core and CLI crates (`docs/sdds/`); architecture overview with diagrams (`docs/architecture/`); ADRs 0002–0009 (`docs/adrs/`); product requirements with stable IDs and a traceability table (`docs/prds/`); compatibility matrix and one page per test title (`docs/compatibility/`); test strategy and benchmark protocol (`docs/testing/`); threat model (`docs/security/`); policies, definitions of ready and done, agent protocol and technical-debt register (`docs/development/`); glossary.
- Roadmap, epic template and one plan per epic (`docs/plans/`).
- Rust workspace skeleton with five crates (`reforge-disc`, `reforge-analysis`, `reforge-engine`, `reforge-core`, `reforge-cli`), no third-party dependencies, pinned toolchain, strict lints and 28 tests. The `reforge` binary answers `--version` and `--help`; every other command reports `RF-CLI-001: command not implemented yet`.
- Agent engineering infrastructure: `AGENTS.md`, `CLAUDE.md`, rules in `.agents/rules/`, skills in `.agents/skills/`, agent definitions in `.claude/agents/`.
- Governance and CI: `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `REVIEW.md`, `CODE_OF_CONDUCT.md`, licence files, issue and pull-request templates, Dependabot configuration, Git hooks, and workflows for formatting, linting, tests on Linux and Windows, Markdown lint, dependency checks and pull-request titles, with actions pinned by commit.
- `.gitignore` excluding local-only content (disc images, BIOS dumps, private notes, reference clones, build output).
- `reforge-cli` infrastructure (EPIC-005 delivery 1): help and parsing derived from a command table covering every command and flag of the shared definitions, data directory, offline mode and `REFORGE_LOG` resolution, JSON document and JSON Lines event writers, human renderer, typed exit status, a `Backend` seam with `config` and `doctor` handlers proven against a fake backend. Commands are not wired to the core yet and still report `RF-CLI-001`; usage errors now report `RF-CFG-004`. Adds `serde` and `serde_json` (exact pins).
- `reforge-disc` disc identification (EPIC-002): read-only opening of ISO and CHD images (DVD-style and single-track CD-style, uncompressed codec verified), bounded ISO 9660 directory walking, capped `SYSTEM.CNF` parsing into `Identity` (`GameId`, region, disc version, media), streaming SHA-256 with progress and cancellation, bounded ISO export for the engine's private copy, configurable `DiscLimits`, stable `RF-DISC-001` to `RF-DISC-008` codes, CHD header and map validation before the `chd` crate allocates, and a `test-support` feature with synthetic `IsoBuilder` and `ChdWriter` fixtures. Adds `chd` and `sha2` (exact pins).
- `THIRD_PARTY_NOTICES.md` lists the compiled-in third-party crates and their licences.
- `reforge-core` foundation (EPIC-007 delivery 1): the error registry and code-to-exit table, the data directory layout with path confinement, crash-safe atomic writes with recovery, versioned JSON files, ordered advisory locks safe across processes, the library store with index recovery, the game state machine of the shared definitions, events with a JSON Lines log and an event bus, a job scheduler with classes, exclusion and cancellation, the settings store and resolver (`config.toml`, per-game settings, precedence), `Core::open` and `doctor` with a directory diagnostic bundle that holds no paths or user text. Adds `toml` and `ulid` (exact pins).
- `reforge-engine` adapter (EPIC-004): the `Engine` contract of SDD-030 with typed errors and stage events, engine pins and toolchain manifest hashing, supervised child processes (absolute program paths from trusted locations only, scrubbed environment, no shell, output and wall-clock budgets, cancellation and process-tree termination), the private read-only disc copy and its invariants, the port-script launcher, build and run through the launcher with `build-manifest.json`, and `status`, `verify` and `prepare` from verified local artifacts (SHA-256 before use, archive members checked for links, special files, unsafe and Windows device names). Tested end to end against a fake engine binary built only with `test-support`; no real engine pin exists yet. Adds `sha2`, `serde`, `serde_json` and `toml` to the crate (exact pins).
- **cli:** Derive help and parsing from a command table ([848d778](https://github.com/AlexGalhardo/ps2-reforge/commit/848d7786f86076470b7926f24a6976f116bccf82))
- **cli:** Complete the argument parser ([210989a](https://github.com/AlexGalhardo/ps2-reforge/commit/210989a11d3df0d75138cb45e639ed256e3ef115))
- **cli:** Resolve data directory, offline mode and log filter ([8e51455](https://github.com/AlexGalhardo/ps2-reforge/commit/8e51455138d01b242aea302b90bb1b84f0547aaf))
- **cli:** Add the JSON document writer ([932fff8](https://github.com/AlexGalhardo/ps2-reforge/commit/932fff8b50c2fd1b6131531d7498763b635c2652))
- **cli:** Add the JSON Lines event writer ([817a6cc](https://github.com/AlexGalhardo/ps2-reforge/commit/817a6ccc85a1acddf73ff676a0b46f65fd7902ef))
- **cli:** Add the human renderer ([3c93517](https://github.com/AlexGalhardo/ps2-reforge/commit/3c9351791ecbb17fdd2cba701eeb8e37fa7bcc13))
- **cli:** Add exit status, backend seam and dispatcher ([ed6be92](https://github.com/AlexGalhardo/ps2-reforge/commit/ed6be92541be221f6d493488d0cfbc05c817cc2a))
- **cli:** Implement the config command handlers ([79410b3](https://github.com/AlexGalhardo/ps2-reforge/commit/79410b335410f597e6f0f0c62ff3bbec878ae8b2))
- **cli:** Implement the doctor command handler ([e354d01](https://github.com/AlexGalhardo/ps2-reforge/commit/e354d01b1232e40e5de927b1c8b1ebba2941c668))
- **disc:** Add DiscError with stable RF-DISC codes ([006dffa](https://github.com/AlexGalhardo/ps2-reforge/commit/006dffa9b3420c1933214c4361302fa604500e6e))
- **disc:** Add test-support feature and IsoBuilder ([3774547](https://github.com/AlexGalhardo/ps2-reforge/commit/3774547601a1a5c22a3bf893c6d6fc5544d690d5))
- **disc:** Add DiscLimits, sector sources and DiscImage::open for ISO ([1d826a0](https://github.com/AlexGalhardo/ps2-reforge/commit/1d826a073ec4c4fd3316d8d2457a56862eee8ba4))
- **disc:** Parse ISO 9660 volume descriptors and the primary descriptor ([94c8729](https://github.com/AlexGalhardo/ps2-reforge/commit/94c8729a740e417c991cf5ce2fbedd2c1e8e4427))
- **disc:** Add bounded directory walking, list_dir and read_file ([3fde0b5](https://github.com/AlexGalhardo/ps2-reforge/commit/3fde0b5d800e09debd110b7f844e9773723f1c7b))
- **disc:** Add parse_system_cnf on bytes with caps and RF-DISC mapping ([700de59](https://github.com/AlexGalhardo/ps2-reforge/commit/700de59df9f446c30472d0bf3afcc0afd5d80e17))
- **disc:** Add Identity, Region and DiscImage::identify for ISO ([7862e1f](https://github.com/AlexGalhardo/ps2-reforge/commit/7862e1fb01fbaf14061135c33595fe98411f0924))
- **disc:** Add Sha256Hex and streaming DiscImage::sha256 ([064f0b9](https://github.com/AlexGalhardo/ps2-reforge/commit/064f0b9065b7b167a96768a63954e565497ea3cb))
- **disc:** Add export_iso with hashed output, cancellation and change detection ([529a3bb](https://github.com/AlexGalhardo/ps2-reforge/commit/529a3bb1cbc6af8a72620ede76f8ee293fc68ae2))
- **disc:** Read DVD-style CHD through the chd crate with ChdWriter fixtures ([09a0a6f](https://github.com/AlexGalhardo/ps2-reforge/commit/09a0a6fe518aad3307fce7f511109346a1afcabd))
- **disc:** Support CD-style CHD frames, bounded hunk cache and CHD export ([a8c3673](https://github.com/AlexGalhardo/ps2-reforge/commit/a8c367330072c77bb8b7ab9045f77ba3a50947e5))
- **core:** Add the error registry, exit-code table and CoreError ([af61542](https://github.com/AlexGalhardo/ps2-reforge/commit/af6154266d05406596924640db35102e90776b0e))
- **core:** Add the data directory layout, job ids and UTC time ([8e81228](https://github.com/AlexGalhardo/ps2-reforge/commit/8e8122840ff7df09ab3c3bcfe2423bfc1b5b65b5))
- **core:** Add the atomic file writer with fault injection ([3e52da1](https://github.com/AlexGalhardo/ps2-reforge/commit/3e52da12bbda545eaa49a37b61acdb01b80efd48))
- **core:** Add versioned JSON file IO with migrations ([e8db11a](https://github.com/AlexGalhardo/ps2-reforge/commit/e8db11a0ab2263b08c908f615b98b43b39610ff8))
- **core:** Add advisory locks with ordering and two-process tests ([02bb135](https://github.com/AlexGalhardo/ps2-reforge/commit/02bb1359f631dd6619e6ca15c8bcc9bc59e1e119))
- **core:** Add identity and library records and the library store ([c909860](https://github.com/AlexGalhardo/ps2-reforge/commit/c9098602abeea7bc3bdbac18e25d6be6ba1c4003))
- **core:** Recover a corrupt library index ([9b13d9c](https://github.com/AlexGalhardo/ps2-reforge/commit/9b13d9cc355c2b49f663cba326fbd8eeb5d89bbe))
- **core:** Add game events, the transition table and derived states ([5373170](https://github.com/AlexGalhardo/ps2-reforge/commit/5373170d0dc99d070e0c762802db0e627cd7584b))
- **core:** Add event types, JSON Lines output and the event bus ([2dbb0f4](https://github.com/AlexGalhardo/ps2-reforge/commit/2dbb0f4d6fb536ab247fad512f278680984c0d10))
- **core:** Add the job scheduler with classes, exclusion and cancellation ([8cbfe88](https://github.com/AlexGalhardo/ps2-reforge/commit/8cbfe884830605384795489f0a897c410d75164c))
- **core:** Add the settings store and resolver ([029b36f](https://github.com/AlexGalhardo/ps2-reforge/commit/029b36fd90f65d7850d41a044c53f4cf615293d5))
- **core:** Add Core::open and doctor with a directory bundle ([21970bd](https://github.com/AlexGalhardo/ps2-reforge/commit/21970bd5d3a357848031fa03240e957fb6cf5020))
- **engine:** Replace the skeleton with the SDD-030 error and event types ([98fefd0](https://github.com/AlexGalhardo/ps2-reforge/commit/98fefd063387856254e07a97f90a4bab2d6a150f))
- **engine:** Add request, outcome and BuildId types and the Engine trait ([7b5568c](https://github.com/AlexGalhardo/ps2-reforge/commit/7b5568c9249ffbc860faffc7d45ab32eb4b7cedc))
- **engine:** Add engine pins, toolchain manifest hash and pin lookup ([a3a4e34](https://github.com/AlexGalhardo/ps2-reforge/commit/a3a4e34c89d46d5d382edd4ada7b0e5d2a9be5e4))
- **engine:** Add the output line assembler and classifier ([2699e54](https://github.com/AlexGalhardo/ps2-reforge/commit/2699e54e54936f507c5845f2ca28c20e93e78460))
- **engine:** Add supervised child processes and the fake engine binary ([cfbd8fe](https://github.com/AlexGalhardo/ps2-reforge/commit/cfbd8fe5ca4b7ab9ad7a1c5363db95aaeeadc10e))
- **engine:** Add cancellation, timeouts and process-tree termination ([e68cf67](https://github.com/AlexGalhardo/ps2-reforge/commit/e68cf67984e1bc0505669ecb1cc173e4e1b9412f))
- **engine:** Add the private disc copy and disc-protection invariants ([711bc50](https://github.com/AlexGalhardo/ps2-reforge/commit/711bc505a35197c2f7d59c8a10ecc041d1402daa))
- **engine:** Add the launcher abstraction and the port script command lines ([0090ea8](https://github.com/AlexGalhardo/ps2-reforge/commit/0090ea85915e25ca72ddf6c3e2e9f1de1b38c71a))
- **engine:** Build a game through the launcher with stage events ([7e716e8](https://github.com/AlexGalhardo/ps2-reforge/commit/7e716e8a6d1ecaade4052f7c1f5cf8e475d263d8))
- **engine:** Relocate build outputs and write build-manifest.json ([fa18450](https://github.com/AlexGalhardo/ps2-reforge/commit/fa184508f4a5e73fe10853ddfe00b86c7cebc32a))
- **engine:** Run a built game with confinement and cancellation ([9eb4e0f](https://github.com/AlexGalhardo/ps2-reforge/commit/9eb4e0fc2d32ea914015e728e9e14e4acc003974))
- **engine:** Add the preparation record, status and verify ([6303990](https://github.com/AlexGalhardo/ps2-reforge/commit/6303990e81b46b80b6fcedadddc1cf09f2b780a4))
- **engine:** Prepare the engine from verified local artifacts ([a43ba9f](https://github.com/AlexGalhardo/ps2-reforge/commit/a43ba9ff1131d7c683818e350aca00a4a3ed305e))

### Changed

- SDD-010 section 7 now lists the SDD-000 disc error codes the implementation raises.
- **plans:** Record the Wave A assignment as dispatched ([d513fcd](https://github.com/AlexGalhardo/ps2-reforge/commit/d513fcd93074f351074b05d5badd2d346fc41b67))
- **cli:** Add real-binary stream and environment tests ([01ec224](https://github.com/AlexGalhardo/ps2-reforge/commit/01ec22426aa794b7ad1ecf04a7e3a4ba5795ecf4))
- **plans:** Integrate EPIC-005 delivery 1 ([ee5bffb](https://github.com/AlexGalhardo/ps2-reforge/commit/ee5bffb0195fa4d91ebb2a2fbd229d2529aaa3af))
- **disc:** Prove the source image is never modified by any public call ([fe0b5cf](https://github.com/AlexGalhardo/ps2-reforge/commit/fe0b5cfb58d98abd94ea91eaeb8e07aef16c3266))
- **disc:** Count export_iso among the read-only successes ([a7adadf](https://github.com/AlexGalhardo/ps2-reforge/commit/a7adadf25e1943002f52bfb45765c9b7f022afdd))
- **disc:** Add the limits matrix, storm, truncation and sparse-size cases ([980c9c2](https://github.com/AlexGalhardo/ps2-reforge/commit/980c9c295806ce7002d17f63f2e014863dd0e6ff))
- **disc:** Add property tests for serials, round trips and totality ([7f4e2fb](https://github.com/AlexGalhardo/ps2-reforge/commit/7f4e2fb3f79a6c69721a418af06a08d8b7ecb261))
- **disc:** Document the public API and freeze it with a contract test ([60475d3](https://github.com/AlexGalhardo/ps2-reforge/commit/60475d3141c6289968fbb736b12eec79a7291935))
- **disc:** Fuzz the CHD header and map with properties ([108c308](https://github.com/AlexGalhardo/ps2-reforge/commit/108c3089eeb5bb7df741b59b7af10fb314420226))
- **plans:** Integrate EPIC-002 ([4346c24](https://github.com/AlexGalhardo/ps2-reforge/commit/4346c24879556c16e94db973636972e2f17e6d19))
- **plans:** Integrate EPIC-007 delivery 1 ([1ad4922](https://github.com/AlexGalhardo/ps2-reforge/commit/1ad4922ca7120249e69b8b18120ce449608c3bf4))
- **bugs:** Record BUG-001 CHD self-reference recursion ([0dcd173](https://github.com/AlexGalhardo/ps2-reforge/commit/0dcd17387296bc0294dec33926b675c57c27215a))
- **bugs:** Mark BUG-001 fixed ([2029bc4](https://github.com/AlexGalhardo/ps2-reforge/commit/2029bc4c41c686370f381ae8702056cdce7cbb1c))
- **engine:** Add the generic engine conformance suite ([03ba1cb](https://github.com/AlexGalhardo/ps2-reforge/commit/03ba1cb1908b38394e42f39a857f9d72415b372f))
- **engine:** Freeze the contract with an end-to-end test and crate docs ([adbf4be](https://github.com/AlexGalhardo/ps2-reforge/commit/adbf4bef91f277674b6be737eec5efcbc3eb20d9))
- **engine:** Make supervision timing tests robust under load ([c72d010](https://github.com/AlexGalhardo/ps2-reforge/commit/c72d01045318da4bad9ee5cfff997d9e752228b3))
- **engine:** Wait for the lingering descendant before cleanup ([a83d39a](https://github.com/AlexGalhardo/ps2-reforge/commit/a83d39afca7a38581de5bde4dae05e307bedddf9))
- **engine:** Build the fake engine only with test-support ([30b1a75](https://github.com/AlexGalhardo/ps2-reforge/commit/30b1a75306f2920d54f5eb42a9faf7a1e7bc5f53))
- **plans:** Integrate EPIC-004 ([6d83d92](https://github.com/AlexGalhardo/ps2-reforge/commit/6d83d9224a75a7d85d476e0f394e34b842e20584))

### Fixed

- BUG-001: a crafted CHD whose map has a self-compressed hunk pointing to itself, forwards or through a chain no longer overflows the stack inside the `chd` crate; such images are rejected with `RF-DISC-005`.
- **disc:** Validate CHD header and map sizes before opening ([99fabc1](https://github.com/AlexGalhardo/ps2-reforge/commit/99fabc1a441a1e07a799086f6e3d282bee824fae))
- **disc:** Reject dot and drive-like names in directory records ([d6695a6](https://github.com/AlexGalhardo/ps2-reforge/commit/d6695a6e09aa4906801ea677cc2e1836baf07184))
- **disc:** Parse SYSTEM.CNF once and use the validated boot entry ([c784cb5](https://github.com/AlexGalhardo/ps2-reforge/commit/c784cb52899600ceaaaa285aa344ae2003dfa401))
- **disc:** Bound export and hashing by the size recorded at open ([620460b](https://github.com/AlexGalhardo/ps2-reforge/commit/620460b8672d78693ab8e2b4d7698e48075949da))
- **core:** Delete game records before dropping the index entry ([7e0bef2](https://github.com/AlexGalhardo/ps2-reforge/commit/7e0bef2bdefbb780828e5aa1a6b14515adb4904e))
- **core:** Keep user text out of doctor messages ([b95e607](https://github.com/AlexGalhardo/ps2-reforge/commit/b95e607e762a507a9d74a9d2faa1cba200061e3d))
- **core:** Report the real job kind when a worker fails to start ([975c164](https://github.com/AlexGalhardo/ps2-reforge/commit/975c164d0dce4bb4fae6f2e3d6b27b1abf3911ab))
- **disc:** Reject CHD self references that do not point backwards ([78d60e2](https://github.com/AlexGalhardo/ps2-reforge/commit/78d60e29da0cd26beb62fe7f985bfc8081762d52))
- **disc:** Allow a single backward hop for CHD self references ([8f4db3e](https://github.com/AlexGalhardo/ps2-reforge/commit/8f4db3efa707c7ef065a2866d1f146187b26ee40))
- **engine:** Signal the process group only before reaping the leader ([913fdda](https://github.com/AlexGalhardo/ps2-reforge/commit/913fddac75e274bb55398374fe7b0cb6fef56dc6))
- **engine:** Enforce the environment allow-list from one constant ([b9c8cc5](https://github.com/AlexGalhardo/ps2-reforge/commit/b9c8cc5de429d7afa7a49cd5ba0d3c4b16c9a90a))
- **engine:** Reject link and special members in toolchain archives ([e4f171a](https://github.com/AlexGalhardo/ps2-reforge/commit/e4f171a444090516fe314c3faf2522a7ba661e5f))
- **engine:** Terminate lingering descendants after the pipe drain ([0cbfa14](https://github.com/AlexGalhardo/ps2-reforge/commit/0cbfa141b36f3b3dc7321096eee8a447633b4635))
- **engine:** Run only programs given by absolute path ([c29a5c6](https://github.com/AlexGalhardo/ps2-reforge/commit/c29a5c6980279dd2fb072ccbda210f14f21e91f9))
- **engine:** Confine the built executable path ([a921a04](https://github.com/AlexGalhardo/ps2-reforge/commit/a921a0455104c3409da7744ef792b152544dbfb6))
- **engine:** Reject Windows device names in archive members ([68d2d39](https://github.com/AlexGalhardo/ps2-reforge/commit/68d2d3999ac87f524362035b6852b6f9744a5f83))
- **engine:** Confine paths read from the preparation record ([e8a7bad](https://github.com/AlexGalhardo/ps2-reforge/commit/e8a7bad1b95d2871ab487233d4ed1f3273c7e45c))
- **engine:** Refuse links in build outputs ([f7abb4d](https://github.com/AlexGalhardo/ps2-reforge/commit/f7abb4daf74faf3b03414f012f276f26a72d8811))
- **engine:** Require a bounded size for downloaded artifacts ([57908f4](https://github.com/AlexGalhardo/ps2-reforge/commit/57908f4aa955a987768f623cda09ca975b52121d))
- **engine:** Refuse a helper tool with no trusted location ([30dac87](https://github.com/AlexGalhardo/ps2-reforge/commit/30dac8714aac47f46be38b07d55efd7dbf593b41))
- **engine:** Keep the error when the kill utility cannot be located ([38564c4](https://github.com/AlexGalhardo/ps2-reforge/commit/38564c4e44e7ffde19833b2d53eeb02c03707c9a))

[Unreleased]: https://github.com/AlexGalhardo/ps2-reforge/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/AlexGalhardo/ps2-reforge/releases/tag/v0.1.0
