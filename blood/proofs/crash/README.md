# Blood proof: what happens when the app traps, and how the work comes back

A trap ends the whole app on the Mac. On the iPhone it ends only the call into Blood, and Blood's own view controller then
stays on screen without answering. With the code here both apps come back by themselves with the half-typed message, the
open card and one sentence about what happened. After three faults within a minute they stop starting themselves.

Tried on 2026-12-22 with Blood 0.0.19, macOS 26.5 on Apple silicon, and an iPhone 17 Pro simulator with iOS 26.5. Not tried: a real iPhone.

```sh
export PATH="$HOME/.blood/bin:$PATH" BLOOD_TOOLCHAIN=0.0.20
blood check && blood test && blood test --asan && blood test --ubsan
./proof.sh       # two minutes; needs Xcode, xcodegen and permission to record the screen
```

`proof.sh` keeps its Mac window behind the others and doesn't take the keyboard, and shows no Simulator window.

## Faults

Run with `./crash fault NAME` on the Mac and `Crash -fault NAME` in the simulator (`src/faults.blood`).

| Fault | Name | Mac | iPhone |
| --- | --- | --- | --- |
| Index or slice past the end | `index`, `slice` | Trap `bounds_check` | Call ends, app lives |
| Text cut inside a character | `utf8` | Trap `utf8_boundary` | Call ends, app lives |
| Number too big, or below zero | `overflow`, `below-zero` | Trap `integer_overflow` | Call ends, app lives |
| Division by zero | `divide` | Trap `division_by_zero` | Call ends, app lives |
| Shift too far | `shift` | Trap `shift_out_of_bounds` | Call ends, app lives |
| Sure of a value that isn't there | `nothing` | Trap `assertion_failed` | Call ends, app lives |
| `assert`, `requires`, `ensures` | same | Trap `assertion_failed`, `requires_violation`, `ensures_violation` | Call ends, app lives |
| Impossibly big allocation | `memory` | Trap `arena_out_of_memory`, placed in `std/vec.blood` | Call ends, app lives |
| Fault in a parallel task | `task` | Trap, with the right line | Call ends, app lives, but the line is lost (`<std.rt>`) |
| Endless recursion | `stack` | `SIGSEGV`, "possible stack overflow" | **App ends** |
| Bad memory access in native code | `native-read` | `SIGSEGV` | **App ends** |
| Objective-C exception, `abort()` | `native-throw`, `native-abort` | `SIGABRT` | **App ends** |

- **What a trap prints:** one line with kind, function, file and line, such as `blood trap: bounds_check in crash.fault at
  src/faults.blood:24: index 7 out of bounds for len 3`, then a backtrace on the Mac only.
- **On the Mac a trap ends the program with status 101 and leaves no macOS crash report**, and macOS says nothing to the user:
  the window is just gone. The faults with a signal do leave a macOS report.
- **Function names need `blood build --release --symbols`.** Without it, backtraces and macOS reports show bare addresses for
  Blood's functions. The first line of a trap is complete either way.
- Blood has no unwrap, so "unwrapping nothing" can only be written as an assert.
- `x.to_u8()` and its kind don't trap. They silently cut the number.

## Mac

The app starts a second copy of itself as a guard, which reads the app's standard error through a pipe and waits until the app
has ended. So it also notices faults in native code, and what Blood printed never reaches the disk as it was. The guard writes
the report and opens the app again. It holds 1.7 MB and used no measurable CPU.

| | Starts itself again | Waits for the user |
| --- | --- | --- |
| What the user sees | The window closes and is back; the new process was at work 65 to 103 ms after the fault, before its window shows | The window is gone without a word |
| Risk | A loop, so it stops after three | None |
| Text and screen | Back | Back, once the user opens it |

**Recommendation: start again.** It never does after a normal end or when something else ended the app (`kill -9`, Force Quit),
or when the report can't be written, since faults are counted by their reports. After the third fault it stays closed.
Opened by hand within that minute, it shows the board and not the last card, as that card may be the cause. The real app should also show
a message when it stays closed; this one doesn't.

## Unsent text

