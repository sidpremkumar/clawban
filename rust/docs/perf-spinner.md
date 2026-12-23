# What a spinner costs

While an agent works, something in the window moves for hours. Rune draws the whole window again for every step of it, 30
times a second. This is what that cost, and what it costs now that macOS's Core Animation turns those things.

**Result:** OPEN: to be filled in from the measurement.

## How it was measured

- **Machine:** Apple M3 Pro, macOS 26.5, on mains power, one display. Nothing else was building, testing or simulating: the
  script doesn't start beside such a process and throws away a run in which one begins. The load average is beside each run.
- **Before:** `main` at 8c26a66e plus the scenes below. **After:** 2c620539. Both built with
  `cargo build --release -p clawban-mac -p clawban-workbench`. Building the Workbench along turns on Rune's `tooling`
  feature, without which a release build ignores `--size`; the app that ships doesn't have it. Both sides were built alike.
- **Window:** `clawban --demo --size 1400x900 --scene NAME`, made-up data, its own empty `CLAWBAN_HOME`, dark.
- **Figures:** CPU is the process's user and system time (100% is one core); its peak is the busiest second. Memory is the
  physical footprint. Both come from outside the process, once a second for 20 s, 8 s after the start. The program is the
  one PR #374 measured its trial with. WindowServer is the share of a core macOS's compositor used meanwhile, for everything
  on the screen, as Core Animation's work is done there and not in the app.
- **Order:** before and after in turn, three runs of 20 s each. Hidden windows ran side by side, visible ones one at a time. Every run is in the tables. Where three runs
  differ among themselves by more than before differs from after, it says "no measurable difference".

| Scene | What moves |
| --- | --- |
| `rest/idle` | Nothing |
| `rest/agent-elsewhere` | One spinner, in the sidebar |
| `board/busy` | The same, and a working card: the light round it and its claw |
| `captain/tool-running` | A chat with a running tool: spinners in the chat, the sidebar and the header, and the card behind |

## Before

OPEN

## After

OPEN

## How it works

`clawban-kit/src/effects/native` is one module with one way in. Screens still call `spinner(...)`, `pulse_dot(...)`,
`running_border(...)` and `claw(...)`. In a window of the Mac app each of these puts a Core Animation layer in one of Rune's
native slots (`El::native_view`): Rune lays the slot out, clips it and cuts out what lies over it, macOS turns the layer, and
the app sleeps. Everywhere else they draw as before.

Rune still draws these, at the old cost:

- everything while a sheet or another modal is open, since Rune shows no native slot under one;
- a card or column in hand, since Rune tilts and enlarges it and a slot doesn't turn with it;
- short waits: the shimmer of a list that loads, the loading bar;
- the tray's popover, the Getting Started tour, the Workbench, the iPhone app, and pictures taken without a window.

A test goes through every scene of the app and fails if Rune draws one again and again that isn't on this list.

## It looks the same

Before is above, after below, a quarter of a second apart. The two weren't started together, so they are at different points
of their turn.

A working card, dark and light:

![A working card before and after, dark](perf-spinner/card-dark.png)
![A working card before and after, light](perf-spinner/card-light.png)

The pulsing dot: before and after in dark, then before and after in light:

![The pulsing dot before and after](perf-spinner/dot.png)

The spinners in the sidebar, on a tool and above the composer, light:

![Three spinners before and after, light](perf-spinner/spinner-light.png)

## The awkward cases

"Test" is in `effects/native/tests.rs` or `apps/mac/src/screens/native_tests.rs`.

| Case | What happens | Shown by |
| --- | --- | --- |
| Scrolling, a list's edge | Cut off at the edge, like the text beside it | Test, picture |
| Popover or menu over it | Cut out where the popover lies | Test, picture |
| Sheet over it | Rune draws it while the sheet is open, dimmed with the rest | Test, picture |
| A card or column being dragged | Rune draws it, tilted with the card | Test, picture |
| Window resize | The slot follows its card | Test |
| Light, dark, a changed colour | A new layer in the new colour | Test; picture of light and dark |
| Text scaling | The slot has the spinner's size at every scale | Test |
| Several windows | Each has its own layers | Test |
| The view goes away | Its layers are let go. After closing and opening the window again only its own five are there | Test, `heap` |
| Hidden window | No CPU to speak of, and it turns when shown again | Measured, picture |
| Reduce Motion | As before: only the spinner turns | Test |
| VoiceOver, clicks, the Tab key | Passed over; what is under it gets the click | Test |

![Cut off at a list's edge, and a popover over the list](perf-spinner/clipping.png)
![A carried card, a moved column and a sheet](perf-spinner/carried-and-sheet.png)

## Not measured or tried

- The shipped build, without Rune's `tooling` feature; an Intel Mac; battery drain; a run of hours.
- A window covered by another one.
- Reduce Motion, text scaling and a changed theme colour in a real window. The tests cover them.
- What scrolling costs while a layer is in view.
