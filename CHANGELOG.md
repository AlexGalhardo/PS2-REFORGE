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
