# Screens

Each folder here is one screen, and one stage builds it. A stage writes only inside its own folders and in
`rust/goldens/mac/<screen>/`. The shell around the screens is in `../shell/`.

| Stage | Folders |
| --- | --- |
| S18 | `board`, `card` |
| S19 | `captain`, `inbox`, `missions`, `canvases` |
| S20 | `bridge`, `yard`, `search`, `quick_task`, `prs`, `pr_review` |
| S21 | `import`, `board_settings`, `settings`, `tour`, `diagnostics` |

## Filling one

`mod.rs` defines `SCREEN`, which `mod.rs` here already lists in `ALL`. Set what you need:

```rust
pub const SCREEN: Screen = Screen {
    init: |states| states.insert(InboxState::default()),
    on_change: InboxState::heard,
    on_command: commands::take,
    scenes: &[("inbox/empty", scenes::empty), ("inbox/loading", scenes::loading)],
    ..Screen::new(Route::Inbox, ("inbox", "Inbox"), view)
};
```

- **State.** One struct per screen, in `AppState::screens`, found by its type: `app.screens.get::<InboxState>()`. A view
  never changes it; handlers do.
- **What to draw.** `app.view()` is a snapshot of all boards with the engine's queries on it; `app.settings()` and
  `app.ui()` are the user's settings and the view state. All three are cheap, so ask again in every frame. `app.seen()`
  and `app.now()` are the time to give a query: never read a clock. `app.sheet` says what a sheet was opened for.
- **Changing something.** `app.apply(command, tx)` runs an engine command, tells the user when it is refused, and brings
  the menus, the badge and the history up to date.
- **Hearing of changes.** The window is drawn again after each. `on_change` is only for what the screen keeps itself,
  such as a list that has to be fetched again. It is called whether the screen is on show or not.
- **Commands.** Menus, shortcuts, buttons and links all send a `Command`: `app.run(Command::OpenCard(id), tx)`. The ones
  the shell doesn't answer go to each screen's `on_command` until one returns `true`. `SyncLinear`, `NewCard`,
  `LinkLinearIssue`, `EditCardLabels` and `SwitchCardThread` wait for a screen.
- **Work that takes time.** `app.in_background(work, done, tx)`. Nothing reads a file, waits for a process or talks to
  the network on the UI thread. In a test without a window it runs right there. Work that panics is written down, and
  `done` gets what `AfterPanic` says for its answer: a failure, so what waits for it stops waiting.
- **Colours and sizes.** `app.theme()`, and the parts in `clawban_kit`. `views::ring` draws the focus ring on a control
  of your own.
- **Toasts.** `app.warn(..)` and `app.show_toast(..)`.

## Rules for every screen

1. Goldens for its empty, loading and error states, in the Swift app's words, built from the kit's `EmptyState`,
   `LoadingState` and `ErrorState`.
2. The kit's `DryRunNotice` on every action the engine reports as a dry run.
3. A VoiceOver label on every control, and every control reached with Tab and pressed with Return or Space.
   `shell/tests.rs` has a test to copy (`everything_in_the_sidebar_and_toolbar_is_reached_with_tab`).
4. Fixtures and demo data only, in goldens and in tests. No system font, clock, path or emoji in a golden.

## Looking at one

```sh
cargo run -p clawban-mac -- --demo                                        # its Screens menu opens each one
cargo run -p clawban-mac -- --demo --scene inbox --snap /tmp/inbox.png    # a picture without a window
CLAWBAN_BLESS=1 cargo test -p clawban-mac inbox                           # writes its goldens
```

A golden's app comes from `app::shell(app::spec(..))`, as in `shell/goldens.rs`, with `area: "mac/<screen>"`. Tests drive
the whole app on the demo's boards with `testing::Rig`.
