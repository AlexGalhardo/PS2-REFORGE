# Fork request: trace summary, snapshot producer and bounded run

Request for changes to the engine fork, written for EPIC-015 (`TASK-278`) and meant for the fork maintenance work of EPIC-016. The guest console is the PlayStation 2; the work is for Windows first.

## 1. Status of this document

- **This is a request, not a change.** Nothing in it was implemented, built, run or tried with the fork. It was sent to nobody: no issue, no message, no push, no tag.
- **The fork was not read for this document.** Every fact about the runner that comes from this repository's own documents says where. A fact that could only be learned by reading the fork is marked "not checked".
- **Implementing it needs its own decision of the maintainers.** The fork stays closed to changes until then.
- **No claim about any game.** This document does not say that any title builds, runs or plays. It asks for ways to observe a stalled run in numbers.
- **Proposals are marked.** Where D-8 of the [plan](../plans/015-gh3-runtime-investigation.md) leaves a detail open, the choice made here is called a proposal. The review of this document has to confirm each proposal. Section 11 lists them all.

## 2. Why this is asked

The compatibility investigation of EPIC-015 needs to know which operation never completes when a recompiled build stalls at start-up. The launcher side is already written: a parser and a classifier read a small JSON summary (`crates/reforgeon-oracle/src/trace_summary.rs`), and two read-only tools compare memory snapshots against a reference. What the repository cannot produce by itself is the data: the runner has to count a closed set of events and write them down, and it has to be able to write a snapshot of chosen memory ranges.

Three requests follow, all off by default:

1. a trace summary file (sections 4 and 5);
2. a snapshot producer that writes the `RFSNAP2` format the repository already reads (section 7);
3. the flags of a bounded run without a window, to make the first two practical (section 6).

## 3. Rules for every change in this request

- **Off by default.** With none of the new flags given, the runner behaves exactly as before: same output, no new file, no new thread, no new allocation.
- **Costs nothing when off.** This is a requirement that has to be measured after implementation, not a result. The measurement is part of the acceptance in section 10; until it exists, nobody may say that tracing is free.
- **Numbers and closed names only.** Nothing the trace or snapshot code writes may contain free text, a string copied from the guest, a path or a memory excerpt. The only guest memory that leaves the runner is the content of the ranges that the caller names for a snapshot, written to the snapshot file and nowhere else.
- **No game-specific logic.** No trace point, counter or flag may mention, test for or behave differently for a particular title, serial or disc. Every counter is a count of a hardware-level or kernel-level event that any title can cause.
- **No network.** The runner must keep making no network connection.
- **Bounded.** Every size and count below has a cap, and the writer enforces it. A counter saturates at the largest 64-bit value and never wraps.

## 4. Trace points and counters

A trace point is a place in the runner that adds one to a named counter when an event happens. There are 16 counters, all counted from the start of the run. The names are fixed; the parser of this repository accepts these names and no others.

| Counter | Counts | Read by hypothesis |
| --- | --- | --- |
| `sif_rpc_bind` | bind requests that the EE sent to an IOP RPC server | H1 (carried, changes no verdict) |
| `sif_rpc_call` | RPC calls that the EE started | H1 |
| `sif_rpc_done` | RPC calls whose completion the EE received | H1 |
| `cdvd_read_request` | disc read requests accepted by the disc service | H2 |
| `cdvd_read_done` | disc read requests whose completion was delivered | H2 |
| `iop_sema_wait` | wait operations on IOP semaphores | H3 |
| `iop_sema_signal` | signal operations on IOP semaphores | H3 |
| `iop_evflg_wait` | wait operations on IOP event flags | H3 |
| `iop_evflg_set` | set operations on IOP event flags | H3 |
| `iop_alarm_set` | IOP alarms that were set | H3 |
| `iop_alarm_fired` | IOP alarms that fired | H3 |
| `spu2_dma_start` | sound-processor DMA transfers that were started | H4 |
| `spu2_dma_done` | sound-processor DMA transfers that completed | H4 |
| `spu2_irq` | sound-processor interrupts that were raised | H4 |
| `ee_vblank_wait` | times the EE waited for the vertical blank | context |
| `ee_vblank_signal` | vertical-blank signals delivered to the EE | context |

The four hypotheses, and the rules that turn these counters into a verdict, are in section 6.4 of the plan and in the module documentation of `trace_summary.rs`. A summary is evidence of what the runtime did, not of why.

