# Third-party notices

This file lists third-party material that is **distributed with** this project, and the notices its licences require.

## Distributed third-party code

No third-party source code, tables or assets are copied into the repository. The Rust crates below are dependencies resolved from crates.io and compiled into the project's binaries. The list is the normal (non-development) dependency graph of the workspace as of the last integration, produced with `cargo tree --workspace -e normal`; licences are enforced by `cargo deny` (`deny.toml`). The release check `tools/release/check_notices.py` fails when a crate of the release dependency graph is missing from this table or its licence expression differs from `cargo metadata`; the SBOM of a release lists every component.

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
| `bumpalo`, `futures-core`, `futures-task`, `futures-util`, `hashbrown`, `js-sys`, `libc`, `wasm-bindgen`, `wasm-bindgen-macro`, `wasm-bindgen-macro-support`, `wasm-bindgen-shared`, `web-time` | 3.20.4, 0.3.34, 0.3.34, 0.3.34, 0.17.2, 0.3.107, 0.2.191, 0.2.130, 0.2.130, 0.2.130, 0.2.130, 1.1.0 | MIT OR Apache-2.0 | transitive (some are target-specific and appear in the dependency metadata for other platforms) |
| `equivalent`, `indexmap`, `pin-project-lite` | 1.0.3, 2.14.2, 0.2.18 | Apache-2.0 OR MIT | transitive |
| `slab` | 0.4.12 | MIT | transitive |
| `r-efi` | 6.0.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later | transitive, Windows UEFI types; used under the MIT option, no LGPL terms are relied on |
| `arrayvec`, `bitreader`, `block-buffer`, `cfg-if`, `cpufeatures`, `crc`, `crc-catalog`, `crypto-common`, `digest`, `fearless_simd`, `flate2`, `hybrid-array`, `itoa`, `num-derive`, `num-traits`, `proc-macro2`, `quote`, `syn`, `text_io`, `typenum` | see `Cargo.lock` | MIT OR Apache-2.0 | transitive |

New dependencies are added to this table in the commit that integrates them.

## Slint (desktop application)

The desktop application `reforge-app` uses Slint under its **GPL-3.0-only** option, not the royalty-free or the commercial one (ADR-0001). The application is therefore distributed under GPL-3.0; the full text is [`LICENSE-GPL-3.0`](LICENSE-GPL-3.0) and is part of every archive. The versions, the licence choice and the licence families of the Slint stack are in the section "Distributed with the desktop application" below; the release check `check_notices.py` fails while a crate of the release graph is missing from the table above. The own crates stay `MIT OR Apache-2.0`.

## Distributed with the desktop application (`reforge-app`, EPIC-008)

The desktop application `reforge-app` is distributed as a whole under `GPL-3.0-only` (ADR-0001 rule 2, ADR-0010). The command-line crates and the library crates stay `MIT OR Apache-2.0` and do not depend on it.

| Component | Version | Licence | Notes |
| --- | --- | --- | --- |
| Slint (`slint`, `slint-build`, `slint-macros`, `i-slint-*`) | 1.19.1 (exact pin) | Used under the **GPL-3.0-only** option of `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` | The Royalty-free and commercial options are not used. Corresponding source: this repository. The application shows this notice and the source link in its About view. |
| Inter (Regular, Medium, SemiBold) | 4.1 | SIL Open Font License 1.1 | Copyright (c) 2016 The Inter Project Authors. Files in `crates/reforge-app/ui/fonts/`, licence text in `Inter-LICENSE.txt` there. Source: `https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip` (SHA-256 of the archive `9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e`); files `extras/ttf/Inter-Regular.ttf` (`40d692fce188e4471e2b3cba937be967878f631ad3ebbbdcd587687c7ebe0c82`), `Inter-Medium.ttf` (`97ad806f526e41546d46365bb3a393145f75b7b1568913db74549ad8b8dba872`), `Inter-SemiBold.ttf` (`78a843fade9d4612a5567302fb595b56976eb5fcebf4fea5a5912d638bafcde3`). |
| Liberation Mono (Regular) | 2.1.5 | SIL Open Font License 1.1 | Copyright (c) 2010 Google Corporation with Reserved Font Arimo, Tinos and Cousine; Copyright (c) 2012 Red Hat, Inc. with Reserved Font Name Liberation. File `LiberationMono-Regular.ttf` (`f2b83c763e8afd21709333370bed4774337fae82267937e2b5aea7e2fbd922c1`), licence text in `Liberation-LICENSE.txt`. Source: `https://github.com/liberationfonts/liberation-fonts/files/7261482/liberation-fonts-ttf-2.1.5.tar.gz`, the archive linked from the 2.1.5 release page (SHA-256 `7191c669bf38899f73a2094ed00f7b800553364f90e2637010a69c0e268f25d0`). |

The fonts are data bundled into the binary, not linked code. They are not modified and are not sold on their own.

