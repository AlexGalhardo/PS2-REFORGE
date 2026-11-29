# Clean Windows profile check

## Summary

- A manual check for EPIC-029 `TASK-584`: a fresh Windows profile, the release archive, no settings, and no terminal. The goal is to reach a built game with the launcher alone.
- Target: Windows 11 x64. It is done by a person. Nobody ticks a box for you, and no program does. Every box is empty until you have done the step and looked at the result.
- **Today the goal cannot be reached without a terminal.** Two steps are not available yet (section 3). The file says so at each place, so that the result is honest. Run the steps that exist, write down where you had to stop, and do not call the check passed.
- Do not write a game's name, serial, hash, file name or disc text, and no path that holds your own name. Write what you saw and numbers.
- It does not say that any game works. The play itself is the [play-session checklist](../testing/play-session-checklist.md).

## 1. What you need

- A new standard Windows account, or a clean virtual machine, on Windows 11 x64. Not your daily profile, and never one that holds your real REFORGEON data.
- The release archive `reforgeon-X.Y.Z-windows-x64-portable.zip` and the file `SHA256SUMS` from the release page (`docs/release/platforms.md`). Replace `X.Y.Z` with the version under test.
- A disc image of a game you own, copied to that profile. REFORGEON reads it and does not change it.
- A controller, plugged in.
- A network connection for the engine download (section 3, step 3.2).

## 2. Warning about your real data

A new launcher version that starts with the normal data folder can migrate old data (`crates/reforgeon-core/src/data_dir.rs`, top of the file; `docs/release/rename-migration-check.md`, Summary). A clean profile has no old data, so there is nothing to migrate. **Do this check only in the clean profile.** If you ever start the new version in your own profile, back up the whole data folder first, with the launcher closed.

## 3. What is not available yet

Checked against the code at commit `452f148`.

| Missing | Task | Effect on this check |
| --- | --- | --- |
| A button to prepare the engine, and the consent dialog before the download. The Engine screen says "there is no Prepare button yet" (`crates/reforgeon-app/ui/screens/engine.slint`) | `TASK-483` of EPIC-025 | Step 3.2 cannot be done in the launcher. It needs the command line. Write "needed a terminal" |
| The Home screen with one Build button, and the file chooser and drop of a disc image | `TASK-482`, `TASK-485`, `TASK-487` of EPIC-025 | Step 4.1 uses the Library and a typed path |

Other facts checked in the code: the engine default needs no setting (`crates/reforgeon-core/tests/engine_default.rs`, `TASK-471`), and the game page has a **Build** and a **Play** button (`crates/reforgeon-app/ui/screens/detail.slint`).

## 4. Check

### 4.1 Archive and start

| Step | What you do | What must be seen | If it fails, write down | Box |
| --- | --- | --- | --- | --- |
| 1.1 | Sign in to the clean profile. Check that `%LOCALAPPDATA%` has no folder named `reforgeon` and no folder of the old name (see `docs/release/rename-migration-check.md`) | Neither folder is there | Which folder was there. Stop: the profile is not clean | [ ] |
| 1.2 | Copy the zip and `SHA256SUMS` to a folder you made. Open PowerShell there and run `Get-FileHash .\reforgeon-X.Y.Z-windows-x64-portable.zip` (this is only a check of the file) | The hash equals the line for this file in `SHA256SUMS` | Equal or not equal. Do not write the hash | [ ] |
| 1.3 | In Explorer, right-click the zip, Extract All | A folder with `reforgeon-app.exe`, `reforgeon.exe`, `README-PORTABLE.txt`, licence files and `MANIFEST.json` (`docs/release/installer.md`, the file table) | Which of these is missing | [ ] |
| 1.4 | Double-click `reforgeon-app.exe` | Windows may warn that the program is unsigned (`docs/release/platforms.md`: unsigned). Choose "More info", then "Run anyway". The launcher opens | Whether a warning appeared and its words; whether the launcher opened | [ ] |
| 1.5 | Write down the version: Settings, the About box | The version equals `X.Y.Z` | The version shown | [ ] |
| 1.6 | Open Settings and look at every setting | You changed nothing and have no saved setting. The values are the defaults | Anything you had to change | [ ] |
| 1.7 | Close the launcher, then open it again | It opens with no message about missing settings and no error | The message, word for word | [ ] |

### 4.2 Engine

| Step | What you do | What must be seen | If it fails, write down | Box |
| --- | --- | --- | --- | --- |
| 2.1 | Open the Engine screen | It shows a reference and a state. It does not say "No engine is pinned yet", and it needs no setting from you | The words shown | [ ] |
| 2.2 | Write down the engine reference and the state | State: not prepared yet | The state shown | [ ] |

### 4.3 Prepare the engine (not available yet in the launcher, `TASK-483`)

| Step | What you do | What must be seen | If it fails, write down | Box |
| --- | --- | --- | --- | --- |
| 3.1 | Look for a Prepare button on the Engine screen | **Expected today: there is none.** If one exists in the version under test, use it and go to 3.3 | Whether a button exists | [ ] |
| 3.2 | Only if there was no button: open the terminal, in the folder of the archive, and run `reforgeon.exe engine prepare` once. It downloads the toolchain and needs the network | The command ends with no error. Write "needed a terminal" in the results | The error code printed, if any, and how long it took | [ ] |
| 3.3 | Open the Engine screen again | The state says prepared and the tools are present | The words shown | [ ] |

### 4.4 Add the disc and build, with no terminal

| Step | What you do | What must be seen | If it fails, write down | Box |
| --- | --- | --- | --- | --- |
| 4.1 | In the Library choose "Add disc", type or paste the path of your image, and confirm (a chooser is not available yet, `TASK-485`, `TASK-487`) | The game appears in the Library. Your image file is not changed | The message shown, word for word | [ ] |
| 4.2 | Open the game page. Click **Build** | A progress shows. It ends without an error | How long it took in minutes; the error text; whether the launcher stayed open | [ ] |
| 4.3 | When the build ends, look at the game page | The game has a built state. **Play** can be clicked | The state word shown; the reason line under the buttons, if **Play** is grey | [ ] |
| 4.4 | Did any step from 4.1 to 4.3 need a terminal? | Answer no | Which step needed it, and why | [ ] |

### 4.5 Hand over to the play session

| Step | What you do | What must be seen | If it fails, write down | Box |
| --- | --- | --- | --- | --- |
| 5.1 | Click **Play** and look at the game window for 30 seconds | A window opens and shows a picture. Nothing more is judged here | What you saw | [ ] |
| 5.2 | Click **Stop**, then close the launcher | The game ends, and no `ps2run.exe` or `reforgeon-app.exe` is left in Task Manager | Yes or no | [ ] |
| 5.3 | Go on with the [play-session checklist](../testing/play-session-checklist.md) | That file has its own boxes | | [ ] |

## 5. Results

Keep this outside the repository, or add it to a report that holds only these items.

| Item | Your answer |
| --- | --- |
| Date |  |
| Windows version and build |  |
| Release version under test |  |
| Archive hash equal to `SHA256SUMS` (yes or no) |  |
| Engine reference |  |
| Warning on first start (yes or no, and its words) |  |
| Steps that needed a terminal (the step numbers) |  |
| Time to prepare the engine, in minutes |  |
| Time to build, in minutes |  |
| Steps passed and steps failed (the numbers) |  |
| Anything else you saw |  |
| Your decision (the maintainer writes it) |  |

`TASK-584` stays open until a person has run this check. A check where a terminal was needed is a result to report, not a pass.
