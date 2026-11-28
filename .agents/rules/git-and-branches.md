# Git and branches

- `main` is protected. Work enters through `release/vX.Y.Z`; there is one active release branch with a PR at a time.
- Branch names: `epic/NNN-description` for epics, `fix/BUG-NNN-description` for bugs. Branch from the active release branch.
- One worktree per senior under `worktrees/` (local, ignored). A senior never touches another worktree.
- Only the orchestrator integrates and pushes. Seniors and specialists never push, merge, tag or open PRs.
- No force push. Never discard local changes (`reset --hard`, `checkout -- .`, `stash`, `clean -fd`) without the maintainer's explicit request.
- Check `git status` and the current branch before switching branches or starting work.
- History is linear: rebase or squash per the release policy; no merge commits inside a release branch.
- Stage explicit paths; never `git add -A` blindly. Never commit local-only folders, secrets, build outputs or generated game code.
- The release branch size is capped (about 90 commits, configurable; check the current platform limit) so reviews stay possible.
- Verify the remote state after a push; do not assume it.