Which functions of the runner would carry these trace points is not checked. The description above is what each counter has to mean, written from the plan and from the public behaviour of the hardware services it names.

## 5. The summary file

### 5.1 Name, place and moment

- **Name.** `trace-summary.json`, always. The name is fixed so that the launcher does not need to be told it.
- **Where (proposal).** The runner gets one new option, `--trace-summary-dir DIR`, and writes `DIR/trace-summary.json`. The launcher passes the build directory of the run. Without the option the runner writes nothing and counts nothing.
- **When (proposal).** Once when the run ends for any reason the runner itself controls (the frame limit, a normal halt), and again about every 5 seconds of run time while it is running. The second rule is there so that a run that the launcher ends by force still leaves the last version of the file behind. Every write goes to a temporary name in the same folder and is then renamed over `trace-summary.json`, so a reader never sees half a file.
- **Size.** Never above 64 KiB. A document with 32 pending records is well under 4 KiB.

### 5.2 The schema

The block below is the exact schema. Each key of each level is listed; a string value names the type of a number, or for `schema` the only number accepted, or for `kind` the closed list of names. A test of this repository reads this block and compares it with the parser, so an edit here that the parser does not follow is caught.

```json schema
{
  "schema": "1",
  "frames": "u64",
  "wait": {
    "address": "u32",
    "visits": "u64"
  },
  "counters": {
    "sif_rpc_bind": "u64",
    "sif_rpc_call": "u64",
    "sif_rpc_done": "u64",
    "cdvd_read_request": "u64",
    "cdvd_read_done": "u64",
    "iop_sema_wait": "u64",
    "iop_sema_signal": "u64",
    "iop_evflg_wait": "u64",
    "iop_evflg_set": "u64",
    "iop_alarm_set": "u64",
    "iop_alarm_fired": "u64",
    "spu2_dma_start": "u64",
    "spu2_dma_done": "u64",
    "spu2_irq": "u64",
    "ee_vblank_wait": "u64",
    "ee_vblank_signal": "u64"
  },
  "pending": [
    {
      "kind": "sif_rpc | cdvd_read | iop_sema | iop_evflg | iop_alarm | spu2_dma",
      "server_or_object": "u64",
      "function": "u64",
      "age_frames": "u64"
    }
  ]
}
```

An example that the parser accepts. The numbers are made up and describe no real run.

```json example
{
  "schema": 1,
  "frames": 600,
  "wait": { "address": 8192, "visits": 540 },
  "counters": {
    "sif_rpc_bind": 3,
    "sif_rpc_call": 12,
    "sif_rpc_done": 11,
    "cdvd_read_request": 40,
    "cdvd_read_done": 40,
    "spu2_dma_start": 7,
    "spu2_dma_done": 7,
    "spu2_irq": 7
  },
  "pending": [
    { "kind": "sif_rpc", "server_or_object": 5, "function": 2, "age_frames": 540 }
  ]
}
```

### 5.3 Rules of the format

| Key | Rule |
| --- | --- |
| `schema` | Required. The number `1`. Any other number is refused. |
| `frames` | Required. EE frames completed, 0 to 2^64-1. |
| `wait` | Optional. An object with both keys. `address` is the guest address at which the EE was found waiting, 0 to 2^32-1 (proposal: the parser refuses a larger number). `visits` is the count of identical visits, 0 to 2^64-1. |
| `counters` | Optional object. Every counter is optional; an absent counter means "not counted" and gives "no data" in the classification. |
| `pending` | Optional list of at most 32 records. More than 32 is an error, and the reader stops at the 33rd record. |
| record `kind` | One of the six names of the schema block (proposal, see section 5.4). |
| record numbers | `server_or_object`, `function` and `age_frames`, all required, 0 to 2^64-1. |

For every number: whole, not negative, no fraction, no exponent, at most 64 bits. A key that is not in the schema, a key given twice, a string where a number is expected, a list where an object is expected and any text after the document are errors. The parser also accepts `null` for an optional counter and for `wait`, and reads it as absent (proposal; the writer of the fork should simply leave the key out).

### 5.4 Meaning of the fields

