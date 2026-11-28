# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

### Changed

- SDD-010 section 7 now lists the SDD-000 disc error codes the implementation raises.

### Fixed

- BUG-001: a crafted CHD whose map has a self-compressed hunk pointing to itself, forwards or through a chain no longer overflows the stack inside the `chd` crate; such images are rejected with `RF-DISC-005`.
