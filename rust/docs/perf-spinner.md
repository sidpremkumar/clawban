# What a spinner costs

While an agent works, something in the window moves for hours. Rune draws the whole window again for every step of it,
30 times a second. This is what that cost, and what it costs now that macOS's Core Animation turns those things.

**So far:** in a pilot and one run a scene, the app with something moving in it used about as much CPU as with nothing
moving, 0.03% of a core, where it used 6 to 11% before. That is too few runs for a verdict. The full comparison, three
runs a scene, visible and hidden, follows at the end of the project.

## How it was measured

- **Machine:** Apple M3 Pro, macOS 26.5, on mains power, one display. The Mac was not quiet: other programs of its user
  ran, so the load average and the whole Mac's CPU (100% is one core) are beside each run. The script doesn't start
  beside a build, a check or a simulator, and throws away a run in which one begins.
- **Before:** `main` at 8c26a66e plus the scenes below. **After:** this change on the same `main`. Both built with
  `cargo build --release -p clawban-mac -p clawban-workbench`. Building the Workbench along turns on Rune's `tooling`
  feature, without which a release build ignores `--size`; the app that ships doesn't have it.
- **Window:** `clawban --demo --size 1400x900 --scene NAME`, made-up data, its own empty `CLAWBAN_HOME`, dark, in front
  and with the keyboard.
- **Figures:** CPU is the process's user and system time (100% is one core); its peak is the busiest second. Memory is
  the physical footprint. Both come from outside the process, once a second for 20 s, 8 s after the start, with the
  program PR #374 measured its trial with.

| Scene | What moves |
| --- | --- |
| `rest/idle` | Nothing |
| `rest/agent-elsewhere` | One spinner, in the sidebar |
| `board/busy` | The same, and a working card: the light round it and its claw |
| `captain/tool-running` | A chat with a running tool: spinners in the chat, the sidebar and the header, and the card behind |

## The pilot

One spinner in the sidebar and nothing else changed yet, one run of 18 s each. The load wasn't written down.

| Build | CPU average | CPU peak | Memory average |
| --- | --- | --- | --- |
| before | 10.77% | 14.17% | 192 MB |
| after | 0.04% | 0.06% | 69 MB |

## The runs that finished

Visible, one at a time, nine of the 24 planned. Someone came back to the Mac in the tenth, which ended it. Another
build, of 14 s, ran shortly before the first of them (`rest/agent-elsewhere`, before).

| Scene | Build | Run | CPU average | CPU peak | Memory average | Memory peak | Load, start to end | Whole Mac's CPU |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `rest/idle` | before | 1 | 0.03% | 0.07% | 69 MB | 69 MB | 4.98 to 4.11 | 169% |
| `rest/idle` | after | 1 | 0.03% | 0.05% | 69 MB | 69 MB | 4.11 to 3.74 | 206% |
| `rest/idle` | before | 2 | 0.04% | 0.07% | 69 MB | 69 MB | 5.07 to 4.61 | 140% |
| `rest/agent-elsewhere` | before | 1 | 5.89% | 8.49% | 192 MB | 192 MB | 6.10 to 5.21 | 298% |
| `rest/agent-elsewhere` | after | 1 | 0.03% | 0.07% | 69 MB | 69 MB | 3.68 to 3.26 | 214% |
| `board/busy` | before | 1 | 7.92% | 11.24% | 195 MB | 195 MB | 3.26 to 3.85 | 181% |
| `board/busy` | after | 1 | 0.03% | 0.05% | 72 MB | 72 MB | 3.85 to 5.08 | 547% |
| `captain/tool-running` | before | 1 | 6.08% | 11.61% | 219 MB | 219 MB | 5.08 to 6.29 | 552% |
| `captain/tool-running` | after | 1 | 0.03% | 0.08% | 92 MB | 92 MB | 6.29 to 4.90 | 225% |

Hidden, all eight side by side, three rounds. **These don't show what a hidden window costs:** the script didn't check
that the windows were hidden, and the figures of `captain/tool-running` before, in rounds 2 and 3, look like those of a
visible one. They are here so that nothing is left out. Load, start to end: 4.49 to 6.09, 6.09 to 4.98, 4.98 to 4.98;
the whole Mac's CPU: 300%, 204%, 259%.

| Scene | Build | Round 1 | Round 2 | Round 3 |
| --- | --- | --- | --- | --- |
| `rest/idle` | before | 0.00%, 47 MB | 0.01%, 50 MB | 0.00%, 49 MB |
| `rest/idle` | after | 0.01%, 48 MB | 0.03%, 68 MB | 0.00%, 47 MB |
| `rest/agent-elsewhere` | before | 0.00%, 48 MB | 0.01%, 49 MB | 0.00%, 47 MB |
| `rest/agent-elsewhere` | after | 0.00%, 49 MB | 0.01%, 49 MB | 0.00%, 49 MB |
| `board/busy` | before | 0.00%, 51 MB | 0.01%, 52 MB | 0.00%, 51 MB |
| `board/busy` | after | 0.00%, 49 MB | 0.01%, 52 MB | 0.00%, 52 MB |
| `captain/tool-running` | before | 0.00%, 51 MB | 8.88%, 196 MB | 5.96%, 196 MB |
| `captain/tool-running` | after | 0.00%, 53 MB | 0.05%, 73 MB | 0.00%, 53 MB |

## Still to be measured

- Three runs a scene, and hidden windows with a check that they are hidden.
- WindowServer, macOS's compositor, which does the moving now. The script rounded its figure to 5% of a core, too
  coarsely to say whether it works more or less than before.

## How it works

`clawban-kit/src/effects/native` is one module with one way in. Screens still call `spinner(...)`, `pulse_dot(...)`,
`running_border(...)` and `claw(...)`. In a window of the Mac app each of these puts a Core Animation layer in one of
Rune's native slots (`El::native_view`): Rune lays the slot out, clips it and cuts out what lies over it, macOS turns
the layer, and the app sleeps. Everywhere else they draw as before.

Rune still draws these, at the old cost:

- everything while a sheet or another modal is open, since Rune shows no native slot under one;
- a card or column in hand, since Rune tilts and enlarges it and a slot doesn't turn with it;
- short waits: the shimmer of a board or a list that loads, the loading bar;
- the tray's popover, the Getting Started tour, the Workbench, the iPhone app, and pictures taken without a window.

A test goes through every scene of the app and fails if Rune draws one again and again that isn't on this list.

## It looks the same

Before is above, after below, a quarter of a second apart. The two weren't started together, so they are at different
points of their turn.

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
| Hidden window | It turns when shown again. Its CPU is still to be measured | Picture |
| Reduce Motion | As before: only the spinner turns | Test |
| VoiceOver, clicks, the Tab key | Passed over; what is under it gets the click | Test |

![Cut off at a list's edge, and a popover over the list](perf-spinner/clipping.png)
![A carried card, a moved column and a sheet](perf-spinner/carried-and-sheet.png)

## Not measured or tried

- The shipped build, without Rune's `tooling` feature; an Intel Mac; battery drain; a run of hours.
- A window covered by another one.
- Reduce Motion, text scaling and a changed theme colour in a real window. The tests cover them.
- What scrolling costs while a layer is in view.
