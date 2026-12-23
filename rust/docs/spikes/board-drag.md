# Spike: the board, with cards dragged across columns

**Verdict: go.** Today's board interaction can be built in Rune: lift, tilt, gap, edge scroll, spring landing, Escape,
keyboard moves and a 2,000-card column, at about 1 ms a frame (p99). It has to be built on `El::on_drag`; Rune's
`SortableList` can't move a card between columns that sit side by side.

The code is `crates/clawban-kit/src/board/`, kept as the start of the kit's board. See it in the Workbench's Board spike
pane:

```sh
cd rust
cargo run -p clawban-workbench -- --script apps/workbench/scripts/board-drag.json \
  --video /tmp/board-drag.mp4 --scene board_spike/default
```

## What `SortableList` can and can't do

`board/sortable_probe.rs` tests this against the pinned Rune, so a Rune update that changes it fails a test.

| Tried | Result |
| --- | --- |
| Reorder in one list | Works, with lift, gap, edge scroll and keyboard moves |
| One list per column, side by side | A card dropped on another list never reaches it. Each list knows only its own items |
| One list with a group per column | Cards cross groups, but the groups are stacked in one column and only the pointer's height picks the target |

Its virtual mode also takes a flat list only, not groups (read in its source, not tested). It is a good fit for one
vertical list, such as the sidebar's boards.

## How the board works

- **Each card hears its own drag.** Rune keeps a held drag going while its card is scrolled out of a virtual column, as
  long as the card's key is still in the list (`virtual_drag_alive`). The held card's row stays as an empty box, so it
  keeps its room and can be caught again while it lands.
- **Positions are computed, not measured.** Only the board and each column's scroll view are measured
  (`drawn_rect_into`). A card's place follows from its column, the scroll offset and the card heights, so unbuilt cards
  have one too. This replaces the Swift app's probe view per card.
- **`step(state, event) -> effects`** (`board/drag.rs`) holds every rule about when a card moves. It knows nothing about
  points or springs.
- **The held card follows `Live` values.** A pointer move rebuilds the view only when the gap moves.
- **The gap is an offset on each row**, on today's spring. No row is inserted.
- **Rune scrolls the edges** (`El::scroll_drag_auto_scroll` with `on_pointer_drag`), on the board and on each column, and
  only once a card is lifted.
- **The board holds keyboard focus** and names the focused card as its active descendant, so focus survives the card's
  row being scrolled away.
- **Keyboard**: arrows move focus; Space picks a card up; arrows, Home and End move it; Space or Return drops it; Escape
  puts it back. Each step is announced ("In progress, position 2 of 7."). Cards also carry four VoiceOver actions, one
  per direction.

Springs, tilt, threshold and sizes are the Swift app's numbers. These differ:

- Columns scroll at their top and bottom edges during a drag, which the Swift board doesn't do.
- There is no "Show more", because long columns are virtual.
- Edges start at the same 56 points and reach the same 1,080 points a second, but Rune's speed grows with the square of
  the depth and Swift's in a straight line: halfway in, 270 against 540.
- Swift goes on scrolling up to 24 points outside the board. Rune stops once the pointer leaves the scroll view, so in a
  window that isn't full screen, overshooting the edge stops the scroll.

If the last two feel wrong in the real board, `DragAutoScroll` has no setting for either; the first version of this spike
had its own loop that matched Swift (PR #223).

## Frame times

`cargo run --release -p clawban-workbench -- board-frames 20` replays a 20 second sweep, one pointer move a frame, up
and down a 2,000-card column and into the edges that scroll it. Rune prints its CPU time per frame. Apple M3 Pro, macOS
26.5, 1400 × 900 at 2x, 120 fps, 2,400 frames, middle of three runs:

| Scene | p50 | p95 | p99 | Frames over 8.33 ms, after the first |
| --- | --- | --- | --- | --- |
| `huge` (2,000 cards in one column) | 0.20 ms | 0.42 ms | 0.88 ms | 0 of 2,399 |
| `default` (40 cards), the same sweep, one run | 0.24 ms | 0.92 ms | 1.28 ms | 0 of 2,399 |

- The first frame, which opens the window's content, took 7 to 14 ms.
- About 25 of the 2,000 cards are built at a time.
- In the first version p99 was 5.2 ms until the column got `virtual_rows_version` and `virtual_row_heights_version`:
  without them Rune reads all 2,000 keys and heights again each time the gap moves. **The board screen must keep these.**
- These are headless runs. They leave out GPU time and the display's own pacing, which were not measured.

## What changes the plan for the board screen

1. **Card heights must be known before layout.** The spike takes them as input. Real cards depend on wrapped titles,
   labels and agent status, so the board screen needs either a function from a card to its height, or measured heights
   with an estimate for cards not built yet. This is the largest piece of work left, and drop positions in a long column
   depend on it. Plan for it first.
2. **A card can own its click.** `on_press` and `on_drag` work on one element: a press that travels past Rune's 4 points
   doesn't click, even if it comes back. Two limits remain. A card must not be `focusable`, because the board holds the
   focus. A button inside a card keeps its own press, so a drag can't start on it; `claims_drag_axis` would let the card
   take over, but along one axis only.
3. **Data commits when the card is let go**, not after the landing as in Swift. A new board from the store mid-drag keeps
   the drag if its card hasn't moved, and ends it otherwise.

## Open issues

- **Touch.** On the iPhone a finger on a card must scroll until a long press lifts it. Not tried; the card's drag
  handler sees the touch first.
- **VoiceOver** was not tried by ear. The announcements, labels and actions are checked as data only.
- Escape during a pointer drag cancels, but Rune delivers it as a cancelled `Phase::Up`, never as a key.
- Announcements made within a few frames of each other came out as the last one only, in a headless run. That suits fast
  arrow presses, but check it by ear.
- The claw, context menus, the real card and theming are out of this spike's scope.