- **`wait` (proposal).** Once per EE frame the runner records the guest address that the EE was executing at the end of the frame. `address` is the address at the last frame and `visits` is the number of consecutive frames, ending with the last one, in which it was the same address. The unit of `visits` has to be frames, because the classifier compares it with `age_frames`. When fewer than two frames match, the key is left out.
- **`pending` (proposal).** One record per request that was started and has not completed when the file is written. If more than 32 are open, the 32 oldest are written, oldest first, because the stuck request is the old one.
- **`kind` (proposal).** The plan names the record fields but not the kinds. Six kinds are proposed: `sif_rpc`, `cdvd_read`, `iop_sema`, `iop_evflg`, `iop_alarm` and `spu2_dma`. They are the kinds that the table of section 6.4 of the plan reads, plus `spu2_dma` for the sound stream.
- **`server_or_object` (proposal).** For `sif_rpc` the server number, for the IOP kinds the object number, for `spu2_dma` the channel number, for `cdvd_read` zero.
- **`function` (proposal).** For `sif_rpc` the function number of the call; zero for every other kind.
- **`age_frames`.** EE frames since the request started.

## 6. A bounded run without a window

What this repository already knows about the runner, from its own documents:

- The smoke check of [`smoke-without-disc.md`](../engine/smoke-without-disc.md) runs the runner with `--frames 120`, and it ends by itself with the line `[ee] halted: frame limit reached` and exit code 0. A frame limit therefore already ends a run cleanly, whatever the program is doing. Whether it does so for a program that is stuck waiting is not checked.
- The same document says that the runner opens a graphics device even when it draws nothing. A bounded run on a machine with no usable graphics device is not checked.
- [`runner-options.md`](../engine/runner-options.md) lists `--window` and `--fullscreen` as the flags that open a window. A run without either flag has no window.
- The launcher starts the runner with `--disc`, `--window` or `--fullscreen`, `--game-dir` and `--memcard` (`crates/reforgeon-engine/src/launcher.rs`).

Requested, on top of that:

1. **`--frames N` with a disc and no window must be a supported combination,** and must end with exit code 0 and a final line that names the reason (the existing frame-limit line is enough).
2. **`--trace-summary-dir DIR`** as in section 5.1.
3. **No new flag is needed for a wall-clock limit.** The wall limit and the idle limit are enforced by the launcher's supervisor (D-10 of the plan), so the run is bounded even if the runner ignores every flag of this section. The flags are a convenience, which is why a run that the supervisor ends by force still leaves the last periodic version of the summary.

Not checked: whether the runner prints a line regularly while it runs. The idle limit of the launcher counts silence, so a healthy but quiet runner would trip it. Until the fork is looked at, the launcher cannot assume a regular line, and a periodic line with only numbers (the frame count) is a possible additional request.

## 7. The snapshot producer

The oracle tools of this repository compare memory ranges at a named checkpoint between a reference emulator and a recompiled run. The reference side is read live. The recompiled side needs a file in the `RFSNAP2` format (`crates/reforgeon-oracle/src/snapshot.rs`). The fork is asked to write it.

### 7.1 Options (proposal)

| Option | Meaning |
| --- | --- |
| `--snapshot-out PATH` | The snapshot file to write. Giving it turns the producer on. |
| `--snapshot-name NAME` | The checkpoint name stored in the file: 1 to 64 printable ASCII characters, not blank. |
| `--snapshot-at-frame N` | Write after the EE has completed frame N (N of at least 1). |
| `--snapshot-range ADDRESS:LENGTH` | One range of guest memory, in decimal or `0x` hexadecimal. Repeatable, at most 64. |

The runner writes the file after frame N, then ends the run with exit code 0 and a final line that names the reason. One run produces the file of one checkpoint; a comparison over several checkpoints is several runs. The file is written under a temporary name in the same folder and then renamed, and an existing file at `PATH` is replaced (the caller owns the name).

### 7.2 The file

All integers are little-endian.

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 8 | magic, the bytes `RFSNAP2` followed by a zero byte |
| 8 | 1 | checkpoint name length n, 1 to 64 |
| 9 | n | checkpoint name, printable ASCII |
| 9 + n | 4 | range count, 1 to 64 |
| 13 + n | per range | address (4 bytes), length (4 bytes), then `length` bytes of memory |

Caps, checked by the writer before it reads memory: at most 64 ranges, at most 16 MiB per range, at most 64 MiB in total, every range inside the 32-bit address space and not empty, no two ranges overlapping, no bytes after the last range. The reader in this repository refuses anything else.

### 7.3 Addresses

