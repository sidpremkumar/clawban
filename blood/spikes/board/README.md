# Blood trial: board drag, right-click and a web view canvas

Can a Blood 0.0.19 window do the three interactions Blood looks weakest at? Blood is used as released, with small
Apple-native files beside it.

| Part | Verdict | Native code it took |
| --- | --- | --- |
| Dragging a card between columns | **Yes** | None |
| Right-click menus | **Yes, with native code.** Blood alone never sees a right click | 102 lines, `native/menu.m` |
| HTML canvas in a web view, popovers over it | **Yes, with native code.** While Blood scrolls the page around, it trails by a frame | 127 lines, `native/page.m` |

The pass mark, p99 under 8.33 ms a frame: met for the work a frame takes, 1.12 ms of CPU time headless and
6.30 ms with the wait for the GPU. In a real window two of three runs also showed about 1% late frames; see
[Frame times](#frame-times).

Not tried: VoiceOver by ear, a real trackpad, and dragging the window's edge by hand. See [Not tried](#not-tried).

## Run it

```sh
export PATH="$HOME/.blood/bin:$PATH"   # blood 0.0.19
blood check && blood lint && blood test && blood test --asan && blood test --ubsan && blood build
./board          # four columns; also: long (2,000 cards), two (two windows), page (the web view), bench
scripts/play.sh board scripts/drive/drag.txt OUT && scripts/ax-check.py OUT
```

`play.sh` puts the binary in an app with the id `dev.clawban.spike.blood-board` and plays a script of events into it.
All cards are made up, and nothing is saved.

![A held card and the gap under it](proof/drag.png)
![The menu for the card under the pointer](proof/menu.png)
![A popover over the web page](proof/canvas.png)

## Drag

| Case | Result |
| --- | --- |
| Between columns, within one, into an empty one | Works |
| A gap opens where the card would go | Works: each row near it has a spring (`View.spring`) |
| Landing | Works: the held card springs into its gap, then becomes a row again without a jump |
| Escape, or a drop outside the columns | The card springs back and no data moves |
| Scrolling at the edges | Works: the last 56 points, up to 1,080 points a second |
| Keyboard | Arrows, Home and End move; Space or Return lifts and drops; Escape puts back; Shift-F10 opens the menu |
| 2,000 cards in one column | Only the rows in view are drawn |

The rules for when a card moves are one pure function, `drag_step` in `drag.blood`. It knows nothing of drawing or
positions. `layout.blood` has the geometry, also pure.

Four things the design had to work around:

- **Input sits on the board, not on the cards.** Blood silently drops a drag when the node that holds it goes away, and
  a card's row does go away when its column scrolls. So the board takes the pointer and finds the card by arithmetic.
- **The app scrolls its own columns**, so they have no scroll bar and no bounce at the ends.
- **Card heights must be known before layout**, as in the Rune port. Each word is measured once and lines are counted
  from that.
- **A popover fills what it is declared in**, so it has to share a full-window stack with the rest. Before it did, it
  neither covered the window nor stopped clicks behind it.

### Frame times

A 20-second drag, up and down through the 2,000-card column with the edges scrolling it: release build, M3 Pro, a 1400 × 900
window at 2x, 120 frames a second. All in milliseconds. Every kept run is listed.

| Run | p50 | p95 | p99 | Max | Frames over 8.33 |
| --- | --- | --- | --- | --- | --- |
| Headless 1, CPU time | 0.38 | 1.43 | 1.62 | 1.96 | 0 of 2,400 |
| Headless 2, CPU time | 0.39 | 0.88 | 0.97 | 1.28 | 0 |
| Headless 3, CPU time (the middle p99) | 0.66 | 1.04 | **1.12** | 1.51 | 0 |
| Headless 1, with the wait for the GPU | 3.90 | 5.30 | 5.74 | 24.43 | 7 |
| Headless 2, with the wait for the GPU | 3.43 | 4.34 | 4.98 | 11.42 | 7 |
| Headless 3, with the wait for the GPU | 3.81 | 5.53 | **6.30** | 9.17 | 2 |
| Rune's trial, headless, CPU | 0.20 | 0.42 | 0.88 | | |

The same drag in a real window, played by `drive.m`. CPU time here is everything the main thread did between two frames.

| Run | CPU p50 | CPU p95 | CPU p99 | CPU max | Between frames, p99 | Frames a second | Gaps over 12.5 ms |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Window 1 | 0.58 | 1.38 | 1.69 | 1.85 | 12.40 | 119.1 | 24 |
| Window 2 | 0.89 | 1.98 | 2.42 | 2.95 | 9.38 | 120.0 | 0 |
| Window 3 | 1.08 | 2.23 | **2.60** | 4.21 | 9.54 | 119.1 | 17 |

**The mark is met for the work a frame takes, not for the time between frames.** That time follows the display, so it sits
at 8.33 and its p99 can't be under it. What matters there is the late frames: two of three window runs had 17 and 24 of
them, about 1% or fewer. The main thread was busy for at most 4.21 ms in any of these frames, so its own work doesn't explain
them. The cause was not found; other apps were using the Mac.

How this differs from Rune's method: Rune timed CPU work only, without a window. A headless Blood window still draws
through Metal and waits for the GPU, so the CPU rows are the ones to compare. On those Blood takes about 1.3 times Rune's
p99 and three times its p50. The scenes are alike, not the same.

Runs were dropped, by a rule set before measuring, when another build ran during more than one of the samples taken
every two seconds, or when the real pointer or a lost focus broke the drag: three headless and three window runs. The
dropped window runs were no worse than the kept ones (9.15 to 10.29 ms p99 between frames).

### Accessibility

`scripts/ax.swift` reads the window's tree from another process, through the interface VoiceOver uses.
`scripts/ax-check.py` checks it: a card's column, its place among the rows, and the row's `AXIndex`.

| After | Tree shows the card in its new column and place |
| --- | --- |
| A mouse move to another column, within one, into an empty one | Yes, 3 of 3 |
| Escape, and a drop over nothing | Yes, back where it was |
| A keyboard move, and one put back | Yes, 2 of 2 |

Announcements ("Dropped. Doing, 3 of 6") are handed to Blood's `a11y_announce`; nobody listened to them.
**VoiceOver itself was not tried.**

## Right-click

Blood's shell passes right clicks to AppKit and never to the app. `menu.m` picks them up first and posts them back to
Blood as right-button events through `blood_ui_post_event`, which Blood exports. Blood then finds the node under the
pointer itself, so **the native code never needs to know which card is there**. The card's handler answers, and a native
`NSMenu` opens at that point.

| Case | Result |
| --- | --- |
| A card | Its menu, at the pointer |
| Between cards, or an empty column | No menu |
| A scrolled column | The right card |
| A card partly under a popover | The part that shows opens its menu; the popover's panel doesn't |
| Control-click | Works, and needs no native code to detect: Blood sends a left press with Control |
| A second window, and the first one after it | Each opens its own card's menu |
| A popover that lies over the web view | The popover gets the click |
| The web page | Keeps WebKit's own menu ("Reload") |
| Picking an entry with the keys, then dragging | The card moves, and the next drag works |
| The menu through accessibility | Pressing the card's More button opens it |

An `NSEvent` monitor, the first attempt, passed every case but one: it never saw a right click on a popover over the web
view, because Blood's shell drops that click before monitors run. So `menu.m` makes `NSApp` its own subclass of
`NSApplication` and reads the click as it leaves the event queue.

What stays fragile:

- `board_start` must run before Blood opens anything, or `NSApp` is already made. It says so on stderr if it is late.
- Blood's event numbers are copied into `board.h`. They are not a promised interface.
- Blood's own views are told from hosted ones by their class names, which start with `Ui`.
- A window with Blood's interface zoom set would need its points scaled. The trial doesn't use zoom.
- Blood's loop stands still while the menu is open, so animations and timers in every window wait.

## Web view

`page.m` adds a `WKWebView` to the window. Blood lays out an empty slot for it (`View.surface`) and the app moves the web
view there after each turn. Blood already draws popovers in a layer above such views.

| Case | Result |
| --- | --- |
| A message each way | Works |
| Network | Blocked. The page tries `fetch`, an image, a WebSocket and a link; a listener on that port got no connection from it, and did get one from `curl` |
| Popover over it | Drawn on top; its button works |
| Modal over it | Drawn on top, page dimmed |
| Click outside the popover, on the page | Closes the popover; the page doesn't get the click |
| Escape, after the page had the keyboard | Closes the popover, and the modal |
| Wheel at the end of the page | Goes on to the scroll around it, both ways |
| Window resize | Page follows and lays out again. Tried by setting the size, not by dragging the edge |
| Text selection | Works |

The Rune port had to make its web view inert for the outside click and Escape. Blood needs nothing for either.

**The page trails by a frame when Blood scrolls it.** Blood draws a frame and then waits for the next event before the
app can move the web view. At first the page stayed behind until something else happened. Now the app asks for a turn
without a wait whenever a frame is due, which leaves one frame.

## Gaps, and the smallest way around each

| Gap in Blood 0.0.19 | Way around it without a patch |
| --- | --- |
| Right clicks never reach the app | `native/menu.m`, as above |
| No web view | `native/page.m`, as above |
| Nothing runs between drawing a frame and waiting, so a hosted view trails by a frame | One extra turn, as above. Native code can't remove the last frame: it doesn't know the slot's new place sooner. Canvases that fill a pane and don't scroll with Blood never show it |
| The wheel over a hosted view goes only to that view | The `WKWebView` subclass forwards it once the page has no room left |
| No accessibility actions of one's own, so no "Move right" on a card. The Rune port has four | A More button on each card opens the menu with the moves. Real actions would mean native elements in Blood's tree, which was not tried |
| A row can't be marked selected, only the text or button declared last | The mark goes on the card's title |
| Scroll bar and bounce, given up by scrolling columns in the app | A bar can be drawn in Blood. Bounce would be the app's own spring. Neither was built |

## Checks

- `blood test`: 28 tests, also passing with `--asan` and `--ubsan`. A test made to fail (`0 != 7`) was reported as
  failing, plain and with `--asan`, and then removed.
- The unit tests don't run the Objective-C. So the app was also built with `--asan` and with `--ubsan`, and the drag,
  right-click, two-window and page scripts were played through both: no sanitizer reports.
- The scripts send real `NSEvent`s from inside the app (`native/drive.m`, test only), so they don't move the user's
  pointer. The Mac was in use, and a real pointer move or a lost window focus can end a scripted drag. That spoiled some
  runs: `drive.m` now prints `SPOILED` when it sees one, and those runs were repeated. One bad run came before
  it logged lost focus, so its cause is likely but not confirmed.

## Not tried

- VoiceOver by ear. Only the tree and the calls were checked.
- A real trackpad: momentum, and pinch in the page.
- Dragging the window's edge by hand. AppKit's own resizing rules are set on the web view for it.
- Full screen, a second display, and displays that aren't 2x.
- Copying from the page, Tab into and out of it, and more than one web view.
- A right click during a drag, from a real mouse.

## Size and time

| What | Lines |
| --- | --- |
| Blood, the app | 1,113 |
| Blood, tests | 301 |
| Blood, the frame time bench | 81 |
| Native, the app: `menu.m`, `page.m`, `board.h` | 246 (102, 127, 17) |
| Native, test only: `drive.m` | 196 |
| Scripts: Swift, Python, shell | 152 |

It took an agent about 1¾ hours, including waiting for other builds on the same Mac.

## Drafts for Blood's issue list (not filed)

1. **Right clicks don't reach `View.on_input` on macOS.** Its comment says non-left presses go to the nearest node with
   `on_input`, and routing supports that, but `blood_ui_poll` in `pkg/ui/mac/shell_mac.m` sends right mouse events only to
   `[NSApp sendEvent:]`. Over the overlay layer it drops them. Posting `EV_DOWN` with button 1 by hand works.
2. **No hook between presenting a frame and waiting for events.** `Runner.next` returns after the wait, so a native view
   placed from `Scene.surface` is a frame late, and stays behind until the next event unless the app calls `wake_now`.
3. **No custom accessibility actions.** `UiA11yElement` offers press and focus only.
4. **`View.describe` can't mark a container**, so a list row can't be `SELECTED`.
5. **`measure_text` on `Window.headless` answers 0** without an error. A window opened with `.Headless` measures.