Each change is saved before the app does anything else that could fail. **At most lost:** on the Mac, what was typed in the one turn
of the main loop that traps, normally less than a frame; on the iPhone, the one change being handled. Saving took 0.2 to 0.3 ms on average for 100 to 10,000 characters and 0.8 ms for a million; the slowest was 8 ms. The file isn't
flushed to the disk, so a power cut can lose more. Text over 4 MB isn't saved, and the user is told. An unreadable file is put
aside as `work-broken.json` instead of being written over. The files are readable only by the user (0600, the temporary one too, tested on the real disk), and
what a save leaves when the app is killed in the middle is removed at the next start.

## iPhone

**Without our code** (`proof/phone-frozen.png`): the picture stays with the button still pressed, and no tap does anything. The app
doesn't close, and iOS doesn't say a word. The user has to swipe it away.

**With it:** every call into Blood goes through one function in `phone/main.m`, `ran`, which looks for a trap afterwards, writes the
report and shows a fresh screen in the same process, one for each fault. The third UI test counts them. An iPhone app can't start itself again, so this is the closest there is. After the third fault an alert says so, and only its button goes on.

- What the old screen held in memory isn't given back. How much that is wasn't measured.
- Faults that end the app send the user to the home screen. The next start brings the text back and says the app didn't close
  normally, but our report is missing: only Apple's has it.

### A tap can be lost

With the Mac's load above 100 the first UI test failed 2 of 2 times, always because the first tap after coming back to the app was
lost; on a calm Mac (load 14 and 17) it passed 2 of 2. The causes below were read in the source, not shown by a run. Blood's `ui`
package 0.0.19 (`ios/BloodViewController.m`, "BVC") can lose a tap in three ways, without a word:

1. **The app isn't active yet.** From "will resign active" to "did become active" every event is refused (BVC 210-222, 253). A
   finger that goes down in that time is never told to Blood, so lifting it presses nothing.
2. **The screen is laid out while the finger is down.** Becoming active always asks for that. It forgets the finger (BVC 218-221,
   230, 319) and sends a resize, even to the same size, and a resize cancels the press (`ios/surface.blood` 50-57).
3. **A frame is dropped while the finger is down,** at any time and not only after coming back. The next tick is then sent as a
   resize (BVC 113, 249), which cancels the press as in 2. Frames are dropped when the GPU or the screen has no room for one.

Only a run can tell whether iOS delivers a touch that early, and how often frames are dropped on a real iPhone. Our own code can
mend 3 with a few lines: treat a resize to the same size as a repaint. 1 and 2 sit in Blood's private view, so they need
our own view or a change in Blood. Nothing is mended here.

## The report

`crash-<time>.txt` in the app's own folder, readable only by the user, the newest ten:

```
When: 2026-12-23T03:46:29.36195Z
What: an index past the end (bounds_check)
Where: src/app.blood:39
Open for: 4 s
Calls:
  crash:crash.update
  crash_crash.run_window_057f2b0bc9d9b57a568ca5d1d74b2722301af2cc4
  main
```

Nothing is copied over just because it was printed. Only known kinds, relative `.blood` places and names of functions are kept
(`src/report.blood`). A test puts made-up secrets everywhere Blood or a library could print them. Its first run found a leak.
Apple's own reports are outside our control.

## Habits, for `blood/AGENTS.md`

- Read lists with `get_view(i)` and `let .Some(x) = … else { … }`. Write `v[i]` only where the line above proves `i`.
- Cut text only at `floor_char_boundary` or a place `find` gave. Never at a number from outside.
- Check anything from a file, the network or another program before use: ids that may be gone, lengths, ranges, sizes.
- `a - b` on unsigned numbers needs `a >= b` first. Use `checked_add` and its kind for sums of outside numbers.
- Check the range before `to_u8()` and its kind: they cut without a word.
- `assert` and `requires` are for our own mistakes, never for outside data.
- Give every input a limit, and refuse to write what you would refuse to read. No recursion over outside data without a depth limit.
- Save the user's work before acting on what they pressed. Never print messages, tokens or paths.
- On the iPhone send every call into Blood through one function that looks at `blood_last_trap_code()` afterwards.
- Ship with `--symbols`.