The addresses are those of the 32-bit guest address space that the reference emulator's read protocol uses, so a range means the same bytes on both sides. How the fork maps those addresses to its own memory is not checked.

## 8. Where the code comes from

This request was written from the plan `docs/plans/015-gh3-runtime-investigation.md` (decisions D-8, D-9, D-10, D-11 and D-18 and section 6.4), from this repository's own code and documents (the parser, the snapshot format, the smoke and runner notes, the launcher), and from public descriptions of what the hardware services named here do. No source, text, design or listing of another emulator or of any decompilation was read or used, and none is to be used to implement it. The fork's own code was not read for it. Whoever implements it writes the code from this document and from the plan's behaviour descriptions, as ADR-0001 and D-18 require.

## 9. Effect on the pin

Implementing this changes the fork, so it produces a new fork commit, and a new commit is a new pin. The routine of [`upstream-sync.md`](../engine/upstream-sync.md) and [`pin-record.md`](../engine/pin-record.md) applies, and nothing here changes it:

1. The change enters the fork's main branch by merge or cherry-pick, never by rebase, and the provenance checklist of the audit record is filled in (headers, file names like another emulator's, third-party directories, new tables, new network code).
2. In a clean clone, check that the full 40-digit commit equals the one that was reviewed.
3. Build the deterministic source archive twice with the documented command and compare the two SHA-256 values.
4. The orchestrator tags the commit and uploads the archive as a release asset; the implementer does not.
5. Download the asset anonymously over HTTPS and compare its size and SHA-256 with step 3.
6. If a data line of the fork's toolchain scripts changed, update the archives from the scripts, compare each digest with the vendor's page and recompute the toolchain manifest hash with the independent test writer.
7. Edit `builtin_pin.toml` and run `cargo test -p reforgeon-engine --test builtin_pin --test drift`. Keep the previous pin entry, so that prepared directories stay valid.

An audit record under `docs/engine/` closes the procedure.

Consequences for the repository: the engine reference of builds changes with the commit, so a build made with the old pin is a different build from one made with the new pin and the two are never merged. The manual investigation sessions that need the summary or the snapshot (`TASK-287` and `TASK-288`) wait for the new pin to be integrated and for `reforgeon engine prepare` to be run again. The launcher-side code of this repository does not need the new pin to be built and tested, because it is tested with synthetic files.

## 10. What to look at after the change

These are things to look at, not results. None of them has been observed.

1. **With the new flags absent,** a run behaves exactly as before: the same lines, no new file, no new thread. Measure the frame time and the start-up time of the same synthetic program of `smoke-without-disc.md` with the old and the new runner, several times each, and write the numbers next to the Windows numbers. "Costs nothing when off" may be written only after this.
2. **With the summary on,** a bounded run of the synthetic program leaves a `trace-summary.json` that the parser accepts, and that has the same counters on repeated runs of the same program (the counters of a deterministic program are deterministic, which can be compared).
3. **A forced end** of a run with the summary on leaves a parseable file that is at most about 5 seconds old.
4. **The snapshot file** of a fixed range of the synthetic program reads back through the repository's reader, and two runs give identical files.
5. **After a fix of a stall,** run the same bounded run again, with the same frame limit, and compare the new summary with the old one: the counters of the operation that was stuck should now balance, the pending record of that kind should be gone, `frames` should advance the same amount, and the wait should no longer sit on one address. That the stall is gone is then confirmed by the owner's own check on the real title, which this document does not do and does not claim.

## 11. Proposals and points that are not checked

Proposals that the review of this document must confirm. The first three are choices of the parser of this repository that D-8 does not list; the others are details that D-8 leaves to this request.

- The six pending kinds (section 5.4).
- The 32-bit limit on `wait.address` (section 5.3).
- `null` meaning absent for an optional counter and for `wait` (section 5.3).
- The option `--trace-summary-dir DIR` and the writing moments, once at the end and about every 5 seconds (section 5.1).
- The meaning of `wait`, `server_or_object` and `function`, and the 32 oldest pending records (section 5.4).
- The four snapshot options and the rule that one run writes one file (section 7.1).

Not checked, because the fork was not read:

- where in the runner each trace point would go, and what each costs;
- whether the runner already counts, prints or writes any of this;
- whether a frame limit ends a run that is stuck in a wait, and whether a run without a window works with a disc;
- whether the runner prints regularly while it runs;
- how the fork maps the guest addresses of section 7.3.
