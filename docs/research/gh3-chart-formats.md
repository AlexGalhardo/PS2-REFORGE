# Community chart and metadata formats read by the rhythm-title extension

Status: record for `EPIC-020` `TASK-410`, written on 2026-11-28. Nothing here describes the game's own song, chart or audio structures; no permitted source for those is verified (`EPIC-020` D-6, blocker B-20-2).

## 1. What this record is

The extension (`extensions/gh3/`) reads two community text formats from a pack folder the user owns: a `.chart` file (sections of tick-based events) and a `song.ini` file (metadata). This record states, for each format, where its public description comes from, what licence status that description has, which parts the extension implements and which it leaves out, and why no code of any other project is used.

Method and limits of this record:

- The author of this record had no network access when it was written and did not open any of the sources below. Section 3 therefore lists the descriptions by name only, with the evidence class `E0` (recalled from general knowledge of the community documentation, not re-read). No URL, access date or quotation is recorded because none was verified. The owner confirms or replaces each row before a release that ships the reader (section 3, last paragraph).
- The behaviour the extension implements is fixed by section 4 of this record and by the tests of `TASK-414` and `TASK-415`, not by any outside text. The reader is written from that behaviour alone.
- No code excerpt, no byte dump, no song title, no chart of a real song and no file of the game appears here.

## 2. Evidence classes used

| Class | Meaning |
| --- | --- |
| `E0` | Recalled from general knowledge of public community documentation; not re-read for this record; unverified |
| `E1` | A public description was read, its URL and access date are recorded, its licence status is stated |
| `E2` | `E1` and the behaviour was also checked against a pack the owner is allowed to use, aggregates only |

Every source row below is `E0` today. Moving a row to `E1` or `E2` is an owner action and changes this document only.

## 3. Sources and licence status

| Id | Description named | What it describes | Licence status | Evidence | Used for |
| --- | --- | --- | --- | --- | --- |
| S-1 | Community documentation of the `.chart` text format kept with chart-editor projects | Section layout (`[Song]`, `[SyncTrack]`, `[Events]`, per-difficulty tracks), the `tick = TYPE args` entry line, resolution, tempo in thousandths of a beat per minute, time-signature events, note, star-power and text events | None stated for this agent; treated as "none stated, all rights reserved" | `E0` | Structure and meaning of the entries the extension reads |
| S-2 | Community documentation of the `song.ini` metadata file kept with chart-player projects | The `[song]` section and the keys for name, artist, album, genre, year, charter, song length and delay | None stated for this agent; treated as "none stated, all rights reserved" | `E0` | Names and units of the metadata keys the extension reads |

Consequences of "none stated":

- The extension copies no sentence, table, example or structure of these descriptions. The grammar in section 4 is the project's own wording of what the reader accepts.
- Format facts (a key name, a unit, a section name) are not protected as expression, but the project does not rely on that: a reviewer checks that section 4 and the code carry no copied text.
- Before the reader ships, the owner records for each row the URL, the access date and the licence text or its absence, and sets the evidence class to `E1` or higher. Until then the reader is a best-effort reading of a de facto format, and the hand-off of the epic says so.

## 4. Behaviour implemented

This is the specification the tests pin. Limits come from `EPIC-020` D-8.

### 4.1 Common rules

- Input is a byte string. A leading UTF-8 byte order mark is stripped once. A UTF-16 or UTF-32 byte order mark, a second UTF-8 byte order mark, invalid UTF-8 and any NUL byte are refused.
- Lines end with LF; a CR immediately before the LF is dropped. Leading and trailing blanks of a line are ignored.
- A refusal names the file and the line number of the first offending line and a fixed reason. It never repeats input text.
- Every number is a decimal integer with at most 10 digits (a leading minus only where a range allows a negative value). No float, no exponent, no hexadecimal. All arithmetic is checked.
- A duplicate section or a duplicate key is refused; there is no "last one wins".
- A name carried by the content is only ever compared by exact match with the list of entries the pack validator accepted. It is never joined to a path, resolved or opened.

### 4.2 `song.ini`