Licence families that the Slint window, font, rendering and accessibility stack adds to the normal dependency graph of `reforge-app` (355 crates other than the workspace's own, Windows target, `cargo tree -p reforge-app -e normal --prefix none | sort -u`): `MIT`, `Apache-2.0` and their combinations (the large majority), `Unicode-3.0` (25), `Zlib` and `Zlib OR ...` combinations, `BSD-3-Clause` and `BSD-2-Clause` (alone or in `OR` expressions), `BSL-1.0` (`clipboard-win`, `error-code`; Windows clipboard), `ISC` (`libloading`), `Unlicense OR MIT`, `CC0-1.0 OR Apache-2.0` (`imgref`) and `0BSD OR MIT OR Apache-2.0` (`adler2`). `deny.toml` allows `GPL-3.0-only` for `reforge-app` and the Slint crates only, and carries a reviewed ignore list for six "unmaintained" advisories of crates that only Slint's stack pulls in.

## Bundled fonts

The desktop application embeds two fonts in its binary (EPIC-008 `TASK-213`), so they have no separate file in the archive. Both are under the SIL Open Font License 1.1. The texts below are the licence files of the upstream projects, read on 2026-11-28; tabs and trailing spaces were removed so the file passes the markdown lint, and nothing else was changed.

### Inter

Source: <https://github.com/rsms/inter> (licence file `LICENSE.txt`, release 4.1).

```text
Copyright (c) 2016 The Inter Project Authors (https://github.com/rsms/inter)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL

-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION AND CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

### Liberation Mono

Source: <https://github.com/liberationfonts/liberation-fonts> (licence file `LICENSE`, release 2.1.5).

```text
Digitized data copyright (c) 2010 Google Corporation
    with Reserved Font Arimo, Tinos and Cousine.
Copyright (c) 2012 Red Hat, Inc.
    with Reserved Font Name Liberation.

This Font Software is licensed under the SIL Open Font License,
Version 1.1.

This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL

SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007

PREAMBLE The goals of the Open Font License (OFL) are to stimulate
worldwide development of collaborative font projects, to support the font
creation efforts of academic and linguistic communities, and to provide
a free and open framework in which fonts may be shared and improved in
partnership with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves.
The fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works.  The fonts and derivatives,
however, cannot be released under any other type of license.  The
requirement for fonts to remain under this license does not apply to
any document created using the fonts or their derivatives.



DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such.
This may include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components
as distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting ? in part or in whole ?
any of the components of the Original Version, by changing formats or
by porting the Font Software to a new environment.

"Author" refers to any designer, engineer, programmer, technical writer
or other person who contributed to the Font Software.


PERMISSION & CONDITIONS

Permission is hereby granted, free of charge, to any person obtaining a
copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,in
   Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
   redistributed and/or sold with any software, provided that each copy
   contains the above copyright notice and this license. These can be
   included either as stand-alone text files, human-readable headers or
   in the appropriate machine-readable metadata fields within text or
   binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
   Name(s) unless explicit written permission is granted by the
   corresponding Copyright Holder. This restriction only applies to the
   primary font name as presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
   Software shall not be used to promote, endorse or advertise any
   Modified Version, except to acknowledge the contribution(s) of the
   Copyright Holder(s) and the Author(s) or with their explicit written
   permission.

5) The Font Software, modified or unmodified, in part or in whole, must
   be distributed entirely under this license, and must not be distributed
   under any other license. The requirement for fonts to remain under
   this license does not apply to any document created using the Font
   Software.



TERMINATION
This license becomes null and void if any of the above conditions are not met.



DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT.  IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM OTHER
DEALINGS IN THE FONT SOFTWARE.
```

## Downloaded, not distributed

The engine snapshot and its toolchain are downloaded on the user's machine when `reforge engine prepare` runs, and every archive is verified by SHA-256 before use (ADR-0005). They are **not** part of any release archive of this project and nothing of them is redistributed: the engine snapshot (the maintained fork of the MIT-licensed C++ recompiler) and nine toolchain archives: llvm-mingw, CMake, Ninja, Python, MinGit, BusyBox, wgpu-native, SDL2 and DXC. Because nothing GPL-2.0 (MinGit, BusyBox) is distributed, no source offer for it is made; the release content check refuses these names by design.

Pending EPIC-016: the attribution and licence text of the engine fork and the exact pinned versions of the nine archives are written by that epic. This section is replaced by that notice text when it is integrated.

## Source

The corresponding source of every binary in a release archive is the repository at the tag the archive was built from, `https://github.com/AlexGalhardo/PS2-REFORGE`. `README-PORTABLE.txt` in the archive names the tag and the commit. The tag of a published release is never moved or deleted.

## Not distributed

The following are used or studied during development and are **not** part of this repository or of any release:

- Reference projects read for design and behaviour. See [`docs/references.md`](docs/references.md) for the inventory, licences and the integration decision for each.
- Development tools installed locally by contributors (for example Ghidra and its Emotion Engine extension, both Apache-2.0).
- An emulator run as a separate program to serve as a test oracle.

## Never distributed

Disc images, BIOS dumps, firmware, encryption keys, game assets and recompiled game binaries are never part of this repository or of any release. Users supply their own legally obtained copies, and recompilation happens on their own machine.

## Trademarks

PlayStation and PS2 are trademarks of Sony Interactive Entertainment. Game titles are trademarks of their respective owners. This project is not affiliated with or endorsed by Sony or any game publisher.
