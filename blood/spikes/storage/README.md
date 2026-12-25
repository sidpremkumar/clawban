# Trial: Blood reads and writes the Rust app's board data

**Yes.** Blood 0.0.19, as released, reads `workspace.json`, changes it and writes it back, and the Rust store finds the two
intended edits and no other difference. For the sample files the result is byte for byte what the Rust store writes. It
needed no C, no Objective-C and no patch. One part is a "partly", with a known way round.

Tried on 2026-12-22 on an Apple M3 Pro with macOS 26.5, against `feat/blood-port` at 971ec446.

## Run it

```sh
export PATH="$HOME/.blood/bin:$PATH"   # blood --version: 0.0.19
./check.sh
```

`rust-check/`, the program with the older app's own store that it compares with, went with `rust/`: it is in git's history, and without it this doesn't run.

This one command builds both programs, then does the round trip and everything in steps 5, 6, 7 and 10 of the brief: 60
checks. It works in a fresh temporary folder with made-up boards and leaves that folder there to look at. After the builds
it takes about 15 seconds.

The unit tests are `blood test`, and again with `--asan` and `--ubsan`.

## In the app

[proof/before.png](proof/before.png) is the Rust app on the demo boards, [proof/round-trip.png](proof/round-trip.png) on
the same boards after Blood's edit: "Chores" is "Renamed by Blood ✅" and "Renew car registration" is in Doing. While it
runs, the app itself unlinks the demo's agents, whose threads don't exist, and notes when it notified. It does the same to
the folder Blood never touched, so compare before opening the app.

## Each part

| Part | Answer | What was seen |
| --- | --- | --- |
| Read into typed records | Partly | Boards, sections, cards and missions are typed. Parts nested in them (columns, agent links, mates) are carried as JSON text, so wrong types in there go unnoticed. See the first gap |
| Move a card, rename a board, write | Yes | Rust's `compare`: only the two intended differences, in the store's view and in the plain JSON; the bytes are Rust's too |
| Unknown fields at all five levels | Yes | 27 made-up keys (top 2, board 2, mission 4, card 18, section 1) survive with their values. Misspelling one makes `compare` fail, at each level |
| Hard text, numbers and dates | Yes | Emoji, combining marks, all control characters, notes of several MB, `u64::MAX`, `5e-324`, `-0.0`, the years 0000 and 9999. The 6 MB file comes back byte for byte |
| Replace a file as `atomic.rs` does | Yes | New file made with `O_EXCL`, mode 0600, `F_FULLFSYNC` (seen in a debugger), rename, folder sync |
| Lock as `lock.rs` does | Yes | Rust is refused while Blood holds the folder and Blood while Rust does; each names the other's process and gets in once it ends |
| Load and save 5,000 cards | Yes | See Times |
| Read SQLite with `bsqlite` | Yes | One query with a bound value answers as `sqlite3` does, also while a writer has rows only in the write-ahead log or a transaction open. No file is changed or added |

## Breaking it on purpose

The old file was whole in every case.

| Case | Blood | Rust |
| --- | --- | --- |
| Cut-off file | Refused, a copy kept beside it. A unit test cuts a small file at every byte | The same |
| Wrong type in a record | Refused, names `board.sortOrder`, never quotes the content | The same |
| Wrong type inside a nested part | **Opens it** and carries it unchanged | Refused |
| Schema 4 | Refused, nothing copied or changed | The same |
| Link in place of `workspace.json` | Refused on reading. A write replaces the link, not what it leads to | Refused on reading |
| Link in place of `store.lock` | Refused | Refused |
| Write that fails after 8 KB (`EFBIG`) | Error, temporary file removed | Not tried |
| Folder that can't be written to | Error, nothing left | Not tried |
| Killed with the new file written, before the rename | Old file; Rust clears the leftover | |
| Killed at 40 random moments while saving 6 MB | 0 torn; 6 to 14 kills a run left a temporary file, each cleared by the next holder, Rust or Blood | Not tried |

None of the random kills caught a half-written temporary file, only complete ones waiting for the disk or the rename. The
`EFBIG` case is what covers a write that stops part of the way.

## Times

5,000 cards, 4.6 MB. Three runs each, the middle of 11 loads and saves per run; both programs flush to the disk.

| | Load | Save |
| --- | --- | --- |
| Blood, `blood build` | 59 to 88 ms | 25 to 35 ms |
| Blood, `blood build --release` | 70 to 81 ms | 28 to 35 ms |
| Rust, release | 46 to 62 ms | 44 to 74 ms |

The Mac was busy (load average about 45), so read these as "the same order", not as a ranking. Rust also does more: it
checks the nested parts on load. To repeat: `rust-check demo`, `rust-check grow 5000`, then `./storage time 11`.

## Gaps, and the smallest way round each without patching Blood

- **Nested parts aren't checked.** This trial's choice, not a limit found in Blood. Way round: write records for them too,
  as for the four that are typed. Until then Blood could save a file that Rust refuses, if the fault was there already.
- **`std.json` turns half a surrogate pair into U+FFFD without an error**, as its source says it means to. That would
  change a user's text. serde_json refuses it. Way round, done here: look for one before parsing (`has_half_pair`, 25 lines).
- **A derived record drops keys it doesn't know**, without a word. `flatten: true` only puts a nested struct's fields in
  line, and we found no way to have it collect the rest as serde can. Way round, done here: keep every key that the record
  doesn't write back itself. There is no list of known keys to forget to update.
- **`std.time` holds nanoseconds in an `i64`**, so it ends in 2262, and it writes `.7Z` where Rust writes `.700Z`. Way
  round, done here: `time.blood`.
- **`std.sys.AtomicFile` names its temporary files its own way**, so the Rust app wouldn't clear them after a crash. Way
  round, done here: `folder.blood`, from the same std calls.
- **A key that is there twice** is refused here, while Rust opens the file and keeps the last one. Neither app writes such a
  file, so refusing (with a copy kept) is the safer choice.
- **`workspace.blood` can't be a source file**: the name is a manifest's, and the error doesn't say so. Way round: another
  name.
- **`blood lint`** passes. It prints advice for the dependency as well. Seven of its lines are about ignored failures in
  `folder.blood`: clean-up that is best effort in the Rust code too.

## Not tried

- Pulling the plug, a disk that is really full, network and external disks, another Mac or macOS version.
- The store around the file: saving a moment after an edit on another thread, and telling the user when a save fails.
- `settings`, secrets, canvases, migrations and the import from the Swift app (out of scope).
- T3 Code's real database: the SQLite file is made up, with one table and an index.
- `--tsan`: there are no threads here.
- Fuzzing the parser.

## Draft issues for Blood (not filed)

1. `std.json`: decoding `"\ud800"` succeeds and gives U+FFFD, by design. An option to refuse it would keep a
   read-change-write from altering data. So would a field that collects a record's unknown keys.
2. A source file called `workspace.blood` fails with "unsupported word in this position: namespace". Saying that the name
   is reserved for a manifest would help.
3. `std.sys.AtomicFile`: let the caller choose the temporary file's ending, so an app can clear its own leftovers.

## Size and time

1,149 lines of Blood, 316 more of tests, 0 of native code. Beside them 244 lines of Rust in `rust-check/`, which
makes the samples and judges the results, and the 165 lines of `check.sh`. It took an agent about 45 minutes (0.75
hours), some of it waiting for other builds on the Mac. `rust-check/` is for this trial only.
