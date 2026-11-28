# Licensing and provenance

Source of truth: `docs/adrs/0001-project-license.md`. Not legal advice.

- Own crates are `MIT OR Apache-2.0`; the desktop app is distributed under GPL-3.0 because of Slint's GPLv3 option.
- Do not link, copy, port or translate third-party GPL, LGPL or AGPL code. Translating to Rust does not remove licence obligations.
- Copyleft sources (PCSX2 and similar) may be read only for test, oracle and audit work; what that work produces is observations of behaviour, not code. Implementations work from hardware specifications and permissive sources.
- No code without an explicit licence, no proprietary or leaked code.
- Before reusing any permissive code, audit the exact commit for copyleft content and record the decision (dependency, process, fork, contribution, independent implementation, or discard) in `docs/references.md`.
- Never distribute disc images, BIOS, firmware, keys, game assets, generated game code or recompiled binaries.
- Keep permissive and copyleft reference trees separate locally so the provenance rule can be checked.
- New files carry the licence headers the project adopts; fork files keep upstream headers.
- Update `THIRD_PARTY_NOTICES.md` whenever a third-party component is shipped.
- AI-assisted contributions are allowed with disclosure in the PR and human review.
