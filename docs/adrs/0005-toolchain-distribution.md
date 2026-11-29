# ADR-0005: Toolchain distribution and offline-first

## Summary

- The first engine needs a C++ toolchain. During development it is downloaded on first use at pinned versions, verified by SHA-256 and cached locally.
- "Offline-first" means: after the initial preparation nothing needs the network.
- Nothing is installed system-wide and no administrator rights are needed.
- A fully offline installer is a decision for the public phase. That sub-decision is **Proposed**.

## Status

Accepted on 2026-11-28 for the development-phase behaviour (pinned download, SHA-256 verification, local cache, restated meaning of offline-first). The question of a fully offline installer is **Proposed** and is not decided here.

**Deciders:** the maintainers.

## Context

The first engine builds generated C++ and therefore needs a C++ compiler on the user's machine. Its own portable-toolchain script downloads archives (a clang-based Windows toolchain, CMake, Ninja, Python) and the spike verified each against a pinned SHA-256 ([`../research/spike-s1.md`](../research/spike-s1.md)). Research on cross-platform options found that bundling or downloading a toolchain is the only way to avoid asking players to install Visual Studio-class tools, and that the licensing of redistributing some vendor runtimes is unverified ([`../research/cross-platform.md`](../research/cross-platform.md)).

The product values working without a network, and has no telemetry. The first preparation, however, needs a download unless an installer carries the archives.

## Decision

1. **Pinned toolchain.** The toolchain is a list of archives, each with a name, a version, a source and a SHA-256, kept in a toolchain manifest. The SHA-256 of that manifest is part of `EngineRef` (`toolchain_manifest_sha256`).
2. **Download on first use.** `reforgeon engine prepare` places the pinned engine snapshot, downloads the toolchain archives, verifies every SHA-256 and unpacks inside `engine/<commit>/`. A failed check fails the job with `RF-ENGINE-002` and the archive is discarded.
3. **Local cache.** Verified archives are cached in the data directory. `reforgeon engine verify` re-verifies every file hash.
4. **No system-wide install.** Nothing is written outside the data directory; no administrator rights are needed.
5. **Offline-first restated.** "Offline-first" means that after the initial preparation nothing needs the network: building, running, reports and the library work without it. It does not mean that the first preparation works offline.
6. **Offline control.** `--offline`, `REFORGEON_OFFLINE` or configuration forbids network access and wins over `network.allow_toolchain_download`. With offline set and no engine prepared, `engine prepare` fails with exit code 50 and `RF-NET-001`. `network.allow_toolchain_download` defaults to true until an offline installer exists.
7. **Patch lookup** against a third-party server is separate: off by default and opt-in per game, because it sends the game serial and executable CRC.
8. **Proposed, not decided:** whether the public phase ships a fully offline installer carrying the pinned archives. This is decided at the public phase, together with the redistribution-licence review of each archive.

## Decision drivers

- Do not ask players to install a multi-gigabyte compiler suite.
- Verifiable supply chain: every downloaded byte checked against a pin.
- Keep the product usable offline after setup, with no telemetry.
- Avoid redistribution questions for the toolchain before they are reviewed.

## Alternatives considered

| Option | Why not chosen |
| --- | --- |
| Require the user to install a system toolchain | Heavy (several gigabytes), varies by machine, hurts a general-player launcher |
| Bundle the toolchain in the first release installer | Redistribution licences of the archives and of vendor runtimes are not yet reviewed; decided at the public phase (Proposed) |
| Download without pinning or verification | Unacceptable supply-chain risk |
| Replace the toolchain by an in-process code generator now | The own-engine path is gated; see the architecture overview |

## Trade-offs

- The first preparation needs the network and several hundred megabytes of download.
- A pinned toolchain ages; updating it is a deliberate change of the manifest and of `EngineRef`.
- Keeping archives in a cache costs disk space.

## Consequences

- The toolchain manifest is versioned and reviewed like code; a change creates a new `EngineRef` and may mark games `update-available`.
- The engine adapter needs resumable downloads and clear progress events (`engine.download.progress`, `engine.verify.result`).
- Documentation shall state plainly that the first run needs the network.
- Packaging, signing and distribution channels remain a later stage.

## Risks

- A pinned archive disappears upstream. Mitigation: mirror policy decided at the public phase; the manifest records sources.
- A compromised archive with a matching hash cannot occur, but a compromised manifest could. Mitigation: the manifest is in the repository and reviewed; its hash is recorded in every build manifest.
- Security software flags the downloaded compiler. Mitigation: document it; no mitigation is specified yet.
- Redistribution licences of some runtimes are unverified. Mitigation: no redistribution before review.

## Validation strategy

- Tests with a local server serving valid and corrupted archives: corrupted archives are rejected with `RF-ENGINE-002`.
- A test that `--offline` blocks `engine prepare` with exit code 50 when nothing is prepared, and does not block build and run when the engine is prepared.
- A test that nothing is written outside the data directory during `prepare`.
- A real preparation on a clean Windows 11 machine as part of the M1 acceptance.

## Conditions for reconsidering

- Players or testers report the first-run download as a barrier; the offline installer decision is brought forward.
- A toolchain archive becomes unavailable or unsafe.
- The own engine removes the need for an external compiler.

## References

- [`../research/spike-s1.md`](../research/spike-s1.md), setup
- [`../research/cross-platform.md`](../research/cross-platform.md), sections 2 and 3
- [`../architecture/overview.md`](../architecture/overview.md), section 3
- [`../sdds/000-shared-definitions.md`](../sdds/000-shared-definitions.md), sections 6, 9 and 13.3
- [`0002-engine-as-external-process.md`](0002-engine-as-external-process.md)
