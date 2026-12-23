# Trial: one real chat screen in Blood

**Yes, with conditions.** Blood 0.0.19, as released, carries the captain chat: 2,000 messages scroll within the frame
budget for CPU, idle CPU is close to nothing, and the tree a screen reader reads has the transcript, composer and button in it. The
conditions:

1. **The composer is a native `NSTextView`.** Blood's own input of several lines can't be typed in. With only Blood the
   answer for text input is **no**.
2. **The app runs its own main loop**, not Blood's `ui.app.Runner`, so that the native view, the message heights and the
   frame stay together.
3. **Rich text is ours to lay out.** A line with a link, code or a coloured emoji in it is broken and placed by this
   package.
4. **Someone accepts, or builds, what is still missing:** selecting text in the transcript, a scroll bar, the trackpad's
   bounce, and Tab from the composer to the buttons.

Tried on 2026-12-22 on an Apple M3 Pro with macOS 26.5, against `feat/blood-port` at b4b36bd.

![The chat screen after sending a message](proof/chat.png)

## Run it

```sh
export PATH="$HOME/.blood/bin:$PATH"   # blood --version: 0.0.19
blood check && blood lint && blood test && blood test --asan && blood test --ubsan && blood build --release
./screen                                          # the chat; ./screen fields shows Blood's own two inputs
./screen bench                                    # frame times without a window, 85 seconds
scripts/play.sh chat scripts/drive/typing.txt /tmp/chat-trial    # also scrolling, access, proof, measure
scripts/play.sh fields scripts/drive/fields.txt /tmp/chat-trial
scripts/idle.sh /tmp/chat-trial                   # CPU and memory, 5 minutes
```

`play.sh` puts the program in an app with the id `dev.clawban.spike.blood-chat` and plays a script of real `NSEvent`s into
it from inside, so it doesn't take the pointer. It does take the keyboard: it prints `SPOILED` when an event of the user's
got in or the window lost the keyboard, and then that run is thrown away.

## Pass marks

| Mark | Result | |
| --- | --- | --- |
| p99 frame under 8.33 ms | **Met for CPU.** 4.0 to 5.2 ms without a window, 5.8 and 6.1 ms in one | With the wait for the GPU counted too, a frame without a window took 8.1 to 11.6 ms at p99, which is over. In the window 119 of 120 frames a second were made |
| Idle CPU under 1% | **Met.** 0.03% and 0.13% of one core | Over 60 seconds, twice |

## Each part

| Part | Blood alone | With the code here | What was seen |
| --- | --- | --- | --- |
| Typing, several lines | No | Yes | `View.editor_in` takes focus, but typing changes nothing and no caret is drawn (a test and `fields.txt`). `View.text_field` works, for one line |
| Undo and redo | One line only, not tried | Yes | ⌘Z and ⇧⌘Z |
| Selection by mouse and keyboard | One line: ⌘A only tried | Yes | A drag, a double click, ⌘A, ⇧⌥← |
| Copy, cut and paste | One line only, not tried | Yes | Against the real pasteboard, with emoji and Japanese in it |
| Emoji | Partly | Yes | A family emoji is deleted as one. In Blood's own text an emoji is a grey outline (issue 681); drawn as `View.icon` it is in colour |
| Dead key, ⌥E then E | One line: yes | Yes | é, with the accent shown while it waits |
| Japanese input | No for several lines | Partly | No input method is turned on on this Mac, and that is the user's setting. The calls one makes (`setMarkedText`, `insertText`) work. A real one was not tried |
| Wheel | Yes | Yes | The app gets the wheel and moves the list |
| Stay at the end when a message arrives | No | Yes | It follows at the end. Scrolled up, nothing moves and "New reply below" shows |
| Content gets shorter | No for `View.scroll` | Yes | Issue 439 is real: the offset stays at 700 where 100 is the most (a test). `ui.VList` keeps it within the content |
| Theme switch | Yes | Yes | The native view follows through its `appearance` |
| Larger text | Yes | Yes | 75% to 200%, by the app's own buttons. macOS has no setting for text size that such an app could read, and Blood reads none |
| Increase Contrast | No | Partly | Blood doesn't read it; `native/look.m` does. See below |
| Accessibility tree | Mostly | Mostly | See below |
| VoiceOver | Not tried | Not tried | It would have talked over whoever uses this Mac. Only the tree was read |

### Accessibility

Read from outside with `scripts/ax.swift`, as VoiceOver reads it:

