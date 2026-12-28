# What is measured at the end, in steps 11 and 12

This is the one place for it: a card that leaves something to measure adds two lines here.

**As of 25 December 2026 the lab's measuring is over.** What was taken, and what was never measured, is in [sign-off](sign-off.md#figures). The list below stays as it was
written, so what it calls open there was either taken in another way or never measured.

## The other cards' measurements
Everything that waits for the end is listed here and nowhere else. What isn't merged yet is named by its branch.

- **1b, the Rust baseline:** five rounds of the two-screen app with the count of pictures (7 minutes for memory alone, 15 for every scene),
  then the same for the whole app 0.1.514. The rule is in [PLAN.md](../PLAN.md#the-margins), beside the ten runs that are "partly measured".
- **2c, pictures in a chat** (`Ask.Picture`): a window shows a picture of 760 x 460 at 2x and drops it, 30 times, then shows ten and drops
  them; and the same with a file that isn't there. The difference is what pictures cost. Without a window the app gives the memory back.
  Never measured: the same in a window. Wait 10 seconds before the last reading, as the graphics driver keeps some for a while.
- **2c, selecting text in a chat:** CPU of a frame while selecting and while scrolling, and memory, with 2,000 messages and with 10.
  No script for it yet.
- **2b, the wait for the frame before** (#405): the loop waits up to 10 ms before every frame, also one without native views. Look at frame
  times while scrolling and dragging with a busy GPU. If it shows, wait only where slots or the front view change.
- **2d, scrolling the list of 2,000 rows:** CPU a frame, slow and fast, three rounds, no window, 2 to 3 minutes. The goal is under 4 ms at p99.
  No figure yet: tried only with a stand-in app. It is commit `bdc630ae3456c23e8e7daeb4f9eea64319cd6c1c` on the local branch
  `clawban/blood-build-2d-scrolling-and-the-basic-s-71c4`, which adds only `spikes/list-sweep/`, with a README on how to run it.
- **2e, the web view for canvases:** five rounds of memory, with the web view's own processes counted, on both sides.
  The view is `shell/page.blood`; there is no script for this yet. Then also film `scripts/drive/cases/windows/canvas-scroll.txt` once more on a
  calm Mac, for its frame rate.
- **2f, the guard** (`clawban-guard`, which the app starts beside itself): its memory and CPU on their own, with the app at rest. `measure.sh` switches it
  off with `CLAWBAN_REOPEN=off`, but users have it running, so Blood's total is given with it. No script for it yet.
- **3b, a table that is still being written:** it is laid out whole for each word that comes in. One more word cost 0.3 ms at 50 rows of
  four cells, 0.9 ms at 200 and 1.7 to 1.9 ms at 400 (release, the whole frame without a window, on a busy Mac, 24 words each).
  To see at the end: whether a frame drops while a table of 200 rows is written in a window.
- **3b, the last step of a drag over text:** at a load of 47 it was missing 0.1 s after the drag, and there 1.5 s after it without another
  event. To take on a calm Mac: the case `chat drag` of [`scripts/drive`](../scripts/drive/cases/chat/drag.txt) (a release build, pictures
  after about 0.1, 0.4 and 0.8 s), and the same drag in 2c's text window, without the chat.
- **4a, engine and MCP server:** `quick`, `extra` and `idle` of the early proof are dropped, not measured. The proof went with step 12.
- **5b, opening the boards:** a file of 5,000 cards takes 32 ms of work, the least of 15 on a busy Mac, of which 27 are the records and 5 the
  strict look before them. To see at the end: the middle of 15 on a calm Mac. `scripts/store/check.sh` ends with both times, no window, about 3 minutes.
- **6c, the engine with 5,000 cards:** its memory, and the time and CPU of reads and changes, beside the same with 200 cards. No window, about half a minute.
  The script is `scripts/engine/measure.py` on the branch of 6c. First numbers, on a busy Mac with 50 boards of 100 cards (8.6 MB), the least of
  five or seven times: one command 188 ms, of which the save is 104, a copy of all boards 1.8, comparing them 5.1, `Owner.refuses` 6.5,
  `is_heard` for a thread nobody has 2.3, the list of boards 57. With 10 boards of 30 cards: one command 20, the save 17, all others under 1.5.
  Since then a turn of the engine copies no boards unless a letter is due, a start has one save less, and the list of boards is made once
  for a change of what it shows and not at all for any other. The copy that each command works on stays, so that a refusal leaves nothing half done.
- **6c, the list of secrets:** `Server.now` copies the whole redactor for every turn of the engine. See what that takes with many keys and tokens,
  and under many small changes; 6c's script can take it. Rough, on a busy Mac: one copy with 60 of them takes about 1 µs, so nothing was changed.
- **6c, the number on the Dock:** `Server.tell_app` makes the whole Bridge after each change of what is in it and once a minute. That is 29 ms with 50 boards
  of 100 cards and 0.8 with 10 of 30, on a busy Mac. Since then only the cards that wait for the user get a row. Take it again; 6c's script
  can take its CPU over an hour, too.
- **6h, waiting for a program** (`work`): each wait opens a poller and copies a descriptor. One poller kept for all programs would save
  both. Whether it is worth it shows with the event streams of a dozen agents at once. Rough: both take 22 to 37 µs a wait.
- **6g, the loops beside the engine with 5,000 cards on 50 boards** (7.3 MB): all look at one copy of the boards, about 19 MB in memory. Still to
  measure, on a calm Mac: the engine's memory at rest and after 20 changes, and its CPU for one change. To
  compare, with a copy for each loop, rough and on a busy Mac: 118 to 125 MB at the start, 179 to 185 after 20 changes, 215 at the peak, and
  114 to 134 ms of CPU a change, of which the save and the rules are about 56. With 300 cards on 10 boards: 19.7 and 29.2 MB, and 9.5 ms a change.
- **6g, the theme of T3 Code:** each table of its storage is read once, and the logs after each change there. Rough, on a busy Mac: reading all of
  1 MB takes 2 ms, all of 8 MB 12 to 19, and a look when nothing changed 0.05. Still to measure: a look after a click in T3.
- **6a, the pages with 5,000 cards:** `Read.Boards` and `Read.Board` with 5,000 cards on 50 boards, and a search at each key press.
  A suspect in `rules`: `is_heard` copies the board's missions for each card. The list of boards takes 1 ms for each board.
  `BoardsPage.agents` has 1.4 KB for each agent of a group. A finish leaves it once it is no news any more.
  6c's script can take it; no script of its own.

**CPU only on a calm Mac:** the rest of the Mac under 150% of a core on average, and never over 200%. This comes on top of the limits
in the scripts. Memory and frames at rest can be taken on a busy Mac, with `measure.sh --memory`.

## Memory and speed of the window (2b)
Build 2b left these open, because all measuring comes at the end. None of it is in the app: no code stays for a saving that isn't shown.
The code for 1 and 2, and the script that took the figures below, are commit `5a4bb6e7` of a local branch,
`blood-2b-memory`. It isn't pushed, and stays until step 12.

### To try
| | What | It goes in if |
| --- | --- | --- |
| 1 | Two pictures a window for the display to swap between, not Blood's three | the peak in a drag falls, and scrolling loses no frame by it |
| 2 | A hidden window gives up its pictures and shows one clear pixel | the hidden board or chat holds less, and pictures of the return show nothing empty or blurred |

1 is in, since 27 December 2026 (`two_pictures` in `shell/native/app.m`): 20 MB less in view and at the peak, and no more missed refreshes than with three.

### To measure
| | What | Why |
| --- | --- | --- |
| 3 | Start time, and the peaks while starting and in a drag | The trials were worse than Rust in all three |
| 4 | CPU and frames with spinners, in view and hidden | Hidden, both should be nothing |
| 5 | Memory each second while a menu of the menu bar is open for 8 seconds, or a window's edge is dragged | Blood then draws inside macOS's own loop. What its frames leave behind may stay until the menu closes or the user lets go, because `shell_drain` only runs between turns of our loop. A right-click menu isn't affected: nothing of ours draws behind it |
| 6 | `footprint`'s biggest groups, beside those of the Rust board | They say where a difference sits |

### How
[`scripts/measure`](../scripts/measure/README.md) has the rules for a disturbed run and for an empty chair. For memory, also:
- **Open the window at its final size**, and write down the size of every picture the app draws. A window made larger after it opened
  keeps a picture of the old size, which looks like a saving when it goes.
- Count `phys_footprint` of the app and its helpers.
- Start each app once before its first counted run. The first start of a bundle id held about 27 MB more, with two
  `MTLCompilerService` helpers beside it.
- Three runs each, in turns: before, after, and after without each change alone.
- Throw a run away when memory pressure isn't normal or swap moves, too.

Rust's figures so far, from one run (start: the middle of five) of the [board](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/board/README.md) and the [chat](https://github.com/sidpremkumar/clawban/blob/617d59128e52bc174308618057650d81fad909b1/blood/spikes/screen/README.md) in Rune:

| | In view | Hidden | Peak while starting | Peak in a drag | Start |
| --- | --- | --- | --- | --- | --- |
| Board | 68.3 MB | 48.5 MB | 192.0 MB | 230.0 MB | 152 ms |
| Chat | 216.0 MB with a spinner | 52.7 MB | 221 MB | none | none |

### What is known so far
From 11 minutes on a busy Mac on 22 December 2026. The window was enlarged after it opened, so **none of it is a before or an after**.

**Measured**
- The board in view held 32 MB of window pictures and 13 MB of heap, and 7.8 MB of graphics memory that isn't mapped.
- With the window at rest, two pictures or three made no difference.
- Trimming the scene, emptying the icon store and handing free memory back on hiding gained nothing. Neither did switching off AppKit's
  AutoFill: its helper never came up, with the switch or without. All of that is out again.
- A picture of 1400 x 900 at 2x takes 19.6 MB by macOS's `footprint` (1b).

**Not measured, so without figures**
- Hiding seemed to save memory. That was the leftover picture of the first size, so it was no saving. The board trial's hidden figure may
  have the same leftover in it.
- The drag peak was lower with two pictures. How much of that is one picture less, and how much the leftover, is open.
- The chat gave nothing back on hiding, perhaps because macOS keeps the picture last shown. The clear pixel is meant for that, and is
  untried.
