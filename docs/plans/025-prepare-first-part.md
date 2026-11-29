# EPIC-025: Prepare on the Engine screen, the contract of the first part of TASK-483

Status: planned contract, written 2026-11-29 for review (security first, then the interface and translation reviews).
Nothing in it is implemented. Nothing in it says that any part works today, or that a game is playable. Guest
PlayStation 2, target Windows on x86-64.

This file is the one place where the rules of this first part are written in full. The other documents carry short
rows that point here (`025-simple-build-flow.md`, SDD-000, SDD-030, SDD-040, plan 008, FR-DIST-002 and the design
copy files). Where a row and this file differ, this file is wrong and must be fixed.

## 1. What the owner decided and what this contract does with it

| Decision | Answer | Effect here |
| --- | --- | --- |
| D-107 | a | The click in the dialog is a permission for that one download only. It works when downloads are off in the settings, and never in offline mode. The "Allow toolchain download" switch leaves the screen. The core and the specifications change (sections 2 and 9) |
| D-108 | a | In this first part the main button of the dialog says "Download" and the title stays "Download needed". The texts go through the interface and translation reviews (section 7) |
| D-109 | a | The Prepare button goes on the current Engine screen. `TASK-483` moves it later (section 7.1) |
| D-121 | a | Offline mode always wins. Until the script fix is approved, offline preparation is refused. After that it is allowed only when every needed file is fully checked and no request by our code or the scripts is possible (section 5) |
| D-122 | a | The click allows only the files that the dialog showed. If another file is needed, the job stops before any request and asks again with a new list (section 2) |
| D-123 | a | Images on a network drive stay allowed. The specification must stop promising "no connection" for the plan (section 6) |
| D-124 | a | The current space estimate stays and the text says that it can refuse too early. The decoded size of a CHD is a known gap (section 6) |

The settled and open choices of the first draft are listed in section 10. The tasks are in section 8.

## 2. The consent in the core (planned)

### 2.1 Rules

1. One click gives one permission, for one run, for the files the dialog showed and no others.
2. The permission is never stored, never used twice, and never taken from a setting, an environment variable, a
   file or the command line. The core never reads one of them to make a permission.
3. Offline mode always wins. A permission never changes it (section 5).
4. The setting `network.allow_toolchain_download` keeps its documented meaning for `engine prepare`, `build` and
   `run`. A permission does not read it and does not change it. The launcher no longer shows it (D-107).
5. Every check of this section happens before any request of our code. A request counter stays at 0 before the
   click, on every refusal, when the list changes, and in offline mode (the tests of section 8).

### 2.2 Types: the smallest additions

Today `DownloadConsent` has two values and nothing else (SDD-040 section 3.2): it cannot name a list. These are
the additions. Names are proposals for the core task to confirm.

| Type | Content | Rules |
| --- | --- | --- |
| `DownloadConsent` | `NotGiven`, or `Given(DownloadPermit)` | as before, plus the permit |
| `DownloadPermit` | opaque: the purpose, the 32-byte digest of the list (2.3), and the positions of the archives that were shown for download (2.4) | no public constructor; no `Clone`, `Copy`, `Default`, `Serialize` or `Deserialize`; no conversion from a bool, a string or a number; taken by value |
| `EnginePlan` | `need: EngineNeed`, `blocked: Option<DownloadBlock>`, `space: SpaceReport`, `short_of_space: bool`, and the private list that the permit is made from | made by `Core::engine_plan()`; the types `DownloadItem`, `DownloadBlock` and `EngineNeed` are those of `TASK-476`, unchanged |
| `SimplePlan` | gets the same private list | so `simple_build` of `TASK-477` can take a permit from the plan it shows |

Two methods make a permit: `EnginePlan::permit(&self)` and `SimplePlan::permit(&self)`. Each returns
`Option<DownloadConsent>`. It returns `None` when the plan cannot give a consent: when the engine need is not
`Download`, when `blocked` is `OfflineFlag`, when the system is not supported, and when the pin is incomplete (2.5).

Two calls use it: `Core::engine_plan() -> Result<EnginePlan, CoreError>` (synchronous, no disc, worker only) and
`Core::engine_prepare_with(consent: DownloadConsent) -> Result<JobHandle, CoreError>` (job `engine-prepare`, the
same kind, lock and events as `engine_prepare`). `engine_prepare()` keeps its signature and its behaviour.

### 2.3 The digest of the pin (fixed format)

The digest is a SHA-256 over these bytes, in this order. A string is written as its length (4 bytes, big endian)
and then its UTF-8 bytes. A number is written big endian.

1. the label `reforgeon-download-list`, a zero byte, `v1`, a zero byte, and the purpose of the list. The purpose of
   this first part is `engine-prepare`. A digest made for another purpose never matches;
2. the engine kind, the engine commit, and the system key of the toolchain list (`windows`);
3. the number of archives (4 bytes);
4. for each archive, in the order of the list (the snapshot first, then the toolchain archives of the system in the
   order of the pin): the name, the stage (1 byte: 0 `portable`, 1 `setup`), the file name, the full address,
   the SHA-256 of the archive (the 64 hexadecimal characters as text), and the size in bytes (8 bytes).

