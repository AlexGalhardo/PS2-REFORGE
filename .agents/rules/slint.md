# Slint

- `reforgeon-app` is created only after the GUI design gate: three design directions presented, maintainers chose, tokens and screens consolidated in `docs/design/`.
- The GUI contains no business logic: it calls `reforgeon-core` and renders state. The CLI must be able to do everything the GUI does.
- Slint is used under its GPLv3 option, so the desktop app is distributed under GPL-3.0 (ADR-0001). Never use the Royalty-free option or add Slint-dependent code to the permissive crates.
- Reusable components follow the design system tokens (typography, colours, spacing, radii, motion); no hard-coded visual values in screens.
- Every interactive element is reachable by keyboard and gamepad with a visible focus state; define empty, error, loading and disabled states.
- Game and job states use the canonical names from `docs/sdds/000-shared-definitions.md`, with the one exception its section 3.1 defines.
- UI text goes through the localisation mechanism; no string literals in logic.
- Long work runs as a job off the UI thread; the UI shows progress and offers cancel.
- Verify with a real run and a screenshot or a UI test; a mock is not evidence.
