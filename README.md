# PS2-REFORGE

## Summary

PS2-REFORGE is a planned desktop platform, written in Rust, that turns a PlayStation 2 disc image you legitimately own into a native program on your own machine, and manages those programs. PS2-REFORGE is a codename; the public name is undecided. The project is in its foundation phase: documentation and a workspace skeleton exist, and no game runs through the project yet.

## Current state

- Phase: foundation. The repository holds design documents, research and the Rust workspace skeleton under `crates/`.
- Nothing is playable. No game runs through this project yet.
- A spike measured a third-party recompilation engine on a small set of titles. Its results are in [`docs/research/spike-s1.md`](docs/research/spike-s1.md). They describe that engine, not this project.
- No platform is supported yet. "Supported" will mean proven by a real test on that platform.

## Planned design

- A Rust application layer with a command-line interface first and a Slint GUI later.
- Recompilation done by an engine that runs as a separate process behind a contract owned by this project.
- A library, per-game settings, saves, cheats and patches, mods, and compatibility reports.
- No telemetry. Everything is planned to work from local files.

See [`docs/`](docs/README.md) for the details.

## Build and test

You need [rustup](https://rustup.rs/); the pinned toolchain in `rust-toolchain.toml` is installed on first use.

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

If you use [Task](https://taskfile.dev/), `task check` runs formatting, lint and tests.

## Documentation map

| Path | Content |
| --- | --- |
| [`docs/README.md`](docs/README.md) | Index of the documentation |
| [`docs/research/`](docs/research/index.md) | Research notes, including the spike |
| [`docs/adrs/`](docs/adrs/) | Architecture decision records |
| [`docs/sdds/`](docs/sdds/) | Software design documents |
| [`docs/architecture/`](docs/architecture/) | Architecture overview |
| [`docs/glossary.md`](docs/glossary.md) | Terms and compatibility levels |
| [`docs/references.md`](docs/references.md) | Reference projects and their licences |

## Contributing

Read [`CONTRIBUTING.md`](CONTRIBUTING.md), [`REVIEW.md`](REVIEW.md) and [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md). Report vulnerabilities as described in [`SECURITY.md`](SECURITY.md).

## Legal notice

- Bring your own disc. You must own the game and make the image yourself.
- The project does not distribute, and will never distribute, disc images, BIOS, firmware, keys, game assets or recompiled game binaries.
- PS2-REFORGE is not affiliated with, endorsed by or sponsored by Sony Interactive Entertainment or any game publisher. Product names are trademarks of their owners.
- This is not legal advice. Laws about circumvention and copying vary by country.

## Licence

The crates are licensed under `MIT OR Apache-2.0`; the desktop application, when it exists, is distributed under GPL-3.0. See [`LICENSE.md`](LICENSE.md), [`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE) and [ADR-0001](docs/adrs/0001-project-license.md).
