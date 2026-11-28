<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/logo-dark.png">
    <img src="docs/assets/brand/logo-light.png" alt="PS2-REFORGE" width="480">
  </picture>
</p>

<p align="center"><b>Your own PS2 discs, rebuilt as native PC programs by static recompilation.</b></p>

<p align="center">
  <a href="https://github.com/AlexGalhardo/PS2-REFORGE/actions/workflows/ci.yml"><img src="https://github.com/AlexGalhardo/PS2-REFORGE/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/status-experimental-orange" alt="Status: experimental">
  <a href="https://github.com/AlexGalhardo/PS2-REFORGE/releases/tag/v0.3.0"><img src="https://img.shields.io/badge/release-v0.3.0-blue" alt="Release: v0.3.0"></a>
  <img src="https://img.shields.io/badge/target-Windows%2010%2F11%20x64-informational" alt="Target platform: Windows 10/11 x64">
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-green" alt="License: MIT OR Apache-2.0"></a>
  <img src="https://img.shields.io/badge/rust-1.99.0-b7410e" alt="Rust toolchain 1.99.0">
</p>

<p align="center"><a href="https://alexgalhardo.github.io/PS2-REFORGE/">Website and documentation</a></p>

---

PS2-REFORGE is a desktop platform, written in Rust, that turns a PlayStation 2 disc image you legitimately own into a native program on your own machine, and manages those programs: a library, settings, saves, patches, mods and compatibility reports. The recompilation itself runs in an external engine process behind a contract owned by this project. PS2-REFORGE is a codename; the public name is undecided.

<!-- markdownlint-disable MD028 -->
> [!WARNING]
> **Still experimental.** The command line can identify a disc, analyse its main executable and drive the build and run steps, but the real engine pin is still being set up and **nothing is playable yet**. The few results so far come from a spike with a third-party engine and are listed in the [compatibility matrix](docs/compatibility/matrix.md). No platform is declared supported until a real test on it passes.

> [!IMPORTANT]
> **No game data is included.** You need your own disc and must make the image yourself. The project does not distribute, and will never distribute, disc images, BIOS, firmware, keys, game assets or recompiled game binaries. PS2-REFORGE is not affiliated with, endorsed by or sponsored by Sony Interactive Entertainment or any game publisher.
<!-- markdownlint-enable MD028 -->

## What works today

- Library, identification and analysis through the `reforge` command line: `identify`, `analyze`, `library`, `engine`, `build`, `run`, `report`, `config` and `doctor`.
- Per-game settings and compatibility reports with levels C0 to C9, each with its evidence.
- No telemetry. Everything works from local files; the network is used only when you start or enable it.

Planned and not built yet: the Slint GUI, saves management, cheats and patches, mods, the in-game F1 menu, an installer. See the [roadmap](docs/plans/00-roadmap.md).

## Build and test

You need [rustup](https://rustup.rs/); the pinned toolchain in `rust-toolchain.toml` is installed on first use.

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

If you use [Task](https://taskfile.dev/), `task check` runs formatting, lint and tests.

## Command line

```bash
cargo run -p reforge-cli -- identify path/to/game.iso
cargo run -p reforge-cli -- doctor
```

The binary is called `reforge`. Every command prints plain text, or a JSON document with `--json`. The commands and exit codes are described in [SDD-050](docs/sdds/050-cli.md) and on the [website](https://alexgalhardo.github.io/PS2-REFORGE/docs/cli/).

## Repository layout

| Path | Content |
| --- | --- |
| `crates/` | The Rust workspace: `reforge-disc`, `reforge-analysis`, `reforge-engine`, `reforge-core`, `reforge-cli` (`reforge-app` comes after the GUI design gate) |
| `docs/` | Architecture, PRDs, ADRs, SDDs, plans, research, testing and security documents |
| `site/` | The static website (Astro), published to GitHub Pages |
| `.agents/` | Short binding rules and reusable procedures for contributors |

## Documentation map

| Path | Content |
| --- | --- |
| [`docs/README.md`](docs/README.md) | Index of the documentation |
| [`docs/research/`](docs/research/index.md) | Research notes, including the spike |
| [`docs/adrs/`](docs/adrs/) | Architecture decision records |
| [`docs/sdds/`](docs/sdds/) | Software design documents |
| [`docs/architecture/`](docs/architecture/) | Architecture overview |
| [`docs/compatibility/`](docs/compatibility/matrix.md) | Compatibility matrix and per-title pages |
| [`docs/glossary.md`](docs/glossary.md) | Terms and compatibility levels |
| [`docs/references.md`](docs/references.md) | Reference projects and their licences |

## Contributing

Read [`CONTRIBUTING.md`](CONTRIBUTING.md), [`REVIEW.md`](REVIEW.md) and [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md). Report vulnerabilities as described in [`SECURITY.md`](SECURITY.md).

## Legal notice

- Bring your own disc. You must own the game and make the image yourself.
- Product names are trademarks of their owners. This is not legal advice; laws about circumvention and copying vary by country.

## Licence

The crates are licensed under `MIT OR Apache-2.0`; the desktop application, when it exists, is distributed under GPL-3.0. See [`LICENSE.md`](LICENSE.md), [`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE) and [ADR-0001](docs/adrs/0001-project-license.md).