It covers what the person agreed to fetch and from where. It does not cover the state of the cache.

### 2.4 The state of the cache (defined separately)

The permit also carries the positions, in the order of the list, of the archives that the dialog showed as still to
download (the ones that were not verified in the cache when the plan was made). This is the cache part. It is not
in the digest, and it is the only thing in the permit that depends on the files of the computer.

### 2.5 An incomplete pin never gives a consent

`permit()` returns `None`, and `engine_plan` returns the existing error `RF-ENGINE-008` (the screen then shows the
approved text of key `tools.unknown`), when any archive of the list:

- has no address, or an address whose host cannot be shown, or an address that does not start with `https://`;
- has a size of 0, or a SHA-256 that is not 64 lowercase hexadecimal characters, or an empty name or file name;

or when the pin does not pass its own validation. `engine_prepare_with` refuses the same cases with `RF-ENGINE-008`
before any request, also for a permit that was made earlier.

### 2.6 The checks, in order, all before any request

At the call of `engine_prepare_with` (no job exists yet):

1. a `NotGiven` consent is allowed only for a run that needs no download: the job then runs with the engine's
   `offline` switch on (2.7);
2. a `Given` permit must have the purpose `engine-prepare`;
3. the digest of the list that the core would fetch now must equal the digest in the permit. The core reads
   `engine.kind` and `engine.commit` once for this. A different kind, commit, archive, address, hash, size, stage,
   order or number refuses with `RF-NET-004`, and nothing is queued;
4. the permit must not be used. The core keeps the identifiers of used permits in memory for the life of the
   process, and marks this one used before it queues the job. A second use refuses with `RF-NET-004`;
5. the free space of the volume of the data folder must not be known to be smaller than the estimate
   (`RF-IO-003`, section 6);
6. offline mode (section 5).

In the job, under the engine lock, before the engine is called:

