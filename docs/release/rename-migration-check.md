# Check of the data directory migration (EPIC-028 TASK-567)

## Summary

- A manual check, done by the maintainer on a machine that already has a real data directory from a version before the rename. No test can stand in for it: the automated tests use temporary directories only and never touch the real one.
- The new build renames the folder `ps2-reforge` to `reforgeon` on the first start of a command or of the launcher. It never copies and never deletes. This check proves that the library, the settings and the saves are all still there afterwards.
- Nobody else runs this check. An agent must not run any program against the real data directory.
- Outcome: sign the table in section 5. Until it is signed, EPIC-028 acceptance criterion AC-7 is open.

## 1. Before you start

1. Close the launcher, any running game and any running command, above all those of the **old** version. An old launcher that is open but idle cannot be detected, and it would create a new, empty `ps2-reforge` folder.
2. Find the real data directory: on Windows `%LOCALAPPDATA%\ps2-reforge`. It must exist, and `%LOCALAPPDATA%\reforgeon` must not.
3. Copy the whole `ps2-reforge` folder to a safe place outside it (a backup). This is the only safety net: the migration itself keeps everything, but a backup costs nothing.
4. With the **old** version, write down what you see:
   - `reforge library list` (how many games, their states);
   - `reforge config list` (the settings that are not the default);
   - `reforge saves list <serial>` for one game that has saves (names and sizes).
5. Get the new build: the portable archive `reforgeon-X.Y.Z-windows-x64-portable.zip` of the release candidate, extracted to a new folder.

## 2. Steps

| Step | What to do | What you must see |
| --- | --- | --- |
| 1 | Run `reforgeon --version` and `reforgeon --help` in the new folder | The version prints; the folder `ps2-reforge` is still there and `reforgeon` still does not exist (these two options never touch the data) |
| 2 | Run `reforgeon library list` | One line on stderr says the data directory was renamed to reforgeon; the list is the same as the one you wrote down |
| 3 | Look at `%LOCALAPPDATA%` | `reforgeon` exists and `ps2-reforge` does not; no `.reforgeon-migration` file is left inside `reforgeon`, and no `.reforgeon-migration.lock` file next to it |
| 4 | Run `reforgeon config list` | The settings you wrote down are unchanged |
| 5 | Run `reforgeon saves list <serial>` for the game with saves | The same save files and backups as before |
| 6 | Run `reforgeon doctor` | No failure; no check named `legacy-data-dir` (it appears only when both folders exist) |
| 7 | Run `reforgeon engine status`, then `reforgeon engine verify` | If the engine was prepared before, it is still reported as prepared and verification passes. This does not prove that the engine works: neither command sees an old absolute path inside the toolchain. So also run `reforgeon build <serial>` for one game. If the build fails, rename the folder `reforgeon\engine\<12 digits>` to another name, run `reforgeon engine prepare`, build again, and note that this was needed |
| 8 | Start `reforgeon-app.exe` | The library shows the same games; the settings screen shows the same values |
| 9 | If any game image was kept inside the data folder (unusual), run `reforgeon library show <serial>` | The image path points into `reforgeon`, not `ps2-reforge` |
| 10 | Close everything. Set `REFORGE_OFFLINE=1` in a terminal and run `reforgeon library list` | One warning on stderr names the old variable and the new one; the command still works |
| 11 | Run `reforgeon --data-dir <an empty temporary folder> library list` while a `ps2-reforge` folder exists next to it | Nothing is renamed: an explicit directory never migrates the default one |

Step 11 needs a `ps2-reforge` folder again: restore the backup under that name in a **different** temporary location, never on top of the real directory, and point `--data-dir` at a folder beside it named `reforgeon`.

## 3. If something is missing

1. Close every program.
2. Do not delete anything. The backup of section 1 and the migrated folder together hold everything.
3. Write down the step, what you expected and what you saw, and keep the output.
4. Report it to the orchestrator before the release goes ahead.

## 4. Going back to the old version

The old version does not look for `reforgeon`. To return to it, close every program and rename the folder `%LOCALAPPDATA%\reforgeon` back to `ps2-reforge` by hand. The release notes of the renamed version say the same. Paths stored in the library that pointed into the data folder would need the same rename in the file; the usual case has none.

## 5. Sign-off

| Item | Result | Date | Signed |
| --- | --- | --- | --- |
| Steps 1 to 6 as written | | | |
| Steps 7 to 9 as written (engine and launcher) | | | |
| Steps 10 and 11 as written | | | |
| Nothing missing after the migration | | | |

References: [ADR-0019](../adrs/0019-technical-identifiers.md), [EPIC-028](../plans/028-rename-to-reforgeon.md), [SDD-040 section 4.1](../sdds/040-core.md).