- At most 64 KiB, 512 lines and 1,024 bytes per line.
- A section header is `[name]`; the name is compared case-insensitively. Only `[song]` is read; the keys of any other section are counted as ignored.
- A key line is `key = value`. Keys are compared case-insensitively. A key line outside a section, a line that is neither blank, comment (`;` or `#` first), header nor key line, a header or key with characters outside ASCII letters, digits, `_`, `-` and `.`, or a key longer than 64 bytes is refused.
- Keys read: `name` (required, non-empty), `artist`, `album`, `genre`, `year`, `charter` (alias `frets`), `song_length` (milliseconds, 0 to 86,400,000) and `delay` (milliseconds, -60,000 to 60,000). Other keys are counted as ignored and not kept.
- Text values are at most 128 characters and pass the shared project text rule (no control character, no line break, no bidirectional control). A value such as `../x` is kept as text and never resolved.

### 4.3 `.chart`

- At most 8 MiB, 400,000 lines and 4,096 bytes per line.
- The file is a sequence of sections: a header line `[Name]`, a line `{`, entry lines, a line `}`. A header name is ASCII letters, digits and `_`, at most 64 bytes. A section name that appears twice is refused. Text outside a section, a missing `{` or `}` and an unterminated section are refused.
- `[Song]` entries are `Key = value`. `Resolution` is required, 1 to 65,535. The stream keys `MusicStream`, `GuitarStream`, `RhythmStream`, `DrumStream`, `VocalStream` and `CrowdStream` give names, kept as references only (at most 255 bytes, project text rule). Every other key is counted as ignored.
- All other sections hold entries `tick = TYPE arguments`, where `tick` is an integer in `u32`.
- `[SyncTrack]`: `TS numerator [log2 of denominator]` (numerator 1 to 255, log2 0 to 7, default 2) and `B value` (tempo in thousandths of a beat per minute, 1 to `u32::MAX`). At most 20,000 tempo and signature events in total. Other types are counted as ignored.
- `[Events]`: `E "section Name"` gives a section event (name at most 100 characters, project text rule, non-empty). Any other event is counted as ignored.
- Track sections are a difficulty (`Easy`, `Medium`, `Hard`, `Expert`) followed by a part (`Single`, `DoubleGuitar`, `DoubleBass`, `DoubleRhythm`, `Drums`, `Keyboard`). Entries: `N lane length` (lane 0 to 7, length in `u32`, tick plus length must fit `u32`). On the guitar-like parts, lane 5 and lane 6 are not notes but set the forced and tap flags on the notes at the same tick; lanes 0 to 4 and 7 are notes. On `Drums`, lanes 0 to 5 are notes. At most 100,000 note entries per track. Star-power, other text events and any other type are counted as ignored.
- Sections that are not listed here are skipped and their entries counted as ignored.
- Notes are sorted by tick, then lane; tempo and signature events by tick, keeping file order for equal ticks.

### 4.4 Left out on purpose

- MIDI charts (a binary reader needs its own hostile-input review; `EPIC-020` Q-3, B-20-3).
- Audio decoding or transcoding of any kind.
- Float-valued fields (`Offset`, tempo written with a decimal point), vocals and lyrics, drum-specific modifiers, the GHL parts, anchors and any editor-only data.
- Archive packs (`EPIC-012` B-1).

## 5. Why no copyleft code

- The matching decompilation of the title, the GPL toolkits for this title and the source of any chart editor or player are not read, ported or linked (ADR-0001). The reader is written from section 4 of this record.
- A reviewer checks the extension's `chart.rs` and `ini.rs` for copied structure, names or comments before the epic is integrated (`EPIC-020` R-3).
- If a future description turns out to be copyleft or unlicensed with a licence that forbids use, the reader is rewritten from the behaviour in section 4 and this record is updated; no code moves from that source.

## 6. What this record does not describe

The game's own song list, chart, audio container and archive structures are not described here and no permitted source for them is verified. Converting a neutral song into those structures is `TASK-428`, blocked (`EPIC-020` D-6, B-20-2). Nothing in this record claims that any song loads, plays or is in sync.

## 7. Trademark note

Guitar Hero is a third-party trademark. This record names the title only descriptively. The extension is not affiliated with or endorsed by the owners of the game or of any song.
