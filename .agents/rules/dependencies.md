# Dependencies

Every dependency is pinned to an exact stable version and recorded in `Cargo.lock`. Never use pre-release versions (`alpha`, `beta`, `rc`, `nightly`, `canary`) or open ranges.

## Allow-list (no further approval needed)

| Crate | Use |
| --- | --- |
| `serde` | Serialisation derives |
| `serde_json` | JSON files and JSON Lines output |
| `toml` | Configuration files |
| `clap` | Command-line parsing |
| `sha2` | SHA-256 hashing and verification |
| `thiserror` | Typed errors |
| `ulid` | Job identifiers |
| `chd` | CHD disc image reading |

Dev-only: `proptest`, `tempfile`.

## Everything else

- Any other crate, build tool, system library or toolchain component is a blocker that needs maintainer approval before it is added. Record the request with: purpose, alternatives, licence, maintenance status, size, and `unsafe`/build-script use.
- Licences must be compatible with ADR-0001; no GPL, LGPL or AGPL code linked. `cargo-deny` enforces the allow-list once configured.
- Do not enable features beyond what is needed; prefer `default-features = false` where practical.
- Dependency updates are separate commits with a reviewed changelog and a green test run.
- Docker images and tool downloads are also pinned (fixed tag or digest, SHA-256 verified); never `latest`.
- Third-party components shipped with the app are listed in `THIRD_PARTY_NOTICES.md`.
