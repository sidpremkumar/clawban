# Trial: one real chat screen in Blood

**Yes, with conditions.** Blood 0.0.19, as released, carries the captain chat: 2,000 messages scroll within the frame
budget for CPU, idle CPU is close to nothing, and the tree a screen reader reads has the transcript, composer and button in it. The
conditions:

1. **The composer is a native `NSTextView`.** Blood's own input of several lines can't be typed in. With only Blood the
   answer for text input is **no**.
2. **The app runs its own main loop**, not Blood's `ui.app.Runner`, so that the native view, the message heights and the
   frame stay together.
3. **Text with links, code or coloured emoji needs about 120 lines of ours.** Blood breaks such lines and orders
   right-to-left ones (`ui.tokens.layout_rich`), but can't measure with real fonts there and has no view that draws the
   result. See [Rich text](#rich-text).
4. **Someone accepts, or builds, what is still missing:** selecting text in the transcript, a scroll bar, the trackpad's
   bounce, and Tab from the composer to the buttons.
5. **Anything that turns or pulses for long is a native layer, not Blood's.** See next.

**CPU and memory: this trial doesn't show that Blood lowers them.** Next to the Rust port's own chat in Rune, with one spinner of
the same size, in a 1400 × 900 window ([figures](#cpu-memory-and-start-time)):

- **Blood's spinner as it comes is worse**: 23.4% of a core, Rune 9.8%. Blood draws the whole window again 119 times a second for it.
- **Slowed to 29 frames a second, about the pace Clawban asks of Rune, Blood took 5.5%.** That needed a way round in our main loop.
- **As a Core Animation layer it took 0.03%**, the same as no spinner: 41 lines of native code. That is the big saving, and it
  isn't Blood's: a layer over a Rune window should do the same, which was not tried.
- **Worse when hidden**: Blood's spinner goes on costing 16.6%, Rune's stops (0.01%). Idle and hidden, Blood holds 104 MB, Rune 53 MB.
- **Scrolling is dear**: 31.3% of a core. Blood's own board took 16.9% and Rune's 17.4%, but those are boards, not chats.
- **Idle CPU is low, as Rune's is**: 0.03%. Memory is about 86 MB once it settles, and 213 to 225 MB whenever something moves, Rune's
  spinner included. The whole Rust app is at 0.05% and 119 to 126 MB, with far more in it.

Tried on 2026-12-22 on an Apple M3 Pro with macOS 26.5, against `feat/blood-port` at ff64587.

![The chat screen after sending a message](proof/chat.png)

## Run it

```sh
export PATH="$HOME/.blood/bin:$PATH"   # blood --version: 0.0.19
blood check && blood lint && blood test && blood test --asan && blood test --ubsan && blood build --release
./screen                                          # the chat; ./screen fields shows Blood's own two inputs
./screen bench                                    # frame times without a window, 85 seconds
scripts/play.sh chat scripts/drive/typing.txt /tmp/chat-trial    # also scrolling, access, proof, measure
scripts/play.sh fields scripts/drive/fields.txt /tmp/chat-trial
./screen spinner                                  # also spinner-calm and spinner-layer
scripts/play.sh spinner scripts/drive/spin.txt /tmp/chat-trial   # the spinner's frames; then frames.py /tmp/chat-trial
scripts/usage.sh /tmp/chat-trial ../../../rust/target/release/clawban-workbench   # CPU, memory, start; 12 minutes
```

`play.sh` puts the program in an app with the id `dev.clawban.spike.blood-chat` and plays a script of real `NSEvent`s into
it from inside, so it doesn't take the pointer. It does take the keyboard: it prints `SPOILED` when an event of the user's
got in or the window lost the keyboard, and then that run is thrown away.

## Pass marks

| Mark | Result | |
| --- | --- | --- |
| p99 frame under 8.33 ms | **Met for CPU.** 4.0 to 5.2 ms without a window, 5.8 to 6.3 ms in one | With the wait for the GPU counted too, a frame without a window took 8.1 to 11.6 ms at p99, which is over. In the window 119 of 120 frames a second were made |
| Idle CPU under 1% | **Met.** 0.03% of one core, 0.13% at most | Over 60 seconds, several runs |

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

Both tables are from before the text went through `layout_rich`. A third run after it was in the same range: p99 4.6 to 5.0 ms of CPU a
frame without a window (8.9 to 10.6 ms with the GPU), 6.26 ms in one, 119 frames a second.

- **Without a window** (`bench.blood`): one wheel event and one display tick a frame, 120 frames a second, ten seconds up
  and ten down. CPU is the thread's own, for a whole turn: input, update, breaking new lines, layout and encoding. The GPU
  is not in it, nor is how evenly frames reach the display.
- **In a window** (`measure.txt`, `frames.py`): Blood's hook after each encoded frame notes the time and the main thread's
  CPU.

**Next to Rune.** `rust/docs/spikes/board-drag.md` measured a board, not a chat, so this is a rough comparison of the same
kind of number (CPU a frame, no window, 1400×900, 120 a second, the same chip): the Rune board with 2,000 cards had p50 0.20, p95 0.42 and
p99 0.88 ms, and this chat has 2.5, 4.3 and 5.0 to 5.2. So a Blood chat frame costs several times what a Rune board frame
does, though both fit. How much of that is Blood and how much is the text can't be told without a Rune chat scrolled the
same way.

### CPU, memory and start time

Release build, 2,000 messages, a real 1400 × 900 window at 2x, M3 Pro. `scripts/usage.sh` and `usage.swift` are the board
trial's (`blood/spikes/board`), so its tables can be read beside this one. CPU is a share of one core. Memory is
`phys_footprint`, which `footprint -p PID` shows too. Both are read once a second from outside.

| Scene | Time | CPU, average and peak second | Memory, average and peak |
| --- | --- | --- | --- |
| Idle, visible | 60 s | 0.03%, 0.90% | 89.6, 197.3 MB; 86 at the end |
| Idle, hidden | 60 s | 0.03%, 1.03% | 103.9, 213.4 MB |
| Spinner, Blood's, at the display's rate | 60 s | **23.39%**, 28.39% | 223.2, 223.8 MB |
| Spinner, Blood's, slowed to 29 a second | 60 s | **5.52%**, 7.24% | 213.2, 213.3 MB |
| Spinner, a Core Animation layer | 60 s | **0.03%**, 1.04% | 91.9, 201.5 MB |
| Spinner, Blood's, window hidden | 60 s | 16.58%, 20.35% | 239.3, 243.8 MB |
| Scrolling, 4,800 points a second | 30 s | 31.28%, 36.38% | 221.8, 225.6 MB |
| Rune's chat with one spinner | 60 s | **9.84%**, 13.59% | 216.0, 216.2 MB |
| Rune's chat with one spinner, hidden | 60 s | 0.01%, 0.09% | 52.7, 53.1 MB |

The peaks of the idle rows are from the first seconds, before macOS takes back the memory of the last frames.

- **How often and how much Blood redraws for a spinner:** 119 times a second at the display's rate, and the whole window
  each time: every frame clears and draws the full 2,800 × 1,800 pixels, and Blood's Mac code has no way to draw a part (read in its
  source). That is about 2 ms of CPU a frame, for a spinner 9 points wide. Blood's kit spinner works the same way.
- **Slowed down** (`spinner-calm`) the main loop turns the display's ticks off, waits 33 ms and hands Blood a tick of its own;
  without that tick the frames are drawn and the spinner stands still. While it shows, other movement isn't in step with the display.
- **The layer** (`native/spinner.m`) made Blood draw no frames in ten seconds. macOS's window server turns it, and that work is in
  no figure here, nor is GPU time.
- **Start**, five runs: the window was on screen after 356, 197, 184, 227 and 216 ms, and the first frame was handed to macOS
  334, 171, 163, 200 and 196 ms after launch. The first run was of a freshly signed copy.
- **Most memory since the start**, in every scene: 280 to 313 MB, in the first seconds; Rune 221 MB.
- **A helper beside the app**, `com.apple.SafariPlatformSupport`, has 10 MB more and 0.00% CPU. The table leaves it out.

**The 173.8 MB reading** came from a run in the first, 560 × 820 window, which was otherwise at 64 to 66 MB. It is very
likely one redraw. At that size memory goes from 64 to 172 MB when a single frame is drawn and is back a second later (tried once, with a
click on an empty place). It is graphics memory: while a spinner turns, 174 of the 217 MB are the window's buffers
and the GPU's (`footprint`). In the run with the odd reading other windows opened and closed, which can make this one draw. What
drew that one frame was not recorded.

What limits these figures:

- One run a scene in the table; idle, hidden and scrolling were run before too and came out the same within half a percent of a core.
  Nothing was compiling, but other apps were open. One row, Rune's spinner, was first measured with the spinner scrolled out of
  sight; that run was thrown away.
- Rune's frames were not counted. Clawban asks it for 30 a second.
- **This app is far smaller than Clawban**, so a low figure doesn't show that Blood would save anything. A figure near or
  over the Rust app's says more.
- **The Rune rows are a chat, but another one**: the Workbench's made-up chat, with one tool running and its spinner 9 points wide.
  It is short, dark and has a sidebar, and its binary holds a dozen other panes. The 9%, 0.05% idle CPU and 119 to 126 MB of the whole
  Rust app were measured by others, in its own window.

## Gaps, and how each was closed

| Gap in Blood 0.0.19 | Closed by | Left over |
| --- | --- | --- |
| The editor of several lines is drawn, not typed in; Blood's Mac shell only asks macOS for input methods while a one-line field has the caret | `native/composer.m`: an `NSTextView` over a slot from `View.surface` | While the window is resized by hand Blood draws no frames if a native view is in it (from its source; not tried by hand). AppKit keeps the composer in place meanwhile |
| `ui.app.Runner` draws before the app can move a native view | Our loop in `main.blood`: step, place the view, present | About 60 lines every such app needs |
| No view for text with several looks in it, though the package has the layout for one | `text.blood` measures for `layout_rich` and turns its lines into rows of texts | See [Rich text](#rich-text) |
| A moving thing redraws the whole window at the display's rate, also when hidden | `native/spinner.m`, a Core Animation layer | Each such thing needs a slot and a layer |
| `View.scroll` keeps its offset when content shrinks (439) | `ui.VList` with our own wheel handling | No scroll bar, bounce or drag to scroll: 485 is open |
| Message heights aren't known until drawn | A guess, corrected by `VList.measured`, and the frame laid out again. What is being read stays still (a test) | Nothing |
| Grey emoji in text (681) | `View.icon`, with a clear text over it for screen readers | Spacing round an emoji is a little off |
| A click on something Blood drew takes the keyboard from the native view | `screen_composer_focus`, once nothing is pressed | Tab doesn't go from the composer to Blood's buttons, so they need the pointer or a screen reader |
| No Increase Contrast | `native/look.m` | Reduce Motion is the same few lines, not done |
| Text in the transcript can't be selected or copied (477) | A Copy button on code | **Not closed.** The smallest way round is a Copy button on each message; real selection would need a native text view for each message on screen |

### Rich text

Blood 0.0.19 has a layout engine for text with several looks, `ui.tokens.layout_rich`. A first version of this trial missed
it and broke the lines itself, in 47 lines. The trial now uses it, and it works. What that means for a plan:

| | Blood does it | We still write |
| --- | --- | --- |
| Where lines break, spaces at their ends, a word wider than a line | Yes | |
| Right-to-left text | Yes, the order of the runs (a test in Hebrew) | Setting such lines from the right |
| Boxes in a line, for emoji and icons | Yes. A full stop after one can end up on the next line | Finding the emoji: 28 lines |
| Measuring words with the real fonts | No. The engine only takes a measurer that touches nothing outside, and Blood's own goes through the window | Measuring every word beforehand into a table: about 50 lines |
| Drawing the result | No view takes it | A row of texts for each line, links as buttons: 34 lines |

**It saves no lines today: `text.blood` went from 96 to 123.** Our line breaker went, and feeding the engine takes more than that.
It is still the better way, because right-to-left text and long words come with it. If Blood let the engine measure with the
window's fonts, the 50 lines would go; if it also had a view for the result, nearly all but the emoji would: about 90 lines of the 157 this trial has for text with several looks.

## Tests and sanitizers

23 tests: the state, the line breaking, the screen run without a window through Blood's own input and layout, and two that
hold down what Blood itself doesn't do. All pass plain, with `--asan` and with `--ubsan`, with **no sanitizer findings**.
`blood lint` has nothing to say about this package; its 72 lines of advice are about Blood's own.

The unit tests don't reach the Objective-C. So the app was also built with each sanitizer, and `typing.txt`, `scrolling.txt`,
`access.txt` and `spin.txt` were played in it: no findings there either.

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
4. **Let `layout_rich` measure with the real fonts, and draw what it returns.** `RichMeasurer.measure_text` may have no
   effects and gets its measurer unchangeable, so neither `Window.measure_text` nor `View.measure_text` can be behind it, and
   no `View` takes a `RichLayout`. Every app that shows a link in a sentence has to measure each word first and place the runs itself.
5. **Draw a small moving thing without the whole window, or slower.** A 10-point stroke with a `Drift` keeps the display's ticks
   on and redraws everything: 23% of a core in a 1400 × 900 window on an M3 Pro, and 17% with the window hidden. A rate for a
   `Drift`, and no frames while hidden, would help most.
6. **Expose macOS's Increase Contrast and Reduce Motion.** A capability for reduced motion is reserved, but nothing in the
   Mac shell reads either.

## Size and time

| | Lines |
| --- | --- |
| The screen in Blood (`text`, `talk`, `app`, `view`, `main`) | 800 |
| Made-up messages, measuring, and Blood's own inputs to try | 204 |
| Tests | 326 |
| Native code the screen needs (`composer.m`, `look.m`, `spinner.m`, `screen.h`) | 227 |
| Native test driver (`drive.m`) | 253 |

About 45 minutes for the screen, by a coding agent, and later more than an hour for the CPU and memory figures, most of it
waiting for a quiet Mac.

The test driver, accessibility reader, capture script and `usage` scripts are adapted from the board trial (`blood/spikes/board`). If more window
trials follow, one shared copy belongs in the build plan.