| Part | Role | Label | Value |
| --- | --- | --- | --- |
| Transcript | `AXList` | none; Blood has no way to give one | `Conversation`, set by us as a way round |
| A message | `AXRow`, `AXIndex` its number in all 2,000 | none | none; its words are `AXStaticText` inside |
| A link in a message | `AXButton` | `the harbour notes` | none; Blood has no link role |
| Composer | `AXTextArea` | `Message` | the draft |
| Send | `AXButton` | `Send ⌘⏎` | none |

Pressing a button through accessibility works (`scrolling.txt` does it). Only the rows near the view are in the tree, as
in any long list. A sentence with a link in it is read in pieces, one for each part. Every element offers `AXPress`, also
plain text, which is Blood's doing.

**Increase Contrast.** The app reads it from `NSWorkspace`, and macOS's notice of a change does reach a running app. That
the screen then changes and changes back was seen by pretending, from the test driver, that it was on. The real switch was
not used: macOS protects the preference from being written by a program, and System Settings was open with the user's own
session. To finish the check, turn it on in System Settings → Accessibility → Display with `./screen` open. Setting it
through a private call sent the notice but left the value off, so nothing was left changed.

## Measurements

Release build (`blood build --release`), 2,000 messages, 20 points a frame unless it says fast (200).
No other build ran during the frame measurements; the load average was 4 to 5. Two runs each, both shown, and no user
event got into the window runs.

| CPU a frame, no window | p50 | p95 | p99 | max |
| --- | --- | --- | --- | --- |
| 560×820 | 2.25 / 1.94 ms | 3.73 / 3.46 | 4.65 / 4.04 | 6.18 / 5.86 |
| 560×820, fast | 2.62 / 2.65 | 3.85 / 3.85 | 4.64 / 4.57 | 5.95 / 5.84 |
| 1400×900 | 2.54 / 2.55 | 4.25 / 4.30 | 4.98 / 5.15 | 6.58 / 7.93 |
| 1400×900, fast | 2.55 / 2.80 | 3.83 / 3.95 | 4.75 / 4.95 | 6.49 / 6.28 |

| Wall time a frame, no window, with the wait for the GPU | p50 | p95 | p99 | Over 8.33 ms, of 2,400 |
| --- | --- | --- | --- | --- |
| 560×820 | 4.21 / 3.49 ms | 7.43 / 5.97 | 8.97 / 8.05 | 61 / 21 |
| 560×820, fast | 4.32 / 4.29 | 6.96 / 6.93 | 8.78 / 8.76 | 40 / 35 |
| 1400×900 | 4.82 / 5.52 | 8.10 / 9.64 | 9.99 / 11.05 | 107 / 222 |
| 1400×900, fast | 4.87 / 5.19 | 8.18 / 8.44 | 11.60 / 9.92 | 110 / 126 |

| In the window, 560×820, 120 Hz display, 20 s | p50 | p95 | p99 | max |
| --- | --- | --- | --- | --- |
| CPU of the main thread between frames | 2.72 / 2.63 ms | 4.20 / 4.19 | 6.13 / 5.81 | 8.47 / 7.43 |
| Time between frames | 8.31 / 8.32 | 9.42 / 9.47 | 9.65 / 11.72 | 27.38 / 20.98 |

The window made 2,384 and 2,385 frames in 20 seconds, 119 a second. 16 and 20 gaps were longer than 12.5 ms, each about a
missed refresh.

| At rest | |
| --- | --- |
| CPU over 60 s | 18.8 ms (0.03% of one core); 80.5 ms (0.13%) in a run where other windows opened and closed meanwhile |
| CPU to open, up to 5 s | 151 and 154 ms |
| First frame, CPU, no window | 7 to 20 ms |
| Memory at 5 s | 63.6 MB |
| Memory after 5 minutes | 65.6 MB |

One reading at 65 seconds in the 5-minute run said 173.8 MB. It was back at 65.6 MB by the end, and a second run, read every
five seconds, never went over 65.5 MB. What it was is not known.

- **Without a window** (`bench.blood`): one wheel event and one display tick a frame, 120 frames a second, ten seconds up
  and ten down. CPU is the thread's own, for a whole turn: input, update, breaking new lines, layout and encoding. The GPU
  is not in it, nor is how evenly frames reach the display.
- **In a window** (`measure.txt`, `frames.py`): Blood's hook after each encoded frame notes the time and the main thread's
  CPU.
- **Idle and memory** (`idle.sh`): from outside, by `proc_pid_rusage`. The footprint is what Activity Monitor shows.

