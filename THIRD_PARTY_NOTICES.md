# Third-party notices

This file lists third-party material that is **distributed with** this project, and the notices its licences require.

## Distributed third-party code

No third-party source code, tables or assets are copied into the repository. The Rust crates below are dependencies resolved from crates.io and compiled into the project's binaries. The list is the normal (non-development) dependency graph of the workspace as of the last integration, produced with `cargo tree --workspace -e normal`; licences are enforced by `cargo deny` (`deny.toml`). The licence texts these licences require in binary distributions are bundled with release artefacts when a release is prepared; no release exists yet.

| Crate | Version | Licence | Used by |
| --- | --- | --- | --- |
| `chd` | 0.4.0 | BSD-3-Clause | `reforge-disc` (CHD reading) |
| `sha2` | 0.11.2 | MIT OR Apache-2.0 | `reforge-disc`, `reforge-engine`, `reforge-analysis` |
| `serde`, `serde_core`, `serde_derive` | 1.0.229 | MIT OR Apache-2.0 | `reforge-cli`, `reforge-core`, `reforge-engine`, `reforge-analysis` |
| `serde_json` | 1.0.154 | MIT OR Apache-2.0 | `reforge-cli`, `reforge-core`, `reforge-engine`, `reforge-analysis` |
| `toml` | 1.2.3 | MIT OR Apache-2.0 | `reforge-core` (configuration files), `reforge-engine` (pin files) |
| `ulid` | 3.0.0 | MIT | `reforge-core` (job identifiers) |
| `winnow` | 1.0.5 | MIT | through `toml` |
| `toml_parser`, `toml_datetime`, `toml_writer`, `serde_spanned` | 1.1.7, 1.1.3, 1.2.0, 1.1.3 | MIT OR Apache-2.0 | through `toml` |
| `rand`, `rand_core`, `chacha20`, `getrandom` | 0.10.4, 0.10.1, 0.10.2, 0.4.3 | MIT OR Apache-2.0 | through `ulid` |
| `zlib-rs` | 0.6.9 | Zlib | through `chd` |
| `claxon` | 0.4.3 | Apache-2.0 | through `chd` |
| `lzma-rust2` | 0.22.0 | Apache-2.0 | through `chd` |
| `zrip`, `zrip-core`, `zrip-decode`, `zrip-encode` | 0.8.30, 0.14.5, 0.8.23, 0.10.7 | MIT | through `chd` |
| `zmij` | 1.0.23 | MIT | through `serde_json` |
| `zerocopy`, `zerocopy-derive` | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | through `chd` |
| `byteorder`, `memchr` | 1.5.0, 2.8.3 | Unlicense OR MIT | transitive |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | build-time, through `serde_derive` |
| `arrayvec`, `bitreader`, `block-buffer`, `cfg-if`, `cpufeatures`, `crc`, `crc-catalog`, `crypto-common`, `digest`, `fearless_simd`, `flate2`, `hybrid-array`, `itoa`, `num-derive`, `num-traits`, `proc-macro2`, `quote`, `syn`, `text_io`, `typenum` | see `Cargo.lock` | MIT OR Apache-2.0 | transitive |

New dependencies are added to this table in the commit that integrates them.

## Not distributed

The following are used or studied during development and are **not** part of this repository or of any release:

- Reference projects read for design and behaviour. See [`docs/references.md`](docs/references.md) for the inventory, licences and the integration decision for each.
- Development tools installed locally by contributors (for example Ghidra and its Emotion Engine extension, both Apache-2.0).
- An emulator run as a separate program to serve as a test oracle.

## Never distributed

Disc images, BIOS dumps, firmware, encryption keys, game assets and recompiled game binaries are never part of this repository or of any release. Users supply their own legally obtained copies, and recompilation happens on their own machine.

## Trademarks

PlayStation and PS2 are trademarks of Sony Interactive Entertainment. Game titles are trademarks of their respective owners. This project is not affiliated with or endorsed by Sony or any game publisher.
