# Licensing

## Summary

The project's own crates are dual-licensed under `MIT OR Apache-2.0`, at your option. The desktop application, once it exists, is distributed under GPL-3.0 because it links Slint under Slint's GPLv3 option. The decision and its rationale are in [ADR-0001](docs/adrs/0001-project-license.md). This is not legal advice.

## Crates

Every crate in this workspace is licensed under either of:

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
- MIT license ([`LICENSE-MIT`](LICENSE-MIT))

Copyright 2026 PS2-REFORGE contributors.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the project by you, as defined in the Apache-2.0 licence, shall be dual-licensed as above, without any additional terms or conditions.

## Desktop application

The desktop application (`reforge-app`, planned and not yet created) is distributed under GPL-3.0; the full text is in [`LICENSE-GPL-3.0`](LICENSE-GPL-3.0). Only the distributed application is affected; the crates it depends on stay under `MIT OR Apache-2.0`.

## Provenance

No third-party GPL, LGPL or AGPL code is linked into or copied into the crates. Copyleft sources may be read only for test, oracle and audit work. See ADR-0001 and [CONTRIBUTING.md](CONTRIBUTING.md).

## Third-party material

Third-party components distributed with the project are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md). Nothing proprietary (disc images, BIOS, firmware, keys, game assets, recompiled game binaries) is ever distributed.

Credits for the open source projects used or studied are in [`CREDITS.md`](CREDITS.md).
