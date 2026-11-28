# The `development/` folder

- `development/` is local and git-ignored. It holds private working notes (state, questions, research drafts, briefs, spikes). It is never committed or uploaded.
- Private notes may be written in Portuguese; everything public (`docs/`, code, commits, issues) is English.
- Public documents never link to or quote `development/` files. Conclusions are consolidated into `docs/` first, and public docs call decisions "project decisions".
- The state file `development/STATE.md` is the recovery point: keep it current (see `orchestration.md`). It contains no secrets and no game content.
- Do not store proprietary content, game dumps, BIOS or credentials there either.
- Plans and anything that must be versioned go to `docs/`, not here.
- Spike code that touches local games lives under `spikes/local/` (ignored), never in a versioned path.