**Next to Rune.** `rust/docs/spikes/board-drag.md` measured a board, not a chat, so this is a rough comparison of the same
kind of number (CPU a frame, no window, 1400×900, 120 a second, the same chip): the Rune board with 2,000 cards had p50 0.20, p95 0.42 and
p99 0.88 ms, and this chat has 2.5, 4.3 and 5.0 to 5.2. So a Blood chat frame costs several times what a Rune board frame
does, though both fit. How much of that is Blood and how much is the text can't be told without a Rune chat measured the
same way. It has no numbers for idle CPU or
memory, so there is nothing to compare those with.

## Gaps, and how each was closed

| Gap in Blood 0.0.19 | Closed by | Left over |
| --- | --- | --- |
| The editor of several lines is drawn, not typed in; Blood's Mac shell only asks macOS for input methods while a one-line field has the caret | `native/composer.m`: an `NSTextView` over a slot from `View.surface` | While the window is resized by hand Blood draws no frames if a native view is in it (from its source; not tried by hand). AppKit keeps the composer in place meanwhile |
| `ui.app.Runner` draws before the app can move a native view | Our loop in `main.blood`: step, place the view, present | About 60 lines every such app needs |
| No text with several looks in it | `text.blood` breaks the lines | Kerning across two looks, and right-to-left text, are not handled |
| `View.scroll` keeps its offset when content shrinks (439) | `ui.VList` with our own wheel handling | No scroll bar, bounce or drag to scroll: 485 is open |
| Message heights aren't known until drawn | A guess, corrected by `VList.measured`, and the frame laid out again. What is being read stays still (a test) | Nothing |
| Grey emoji in text (681) | `View.icon`, with a clear text over it for screen readers | Spacing round an emoji is a little off |
| A click on something Blood drew takes the keyboard from the native view | `screen_composer_focus`, once nothing is pressed | Tab doesn't go from the composer to Blood's buttons, so they need the pointer or a screen reader |
| No Increase Contrast | `native/look.m` | Reduce Motion is the same few lines, not done |
| Text in the transcript can't be selected or copied (477) | A Copy button on code | **Not closed.** The smallest way round is a Copy button on each message; real selection would need a native text view for each message on screen |

## Tests and sanitizers

21 tests: the state, the line breaking, the screen run without a window through Blood's own input and layout, and two that
hold down what Blood itself doesn't do. All pass plain, with `--asan` and with `--ubsan`, with **no sanitizer findings**.
`blood lint` has nothing to say about this package; its 72 lines of advice are about Blood's own.

The unit tests don't reach the Objective-C. So the app was also built with each sanitizer, and `typing.txt`, `scrolling.txt`
and `access.txt` were played in it: no findings there either.

A test that had to fail (`5 == 6` messages) was added, was reported as failed with exit code 1 in all three modes, and was
removed.

## Not tried

- VoiceOver itself, a real input method, a real trackpad, the real Increase Contrast switch, and resizing by hand.
- A code block wider than the screen: it is cut off, and can't be scrolled sideways. Copy takes all of it.
- Images, tables and the model chips the real screen has.
- Intel Macs, other macOS versions, more than one window.

## Drafts for the Blood repo, not filed

1. **`View.editor_in` can't be typed in on macOS.** Mount a `ui.SharedDocument`, draw it with `View.editor_in`, click it and
   type. Focus moves there, but no caret shows and the document stays as it was; `Scene.edit_document` is never called
   from input. `blood_gaps_tests.blood` has it as a test.
2. **No name for a list or group.** `View.describe` sets a value, and there is no way to set a label, so an `AXList` can
   only be named through its value.
3. **`View.icon` is not in the accessibility tree**, not even with `View.describe`, so an emoji or symbol drawn as one is
   silent.
4. **Expose macOS's Increase Contrast and Reduce Motion.** A capability for reduced motion is reserved, but nothing in the
   Mac shell reads either.

## Size and time

| | Lines |
| --- | --- |
| The screen in Blood (`text`, `talk`, `app`, `view`, `main`) | 725 |
| Made-up messages, measuring, and Blood's own inputs to try | 204 |
| Tests | 305 |
| Native code the screen needs (`composer.m`, `look.m`, `screen.h`) | 186 |
| Native test driver (`drive.m`) | 233 |

About 45 minutes from start to finish, by a coding agent, part of it waiting for a quiet Mac.

The test driver, accessibility reader and capture script are adapted from the board trial (`blood/spikes/board`).
