# Slint for a game launcher

Sources: Slint repository files at master `02bb0be28ad031bb84240ae752561f508e1e18e4`, consulted 2026-11-28. Nothing was cloned, built or run. Licence statements are inferences, not legal advice.

Evidence classes: verified fact / developer claim / inference / hypothesis.

## Summary

- Slint 1.19.1 (2026-11-24) is the current stable release; roughly one minor every 2-3 months plus patches (verified fact; cadence inferred from tags; high confidence).
- Triple licence: Royalty-free 2.0, GPLv3, Commercial. GitHub reports `NOASSERTION` because `LICENSE.md` is custom (verified fact; high).
- A GPL-3.0-or-later project can use Slint under GPLv3 straightforwardly; the combined work is GPL (inference; medium-high).
- GPL code in the same binary (PCSX2 parts, the PS2Recomp runtime) likely forces the GPLv3 option, since Royalty-free carries extra restrictions (inference; Slint does not state this).
- No native gamepad support (issue #12854 open): map `gilrs` to key/focus events manually (issue state verified; workaround is inference).
- wgpu texture import exists behind `unstable-wgpu-29/30` (API may change); embedding a game viewport as an `Image` is untested inference.
- Available: virtualised `ListView`, AccessKit, gettext i18n, live preview, testing backend, embedded MCP (debug only), Figma-to-Slint plugin.
- Not verified: `GridView` at scale, Steam Deck/TV-style focus handling, theming tokens, wgpu API stability.

## 1. Version and cadence

- Claim: current stable is 1.19.1.
  Class: verified fact | Confidence: high
  Source: <https://github.com/slint-ui/slint/releases> @ v1.19.1, consulted 2026-11-28
  Evidence: 1.19.1 (2026-11-24), 1.19.0 (2026-11-16), 1.18.1 (2026-09-21), 1.18.0 (2026-09-16), 1.17.1 (2026-07-07), 1.17.0 (2026-06-24). Repository pushed 2026-11-27, 24.7k stars. A docs example already says `~1.20`, so master is heading to 1.20.
  Limits: cadence inferred from tags.

## 2. Licence options

- Claim: licence options as written today.
  Class: verified fact | Confidence: high
  Source: `LICENSE.md`, `FAQ.md`, `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` @ master `02bb0be`
  Limits: GitHub reports SPDX `NOASSERTION`; the Commercial licence text was not read.

Decisive clauses (verbatim):

- `LICENSE.md`: "You can use the Slint framework under ***any*** of the following licenses, at your choice: 1. Royalty-free License - Permits use in proprietary desktop, mobile, and web applications at no cost. Use in embedded systems is excluded. 2. GNU GPLv3 - Permits use in open source software under GPL-compatible terms, at no cost, for desktop, mobile, and web applications, as well as for embedded systems. 3. Commercial license."
- `LICENSE.md`: "Do you want to build an open-source application? Use Slint for free under the GPLv3 on any platform; your own files can stay MIT or Apache-2.0."
- FAQ: "While your software modules can remain under the MIT-license, the work as a whole must be licensed under the GPL."
- FAQ: "... the combined product you distribute is licensed one of two ways: Open-source the whole product? Use the GPLv3. ... Want your own terms instead? Use the Royalty-free or Commercial license."
- Royalty-free 2.0, clause 1: "world-wide, royalty-free, non-exclusive license to use, reproduce, make available, modify, display, perform, distribute the Software as part of a Desktop, Mobile, or Web Application."
- Clause 2 (attribution): show the `AboutSlint` widget in an About screen reachable from the top-level menu (or a splash screen if there is no menu), OR show the Slint attribution badge on a public web page, preferably where binaries are downloaded.
- Clause 3: "does not permit to distribute or make the Software publicly available alone and without integration into an Application"; "does not permit the use of the Software within Embedded Systems"; "does not permit the distribution of Application that exposes the APIs, in part or in total, of the Software"; licence notices may not be removed.
- Contributions: "licensed under the MIT No Attribution license (MIT-0) ... contributors keep full rights".
- Slint states a commitment to keep a Royalty-free licence (developer claim, FAQ / `CONTRIBUTING.md`; not re-read in full).

Implications for the project licence (inference, not legal advice):

| Option | Implication | Note |
| --- | --- | --- |
| GPLv3 | GPL-3.0-or-later project: no attribution duty, no embedded restriction; the whole is GPL | Own files may keep permissive headers, but the distributed whole is GPL |
| Royalty-free 2.0 | A permissive-licensed (MIT/Apache/MPL/LGPL) project may use it with attribution and may itself be open source | Likely incompatible with shipping a combined work that contains GPL-3.0 code; Slint does not state this |
| Commercial | Not assessed | Text not read |

- Clause 3 conflicts with a plugin/mod API that surfaces Slint types to third parties; under GPLv3 the restriction does not apply (inference).
- A dedicated console-like appliance image could be argued to be an "embedded system"; a normal desktop install is "one application among many" per the FAQ. Ask Slint before shipping such an image (inference).
- Contributors keep copyright; a later licence change needs contributor agreement unless a CLA exists (inference).
- Full compatibility matrix: see `licensing.md`.

## 3. Capabilities for a launcher

Verified from repository files unless noted.

| Area | What exists | Class / limits |
| --- | --- | --- |
| Renderers | femtovg (default), Skia (`renderer-skia`, `-opengl`, `-vulkan`, `-software`), software, femtovg-wgpu, a vello-on-wgpu entry. Backends: winit (default), Qt, linuxkms, android-activity, testing. Runtime choice via `SLINT_BACKEND` | verified fact |
| wgpu embedding | Features `unstable-wgpu-29` and `unstable-wgpu-30`, named "unstable". `examples/wgpu_texture` imports a wgpu texture into a `slint::Image` via `set_rendering_notifier`. A game viewport could be a wgpu render target shown in an `Image` | existence: verified fact; use here: inference, untested |
| Gamepad / focus | No native support; issue #12854 "Gamepad Input Events" open. Map `gilrs` to key events/focus actions | issue state: verified fact (search 2026-11-28); mapping: inference |
| Accessibility | Cargo feature `accessibility` (OS accessibility tree) | verified fact |
| i18n | `gettext` feature, `@tr()`, `tools/tr-extractor` | verified fact |
| Lists / grids | Docs say `ListView` instantiates only visible elements ("stable performance with a practically unlimited number of items"); 1.19.1 fixed `ListView` bugs with rows of different heights | docs: developer claim; changelog fix: verified fact. `GridView` not examined |
| Theming | `Palette` and globals exist | not studied |
| Live preview | `live-preview` feature (dev only) plus LSP/viewer tools | verified fact |
| Testing | `i-slint-backend-testing` crate, `system-testing` feature (`SLINT_TEST_SERVER`), embedded `mcp` feature (HTTP server on `SLINT_MCP_PORT`, debug only), Python `Window.take_snapshot()` added in 1.19.1 | verified fact |
| AI plugins | `ai-plugins/` directory (Claude/Codex/Cursor plugins, skills, MCP, `slint-preview`); the 1.19.1 changelog says the agent can compile and render Slint code and review a screenshot | changelog: developer claim |
| Figma | `tools/figma-inspector`: Figma plugin "Figma to Slint" (preview, Copy Slint, Export ZIP, Dev Mode snippets; "All conversion and preview processing runs offline"; optional variables-to-globals). Also `tools/figma_import` | existence: verified fact; "offline": developer claim |

Security notes on the embedded MCP and the Figma plugin: see `security.md`. Design-tool alternatives: see `figcraft.md`.

## 4. Limitations

- Gamepad and TV/Steam Deck-style focus navigation are work to be done in the project (no native support; focus behaviour not studied).
- The wgpu API is explicitly "unstable"; pin the exact Slint version.
- Large cover-art grid performance was not measured; `GridView` not examined.
- Royalty-free 2.0 requires attribution, forbids embedded use and exposing Slint APIs, and constrains the project licence if GPL code is bundled.
- Commercial licence text not read; SPDX `NOASSERTION` on GitHub defeats automatic licence scanners (see `licensing.md`).

## Open inconsistencies

- None internal. Note that GitHub reports `NOASSERTION` while `LICENSE.md` describes three options; SPDX tooling will not classify Slint correctly.

## Not verified

- Gamepad workaround details; Steam Deck/TV focus behaviour; `GridView` at scale.
- Commercial licence text; whether Royalty-free is compatible with GPL code in the same binary (inference only).
- Theming tokens (`Palette`/globals exist, not studied).
- wgpu API stability; the Royalty-free pledge was not re-read in full.
