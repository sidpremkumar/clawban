# Measuring Blood and Rust alike

```sh
blood/scripts/measure/prepare-rust.sh OUT                      # the two Rust apps, in OUT
blood/scripts/measure/measure.sh --app "OUT/Rust whole.app"    # every scene, five rounds, then the table
blood/scripts/measure/measure.sh --app APP --scene spinner     # one scene alone
blood/scripts/measure/measure.sh --app APP --long              # the 30 minutes in view, once
```

It says how many minutes it needs before it starts, and `measure.sh --help` has the rest. The figures are in the
[margins](../../PLAN.md#the-margins).

**What a Blood app needs:** an id that begins with `dev.clawban.blood`, and an ad hoc signature without the hardened runtime, because
`probe.m` is loaded into it. An app of the two screens reads `$MEASURE_SCENE` (`board`, `chat` or `spinner`) and, from the folder
`$MEASURE_DATA`, `board.json` and `chat.json`. Its columns, cards and chat stand where `rust-two-screens` has them, or the pointer's
places in `measure.sh` miss them. Look at the pictures it leaves in `--out`.

## What the figures leave out

- **Scenes run without the focus**, on both sides: the window floats, never becomes key and ignores the real pointer, and the
  events go to the window itself. An app in use may blink a caret or draw other colours. `--takes-focus` measures it the other way.
- **Frames** are the drawables an app takes from its Metal layer, counted by the same code in both. What Core Animation moves by itself
  is drawn by the window server and is in no figure, CPU included. So a native spinner costs more than its row says.
- **The whole app's chat isn't 2,000 messages in memory.** 0.1.514 reads the last 300 entries of a thread and builds the last 30, then
  more as one scrolls up. The two-screen app holds all 2,000.
- **The whole app's spinner scene has two spinners**, as 0.1.514 shows a turn that runs: over the chat, and in it. Rune draws both. Its
  other scenes have none.
- **The whole app isn't live:** its home and data folder are temporary ones, so there is no T3 or Linear to talk to, and its MCP server
  listens on a free port. It opens at 1280 x 800, and `probe.m` makes it 1400 x 900.
- **Start** is from starting the process to its window on screen. The app has been opened before, so macOS's first check of it isn't in it.
- **The rest of the Mac** is recorded for each run, but it isn't taken off the figures.
