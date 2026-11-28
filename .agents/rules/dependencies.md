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

## Approved for one crate only

| Crate | Pin | Allowed in | Use |
| --- | --- | --- | --- |
| `slint`, `slint-build` | `=1.19.1` | `reforge-app` | Desktop launcher UI (EPIC-008) |
| `i-slint-backend-testing` (dev) | `=1.19.1` | `reforge-app` | Headless UI tests |
| `minisign-verify` | `=0.3.0` | `reforge-core` | Verify signed launcher updates (EPIC-023); MIT, no dependencies |

Slint is GPL-3.0 here. ADR-0001 rule 2 is the only exception to the copyleft rule below: it covers `reforge-app` and Slint's own crates, which makes `reforge-app` GPL-3.0-only. No other crate may depend on them, and `deny.toml` grants the exception per crate, never globally.

## Everything else

- Any other crate, build tool, system library or toolchain component is a blocker that needs maintainer approval before it is added. Record the request with: purpose, alternatives, licence, maintenance status, size, and `unsafe`/build-script use.
- Licences must be compatible with ADR-0001; no GPL, LGPL or AGPL code linked, except the one-crate Slint exception above. `cargo-deny` enforces the allow-list once configured.
- Do not enable features beyond what is needed; prefer `default-features = false` where practical.
- Dependency updates are separate commits with a reviewed changelog and a green test run.
- Docker images and tool downloads are also pinned (fixed tag or digest, SHA-256 verified); never `latest`.
- Third-party components shipped with the app are listed in `THIRD_PARTY_NOTICES.md`.