- **Check 7.** the digest is compared again;
- **Check 8.** every archive that is not in the cache part must be fully checked in the cache now (size and SHA-256, the same
   test as the engine's `obtain`). If one is not, the job stops with `RF-NET-004` and the detail "ask again":
   no request is made, no permission is kept, and the front end reads a new plan and shows a new list. This is the
   rule of D-122;
- **Check 9.** an archive that is in the cache part may be fetched, and may also be found in the cache; that is fewer
   downloads than were shown, never more.

The refusals use `RF-NET-004` with fixed details ("the list changed", "the permission was used already", "a file
that was not shown is needed"). No new error code, event or stored field is added (open choice B, section 10).

### 2.7 How the engine is held back

Our own download code runs only behind the engine's `offline` switch (`RunCtx.offline`, SDD-030 section 3):
when it is on, the engine refuses before any fetch. The core sets it as follows.

| Call | `offline` for the engine |
| --- | --- |
| `engine_prepare()`, `engine_verify()`, `build`, `run` (unchanged) | on when the offline flag is set or the setting is false |
| `engine_prepare_with(Given(valid))` | on only for the offline flag; the setting is not read |
| `engine_prepare_with(NotGiven)` | always on |

The engine's refusal is mapped in the core: `RF-NET-001` when the offline flag is on, and `RF-NET-004` when the cause
is a missing or unusable permission. A front end never sees `RF-NET-001` for a reason other than the flag.

One window is left by checks 7 and 8: a file can change between the check and the moment the engine opens it, by a
program of the same user. This is the residual of the same kind as in `simple/plan.rs` (D-068). Whether the engine
also refuses to fetch an archive that is not on the permit is open choice C (section 10).

### 2.8 `Ready` is only a quick size check

`EngineNeed::Ready` means that the engine's quick check found it prepared. That check reads no hash and checks
sizes only. It never allows a download and never gives a permit. The job checks everything again (check 8, and the
engine's own full check). If the job finds that a download is needed that the dialog did not show, it stops with
`RF-NET-004` and the front end reads a new plan. A front end must not skip the plan because it saw `Ready` earlier.

## 3. The download list without a disc image (planned)

`Core::engine_plan()` is the engine part of `simple_plan`, and `simple_plan` calls the same function. The host
reading, the cache test and the types are those of `TASK-476`; nothing is copied.

| Question | Answer in the plan |
| --- | --- |
| each archive, with name, host and size | `EngineNeed::Download { items }`, each `DownloadItem { name, file, host, size_bytes, cached }`. The host is the host of the first request only (section 4) |
| cache state | `DownloadItem.cached`: the file has the size and the SHA-256 of the pin and is not a link |
| total still to download | `remaining_bytes`: the sizes of the items that are not cached |
| space | `space` (estimate with the margin) and `installed_estimate_bytes`; `short_of_space` is true when the free space is known and smaller (the plan returns the list and does not fail, so that the dialog can show both) |
| why it cannot start | `UnsupportedSystem`, `NotConfigured`, `blocked = OfflineFlag`, `short_of_space`, an incomplete pin (`RF-ENGINE-008`) |
| the downloads-off setting | `blocked = Configuration`: it does not stop the run; the permit overrides it (D-107) |

The plan opens no connection of its own. It reads files, hashes the cache (about 361 MB at most), so a front end
calls it from a worker.

## 4. Redirects and hosts: what the dialog can promise

`curl` is started with `--location --max-redirs 5 --proto =https --proto-redir =https`
(`crates/reforgeon-engine/src/prepare.rs`). It follows up to 5 redirects to any host over HTTPS. No code checks the
host of a redirect, and no code enforces that a GitHub file comes from a GitHub server.

- The list shows the host of the **first** request of each archive. It promises nothing about a later host.
- Every text that says that files come from "GitHub's own download servers" is wrong and is replaced (the key
  `consent.hosts`, plan 025 section 6.6 item 2 and the row "Download needed").
- The size of each file is bounded by `--max-filesize` and each file is checked against the SHA-256 of the pin.
  That is what is promised: the file is the one that the pin names, or it is discarded.
- A list of allowed hosts, or a rule that refuses a redirect to another host, is a new owner choice (open choice D).
  This contract does not decide it.

## 5. Offline mode: two stages

Offline mode (`--offline` or `REFORGEON_OFFLINE`) always wins. A permit never overrides it.

### 5.1 The scripts, and why they come first

The engine's set-up scripts can download an archive when a seeded copy is missing or wrong, and a build can also start
the scripts. The adapter fix (written by senior-g, not read here) must give these guarantees. The text below is what
this contract needs from it. If the fix gives less, the stages below do not change.

| Guarantee | What it means |
| --- | --- |
| G1 | The adapter starts a script only after it checked every seeded copy against the pin (size and SHA-256), in the same call. A copy that is missing or wrong stops the run with `RF-ENGINE-002` before the script starts |
| G2 | The scripts started by `prepare` and by `build` are started in a mode in which they do not download an archive. If one would have to, it fails instead. This is tested with a script that tries to |
| G3 | The same holds when offline mode is on, and in the second stage nothing else is needed |
| G4 | The adapter reports one fact, `offline_safe`, that is false until G1 to G3 are proven and approved, and true after (5.3) |
| G5 | The error for a stop by G1 to G3 uses a registered code and never says "offline" unless the flag is on |

What this contract does **not** say: that no process uses the network. Nobody has proven what the tools themselves
do (a compiler, a package tool, the translator set-up). The dialog lists the downloads of REFORGEON that it knows
from its pin, and not every request that a tool could make.

**No Prepare code starts, and the button does not appear, before the adapter fix is approved by security.** This
covers the core task and the app task of section 8. Until then only documents change.

### 5.2 The two stages

| | First stage (until the fix is approved) | Second stage (after) |
| --- | --- | --- |
| Rule | Offline preparation is refused every time, even when every file is on the computer | Offline preparation is allowed only when every needed file is fully checked and no request by our code or by the scripts is possible |
| What the plan says | `blocked = OfflineFlag`; no permit | `blocked = OfflineFlag` and, when nothing is missing, `Download` with every item cached, which is the allowed state |
| What the screen shows | A state, not an error: the text of key `prepare.offline_text` ("REFORGEON was started in offline mode, so it does not prepare its build tools. Start it again without the offline option.") with one OK. It never says that a download is needed | When files are missing: the same text. When nothing is missing: the button runs a job with no dialog (no download is possible) |
| Enforced in the core | `engine_prepare_with` refuses before it reads a file, when the flag is on and `offline_safe` is false (the code is open choice E) | A full check of every archive before the job (check 8 for all of them), then the job with `offline` on for the engine (2.7) |
| Enforced in the engine | `offline` on: the engine refuses before any fetch | the same, and G1 to G3 for the scripts |
| Enforced in the screen | the button never starts the job in offline mode | the same |
| Who switches | nobody: it is the state until the fix lands | the commit of the adapter fix sets `offline_safe` to true, after the written approval of security, which the orchestrator records. No other code decides |

The command line is not changed by this contract. Whether `reforgeon --offline engine prepare` also refuses in the
first stage is open choice F.

## 6. Network drives, and the space estimate

### 6.1 Images on a network drive (D-123)

An image on a network drive stays allowed, as in the import dialog today. REFORGEON makes no request to the internet
for an image. Windows can use the local network to read the file, even when the only thing asked is its size, and the
plan asks for the size. Every sentence that says that `simple_plan` "opens no connection" or "makes no network use" is
corrected to say that it opens no connection of its own (no `curl`, no socket of ours) and that Windows can still use
the local network to read an image. The correction is in SDD-040 (the comment of `simple_plan`, and the behaviour
list) and in plan 025 (the table of the calls, the first-run steps and the acceptance row).

### 6.2 The space estimate (D-124)

The estimate stays: the download cache (about 0.4 GB), the engine folder (about 1.75 GB), and a margin. It can refuse
before the space is really lacking, because it counts files that are already on the computer. The text says so
(key `tools.space`). The decoded size of a CHD image is not in the estimate yet: this is a known gap, written in the
plan and not fixed here. A different count (taking the files already on the computer off) changes the contract and is
not part of this first part.

## 7. The screen and the dialog (planned)

### 7.1 Place and removal

The button goes on the current Engine screen (`crates/reforgeon-app/ui/screens/engine.slint`), in a card of its own.
The switch "Allow toolchain download" and the sentence "Preparing the engine needs your consent first; that dialog is
not part of this release, so there is no Prepare button yet." are removed from the screen. The setting stays in the
core. `TASK-483` moves the button under "Details" later.

### 7.2 States of the Engine screen

"Everyone" means every user of the launcher. A text marked **N** is new and goes to the interface and translation
reviews. A text marked **A** is approved in the design copy file (`docs/design/tools/copy_b2.py`) and is used as it
is, or corrected as section 4 says.

| State | Fact | Who sees it | Text | Action |
| --- | --- | --- | --- | --- |
| Reading the list | the plan is being read on a worker | everyone, for a moment | N `prepare.checking` "Checking what is needed..." | the button is disabled |
| Not prepared | `Download`, something to download, not blocked | everyone | N `prepare.state_missing` "The build tools are not on this computer yet." | button N `prepare.button` "Prepare" |
| Downloads are off in the settings | `blocked = Configuration` | everyone whose settings say so | the same as above; the setting is not named on the screen | the dialog has A `tools.off` as its first line (7.3) |
| Offline | `blocked = OfflineFlag` | everyone started with the flag | N `prepare.offline_title` "Not available in offline mode" and N `prepare.offline_text` | OK; no dialog list, no job |
| Not enough space | `short_of_space` | everyone with too little room | the dialog (7.3) shows the list and N `tools.space` | the "Download" button is disabled; A `space.action_again` "Check again" |
| Everything is here (second stage) | every item cached | everyone, after the fix | N `prepare.state_here` "All the files are already on this computer. Preparing will check them and set them up." | "Prepare" runs the job without a dialog |
| Incomplete or changed | status `partial` or `drifted` | everyone | N `prepare.state_partial` "The build tools on this computer are incomplete or changed. Preparing them again replaces them." | "Prepare" |
| Preparing | an `engine-prepare` job runs | everyone | the progress block (7.4) | A `prepare.stop` "Stop"; "Prepare" is disabled |
| Prepared | status `prepared` | everyone | the Status card shows the state; N notice `prepare.done` "The build tools are ready." when a job just ended | no button |
| The pin is not known or is incomplete | `NotConfigured`, `RF-ENGINE-008` | everyone | A `tools.unknown` "This version of REFORGEON does not know the build tools it is set to use. Update REFORGEON and try again." | no button |
| System not supported | `UnsupportedSystem` | not Windows on x86-64 | the approved sentence of plan 025 section 6.7 "Not available on this system" | no button |

### 7.3 The dialog `consent-open`

Opened by "Prepare" after the plan was read on a worker. No request is made while it is open.

| Element | Text | Source |
| --- | --- | --- |
| Title | Download needed | A `consent.title` |
| First line, only when downloads are off | Downloads are turned off in your settings. | A `tools.off` |
| Second line, only then | N `consent.once_note` "This permission is only for this download." | N |
| After a stop for a new list | N `consent.changed` "The list of files changed. Please look at it again." | N |
| Body | REFORGEON needs to download its build tools before it can build a game. This happens once. | A `consent.text` |
| Size | Download size: {size}. Disk space used afterwards: about {installed}. | A `consent.size` (the numbers come from the plan) |
| Hosts | N `consent.hosts` "These files start from {hosts}. A site can send a download on to another server. Each file is checked before it is used. The servers can see your internet address, like any download. REFORGEON sends nothing about you or your games with these downloads." | corrected from A (section 4) |
| List | What will be downloaded: one row per archive that is still to download, with name, size and first host. Archives already on the computer are not listed | A `consent.list`; the sum of the rows is the size line |
| Not enough space | N `tools.space` "There is not enough free space for the build tools. About {needed} is needed on drive {drive}, and {free} is free. This is an estimate and it can be more than is really needed. Free some space and try again." | N (D-124) |
| Main button | Download | N `consent.download` (D-108) |
| Other button | Not now | A `consent.no` |

The main button has the same text when downloads are off. The first two lines say what it does.

**Behaviour.**

- "Download" calls `engine_prepare_with` with the permit made from the plan that is on the screen, closes the dialog and
  shows the progress block.
- "Not now", Escape, the Back action of the pad and closing the window make no call to the core. The permit is dropped.
  The next opening reads the plan again.
- A stop with `RF-NET-004` ("ask again") makes the screen read a new plan and open the dialog again with the new list and
  the line `consent.changed`.
- The dialog is not shown in offline mode (7.2).

**Keyboard, pad, screen reader and focus.**

- The dialog is a layer in `router::LAYERS`: id `consent-open`, opened from "Prepare", initial focus "Download"
  (as in `launcher-reforgeon.md` section 7.7), focus returns to "Prepare", Back closes it. It has no layer below it
  (`below: None`). Tab and the arrows stay inside it. The pad uses Accept and Back as everywhere (EPIC-013); pad events
  are ignored while a game runs.
- **A held or repeated Enter key must not consent.** Opening the dialog with Enter on "Prepare" and keeping the key down
  would press "Download" at once, because the focus is on it. This is prevented in three ways. (1) A key press with the
  repeat flag, and a repeated Accept of the pad, never press "Download". (2) "Download" ignores every key and every pad
  Accept until the dialog has been open for a short fixed time (the proposal is 500 ms, a constant of the controller;
  the value goes to the interface review); a mouse click is not delayed. (3) While the plan is being read the button
  "Prepare" is disabled, so a second Enter cannot reopen or skip anything. The approved initial focus is kept; moving it
  to "Not now" would be the other way and is open choice G.
- **Screen reader.** The dialog is a group named by its title. The focus name is "Download". The list reads each row as
  "name, size, host". The space line, the line `consent.changed` and the offline notice are polite live regions. The
  progress block announces a change of phase once, not every tick.
- Colours, spacing and motion come from the tokens. At the smallest window the list scrolls and every row can be reached.
  With reduced motion the bar is a fixed segment.

### 7.4 The job on the screen

| State | Fact | Text | Control |
| --- | --- | --- | --- |
| Downloading | `engine.download.progress` for a name of the list | A `prepare.title` "Getting ready (first time only)"; A `prepare.line` "Downloading build tools: {done} of {total} files, {size_done} of {size_total}"; a bar by bytes | A `prepare.stop` "Stop" |
| Checking | `engine.verify.result` | N `prepare.check` "Checking build tools" | Stop |
| Unpacking and setting up | every archive verified, the job still runs, no event | N `prepare.unpack` "Unpacking build tools" and N `prepare.elapsed` "Time so far: {elapsed}"; no percentage | Stop |
| Note, always | | A `prepare.note` "You can stop at any time. Files already downloaded are kept." | |
| Stopping | cancel requested | N `prepare.stopping` "Stopping..." | none |
| Stopped | the job ended cancelled | N `prepare.stopped` "Stopped. Files already downloaded are kept." | Prepare |
| Failed | the job ended with a code | the table below | Prepare |
| Done | the job succeeded | the card shows the new state; N notice `prepare.done` | none |

`{done}` and `{total}` come from the list of the plan: the core sends `index` 1 and `count` 1 in every event, so the app
counts files itself. "Unpacking and setting up" is a state the app infers; the core has no event for it (both are open
choices, section 10).

Failure texts. Each text is true only for its code. No text says "offline" or "download needed" for another cause.

| Code | Text |
| --- | --- |
| `RF-NET-001` | A `offline.text`, used only when the flag is on and a download was needed; otherwise the offline state of 7.2 is shown, not an error |
| `RF-NET-002` | A "The download failed. Check your internet connection and try again. Files already downloaded are kept." |
| `RF-NET-004` | N `prepare.fail_agree` "Nothing was downloaded, because the files to download are not the ones you agreed to." and the dialog opens again with a new list |
| `RF-ENGINE-002` | A "A downloaded file did not pass its safety check and was discarded. Try again; if it happens again, check your connection and security software." |
| `RF-ENGINE-003` | A "The build tools could not be unpacked. Free some disk space and try again." |
| `RF-IO-003` | A "There is not enough free space. Free some space on drive {drive}, then try again." |
| `RF-LIB-006`, the engine lock | N `prepare.fail_busy` "REFORGEON is busy with another task. Wait for it to finish, then try again." |
| any other code | N `prepare.fail_other` "The build tools could not be set up." (what else it can point to is open choice H) |

### 7.5 When the window closes, and when the job ends

- Closing the window with the dialog open: nothing started, so the window closes.
- Closing the window with the job running: the existing question "A job is still running". "Cancel jobs and close" sets the
  cancel flag and the window closes when the job has ended. Verified files stay. A partial download and a partial folder
  are removed. A stop in the set-up leaves an engine folder with no record, which the next preparation replaces
  (`prepare_engine.rs`). A sudden end leaves the same leftovers, which the next preparation removes.
- **The status refreshes when the job ends.** Today `on_ended` in `controller.rs` does not read the engine again. The
  rule: when a job of the kind `engine-prepare` ends, whatever its end (done, failed, stopped), the controller reads the
  engine status again, sets the state, the tag and the status bar, clears the progress block, and enables "Prepare" again
  if the state needs it. A test: after a finished fake preparation the screen shows the new state with no navigation.

## 8. The tasks, in order

No task starts before this contract is approved, `TASK-476` is integrated, and the adapter fix is approved by security.

| Order | Task | Who |
| --- | --- | --- |
| 1 | The adapter fix (G1 to G5 of 5.1) | senior-g, reviewed by security. Not part of this contract |
| 2 | Core task | senior-a |
| 3 | App task | senior-d |

### 8.1 Core task

- **Files:** `crates/reforgeon-core/src/simple/plan.rs` (the shared engine part, no change of behaviour),
  `src/simple/list.rs` (new: the digest, the permit, the ledger of used permits), `src/simple/mod.rs`,
  `src/engine_service.rs` (`engine_prepare_with`, the mapping of the engine's refusal), `src/core.rs` (the ledger),
  `src/lib.rs`, `tests/engine_consent.rs`. The reading of `offline_safe` is the one line that the adapter fix defines.
- **Tests that must fail first** (each run on a fake source that counts fetches; a compile failure is reported as such):
  the request counter is 0 after `engine_plan`, after a refusal of each kind of 2.6, after a changed list, in offline
  mode with a valid permit, and with a `NotGiven` consent; the digest of a fixed test pin equals a fixed value written
  in the test, and changes with each field of 2.3 (kind, commit, system, name, stage, file, address, hash, size, order,
  number, purpose); a plan made for pin A and a job started for pin B is refused before a job exists; a file that was
  cached when the plan was made and is wrong when the job starts stops with `RF-NET-004` and counter 0; a permit is
  refused the second time; an incomplete pin (each of the cases of 2.5) gives no permit and the job refuses; `Ready`
  gives no permit; `short_of_space` gives the list and the permit refuses with `RF-IO-003` before any request; with the
  setting false and a valid permit the run downloads exactly the shown files and the setting is unchanged byte for byte;
  the first stage refuses offline with a complete cache and counter 0; with `offline_safe` true a complete cache is
  accepted in offline mode and a missing file is refused; `DownloadPermit` is not `Clone`, `Default`, `Copy` or
  serialisable (a compile-time check with no new dependency); `engine_prepare()` with the setting false still returns
  `RF-NET-001` (the test `a_disabled_toolchain_download_setting_refuses_prepare_with_rf_net_001`, unchanged); the plan
  of `TASK-476` and its tests are unchanged.
- **Mutations** (each must make a named test fail): drop the digest comparison; leave the size, the address or the stage
  out of the digest; skip the ledger; skip the check of the cache part; run `NotGiven` with `offline` off; read the
  setting when `Given`; ignore the offline flag when `Given`; let `Ready` give a permit; accept an incomplete pin; drop
  the space check; make `engine_plan` call the source; map every refusal of the engine to `RF-NET-001`.
- **Reviewers:** specialist-security (the permit, the digest, the order of the checks), specialist-qa (the tests and the
  mutations).
- **Stop conditions:** a change of the engine crate's public contract or of `RunCtx` that the adapter fix does not
  already make; a new dependency or any `unsafe`; the adapter fix not approved; `TASK-476` not integrated; a need for
  a new stored field.

### 8.2 App task

- **Files:** `crates/reforgeon-app/src/backend.rs` (the plan and the prepare call) and the five types that implement it
  (`CoreBackend`, `examples/input_spike.rs`, `examples/shots.rs`, `tests/common/fake_backend.rs`,
  `tests/common/faulty_backend.rs`); `src/controller.rs` (the plan on a worker, the permit kept only while the dialog is
  open, the job, the refresh when it ends, the arm delay); `src/router.rs` (`consent-open`); `ui/ui.slint`,
  `ui/types.slint`, `ui/app.slint`, `ui/screens/engine.slint`, `ui/screens/dialogs.slint`; `src/view/settings.rs` only
  as open choice I says; the copy files of the design; `crates/reforgeon-core/src/data_dir.rs` for the start-up notice
  (below); tests `tests/consent_flow.rs`, `tests/engine_screen.rs`, `tests/a11y.rs` and the test support.
- **Existing tests that change on purpose**, each listed in the hand-off with its reason: the test of the switch
  (`engine_screen.rs`, `the_download_switch_writes_config_toml_through_the_store`) and the initial focus name in
  `a11y.rs`, because the switch leaves the screen.
- **The start-up notice that names the terminal** (`data_dir.rs`, the sentence "run 'reforgeon engine prepare', which
  replaces the engine folder") is part of this task. Planned text: "; the engine must be prepared again before the next
  build (in the launcher, press Prepare on the Engine screen; on the command line, run 'reforgeon engine prepare'), and
  games built before may have to be built again". It must not mention the button before this task is integrated. The
  tests that look for `must be prepared again` and `engine prepare` still hold. Whether another choice is wanted is
  open choice J.
- **Tests that must fail first:** the dialog opened, "Not now", Escape, the pad's Back and the closing of the window
  leave the prepare call count at 0; "Download" makes exactly 1 call; repeated key events with the repeat flag, and a key
  or Accept before the arm delay (with a mock clock), leave the count at 0, and one after the delay makes 1; the list in
  the dialog equals the plan (10 archives, 360,947,417 bytes on a clean cache; hosts of the first request); a partly
  cached folder shows fewer rows and a smaller size; offline shows the notice and creates no job; downloads off shows
  the first two lines and the same button; no space disables "Download" and shows `tools.space`; a stop with
  `RF-NET-004` reads a new plan and shows `consent.changed`; every row of 7.4, one test each, including the fallback;
  no failure text says "offline" unless the code is `RF-NET-001` and the flag is on; stop then retry shows a smaller
  remaining size; closing with the job running uses the question dialog; the status refreshes when the job ends; focus
  order, no trap and pad for `consent-open`; the literals test; three themes, smallest window, reduced motion.
- **Mutations:** call the core before the click; keep the permit after the dialog closes; reuse a permit for a second
  click; drop the repeat check; drop the arm delay; show "offline" for every `RF-NET-*`; list cached archives in the
  total; skip the refresh at the end of the job.
- **Reviewers:** specialist-security first (no call before the click, the permit is not kept), then specialist-ui.
- **Stop conditions:** a need to change a component, a token or a screen that is not listed; a core call that is not in
  this contract; a text that is not in 7; any request before the click.

### 8.3 What `TASK-477` and `TASK-483` reuse

| Part | Reused by |
| --- | --- |
| `DownloadPermit`, the digest, the ledger, the checks 1 to 9 | `TASK-477`: the `prepare` phase of `simple_build` calls the same function, and `SimpleRequest.download` carries the permit of `SimplePlan::permit` |
| `EnginePlan` and the shared engine part of the plan | `TASK-477` (`simple_plan`) and `TASK-476` itself |
| the dialog, the list model, the layer `consent-open`, the arm delay, the progress block, the refresh at the end of a job | `TASK-483` (the dialog is the same; the Home screen opens it from Build) |
| the tests of 8.1 and 8.2 | both |
| thrown away or rewritten by `TASK-483` | the button and the card on the Engine screen, the prepare-only wording ("Download"), and the call to `engine_prepare_with` (replaced by `simple_build` with a permit) |

## 9. Documents that carry rows of this contract

| Document | What changes | Section |
| --- | --- | --- |
| `docs/prds/080-distribution-and-updates.md` (FR-DIST-002) | the agreement is one click for one run, names the list, is used once, never overrides offline mode | 2 |
| `docs/plans/008-gui-shell-import-build-flow.md` | the rule "no prepare action until `TASK-229`" now says when the action may appear; `TASK-229` is moved to this first part | 7 |
| `docs/plans/025-simple-build-flow.md` | rows of the requirements, the calls, the first-run steps, the screens, the settings, the tasks and the acceptance; a pointer to this file | 2 to 8 |
| `docs/sdds/000-shared-definitions.md` | the text of `RF-NET-004`, of `network.allow_toolchain_download` and of the offline rule | 2, 5 |
| `docs/sdds/030-engine-adapter.md` | step 3 of the preparation, the script steps and the redirect sentence | 2.7, 4, 5.1 |
| `docs/sdds/040-core.md` | the new calls and types, the behaviour list, the comment of `simple_plan`, the setting row | 2, 3, 6.1 |
| `docs/design/launcher-reforgeon.md` and `docs/design/tools/copy_b2.py` | the Engine row, the layer row, the dialog row, the copy deck (regenerated by `gen_copy_deck.py`) | 7 |
| `docs/adrs/0005-toolchain-distribution.md` | **not changed**: see open choice K | |
| `docs/sdds/050-cli.md` | **not changed** here: see open choices F and L | |

## 10. The 19 choices of the first draft, and the new ones

"Settled" gives the decision. "Existing specification" cites it. "Open" gives options and a recommendation; none is decided
here.

| Choice of the first draft | State | Reason or options |
| --- | --- | --- |
| 1. What the fingerprint covers | settled by D-122 a and rule 2.3 | the pin list in a fixed format; the cache part separately (2.4) |
| 2. The error for a refused permit | existing specification | `RF-NET-004` (SDD-000 section 8.1, registered meaning: a download was not agreed) with fixed details |
| 3. How a permit is used up | settled in part by rule 2.1.2 (never used again): an in-memory ledger. **Open:** an expiry. Options: none, or a time limit. Recommendation: none; a dialog left open still shows the true list | see the state cell |
| 4. Whether the core refuses for lack of space | existing specification | FR-RECOMP-014 and plan 025 section 4.1: "refusal with `RF-IO-003`" before preparation |
| 5. How the plan reports too little space | open | (a) `Ok` with `short_of_space`; (b) `Err(RF-IO-003)` as `simple_plan` does. Recommendation: (a), so the dialog keeps its list |
| 6. Whether `make --allow-download` may make a permit | open, for `TASK-478` | the rule 2.1.2 says never from the command line, and plan 025 calls the flag "the command-line form of the click". Options: (a) keep the flag, the CLI makes the permit from the plan it printed in the same run; (b) the flag carries the short digest that the printed plan shows; (c) `make` never downloads and says to use `engine prepare` or the launcher first. Recommendation: (b). This first part does not need it |
| 7. The label of the screen button | open | (a) "Prepare" (the owner's word; this is the technical screen); (b) a plainer phrase. Recommendation: (a) |
| 8. The main button when downloads are off | settled by D-108 a | one text, "Download", with the two lines of 7.3. If the owner wants a "this time" variant, it is a new choice |
| 9. Initial focus and key repeat | rule 2.1 and section 7.3 settle the prevention; **open:** the initial focus. Options: keep the approved focus on "Download" with the three measures of 7.3; or move it to "Not now". Recommendation: keep the approved focus | see the state cell |
| 10. The same key in the Settings form | settled in part by D-107 a (the key leaves the screen); **open for the Settings form:** (a) hide it now with the existing hidden-key list; (b) leave it until `TASK-486`. Recommendation: (a) | see the state cell |
| 11. Archives already on the computer | existing specification | plan 025 section 6.6 item 2: the dialog lists what is missing; and D-122 a |
| 12. File counts in the progress | open | (a) the app counts from the plan; (b) the core fills `index` and `count`. Recommendation: (a) now, (b) with `TASK-477` |
| 13. The "unpacking and setting up" state | open | (a) inferred in the app; (b) a core event. Recommendation: (a) now, (b) with `TASK-477` |
| 14. ADR-0005 | open, owner decision | decision 6 is not edited. Its text stays true. If the owner reads it as forbidding a one-run permission over the setting, it needs a clarifying sentence, which is a change of meaning. Options: leave; amend with a dated line; a new ADR. Recommendation: a dated line. See K |
| 15. The start-up notice | part of the app task by this contract; wording open | option B above is planned. Options: A leave; B the planned text; C an app-side sentence. Recommendation: B. See J |
| 16. A pointer in the fallback failure text | open | the Engine screen has no log view. Options: name no place; point to the job list. Recommendation: name no place until `TASK-483` has Details |
| 17. Partial or changed wording | open | whether to say that preparing replaces the folder. Recommendation: yes (7.2) |
| 18. Whether "every archive" is true | settled by sections 4 and 5.1 | the dialog lists the pinned downloads of REFORGEON only; nothing says that no process uses the network. The proof of G1 to G5 belongs to the adapter fix |
| 19. The sizes in the text | existing specification | plan 025 section 6.6 item 2: the deck numbers are examples and a test compares the dialog with the plan |

New open choices of this contract (no id):

| | Choice | Options | Recommendation |
| --- | --- | --- | --- |
| A | the arm delay and its value | 500 ms constant in the controller; a different value; none | 500 ms, reviewed by the interface review |
| B | a dedicated error code for a refused permit | reuse `RF-NET-004` with fixed details; a new code | reuse |
| C | whether the engine also refuses an archive that is not on the permit | (a) the core checks only (2.6 and the residual of 2.7); (b) the engine takes the list of permitted archives and refuses any other fetch at the one place that fetches | (b), because it closes the window; it needs an engine contract change that the adapter fix may carry |
| D | allowed hosts for redirects | (a) promise only the first host (this contract); (b) pin the allowed hosts and check every redirect; (c) pin direct addresses and allow no redirect | (a) now; (b) or (c) is an owner choice and a new task |
| E | the error for the first-stage offline refusal | `RF-NET-001` with a fixed detail (its registered meaning says the operation needs the network, which is not true when nothing is missing); a new code | a new code, but the user text comes from the state, not from the code |
| F | whether the first stage also refuses `reforgeon --offline engine prepare` on a complete cache | refuse now; leave it | refuse now, because D-121 says offline must prevent any network access including by the scripts in all cases; it changes the behaviour that `pin-record.md` records |
| G | the initial focus of the dialog | keep "Download"; use "Not now" | keep "Download" |
| H | the pointer of `prepare.fail_other` | see choice 16 | name no place |
| I | the Settings form key | see choice 10 | hide now |
| J | the start-up notice wording | see choice 15 | B |
| K | whether ADR-0005 decision 6 needs a sentence | see choice 14 | a dated line |
| L | the CLI text of `make` about a download that is "not agreed" | leave as it is; align with the permit | align when `TASK-478` is written |

**Stops the first delivery:** the approval of the adapter fix (section 5.1), which is a dependency and not a choice.
Choice 14 (K) can stop the core task if the owner reads decision 6 of ADR-0005 as forbidding a one-run permission.
No other choice stops it.

## 11. Possible conflicts with other branches

| With | Where | How to handle |
| --- | --- | --- |
| the safe copy branch (`41f71da`, `f2e30ed`) | `025-simple-build-flow.md` (it moves sections and rewrites the `TASK-477` and `TASK-480` to `TASK-488` rows), `launcher-reforgeon.md` and `copy_b2.py` (the leftover and folder texts, rows F12 and F13), SDD-000, 040 and 050 (the `leftover` field) | the rows edited here are different rows; the copy deck table is generated, so apply one branch, then run `gen_copy_deck.py` once; re-base the quoted lines |
| BUG-020 documents (senior-e) | any of plan 025, SDD-040 (CHD hash and sealed copy) | the CHD size gap of 6.2 must not contradict the BUG-020 text |
| `025-sdd-edits.md` | it keeps the old text of the SDD rows that are already merged | not edited here; it is history |
| `TASK-477`, `TASK-480`, `TASK-481`, `TASK-483`, `TASK-485` | the same app and core files | the rows say which parts they reuse (8.3); the later task re-bases |
| the site | `docs/design/` is read by the site workflow | the site checks run when the branch is built; they were not run here |

## 12. Not verified

- No command was run except the document checks. No code was built or tested. Every statement about the code is a reading
  of the committed files at `aac2d2d`.
- The adapter fix is not read. G1 to G5 are what this contract needs from it, not what it does.
- What the tools themselves request on the network is not known.
- Real behaviour of the pinned downloads and of redirects was not observed.
- The words "planned" and "proposed" mean what they say: nothing here is approved or implemented.
