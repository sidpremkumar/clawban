# Measuring Blood and Rust alike

```sh
blood/scripts/measure/prepare-rust.sh OUT                      # the two Rust apps, in OUT
blood/scripts/measure/prepare-blood.sh OUT                     # the Blood app of the two screens, in OUT
blood/scripts/measure/measure.sh --app "OUT/Rust whole.app"    # every scene, five rounds, then the table; --help has the rest
```

**A Blood app needs** an id that begins with `dev.clawban.blood`, and an ad hoc signature without the hardened runtime, because
`probe.m` is loaded into it. An app of the two screens reads `$MEASURE_SCENE` (`board`, `chat`, `spinner` or `both`) and, from the folder
`$MEASURE_DATA`, `board.json` and `chat.json`. Its columns, cards and chat stand where `rust-two-screens` has them, or the pointer's
places in `measure.sh` miss them. One whose `MeasuredStandIns` names the board can't drag, so its `drag` runs
fail. Look at the pictures it leaves in `--out`.

## When a run is disturbed
The limits are the same for every run and app. Fixed on 2026-12-22, before the first figure of the baseline:
- something compiles, from just before the start to the end;
- one other process of the user's uses over 80% of a core, or the whole rest of the Mac over 200%, on average. Not asked of a start,
  which is too short;
- the window is covered, or the focus changes.

Such a run is left out of the table, stays in `results.tsv` with the reason, and is repeated at the end, once. The table gives the
rest of the Mac's load for each round that counts. That load, and so the 200%, includes the window server's work for the measured
app itself: a scene that is always disturbed by "a busy Mac" while the Mac is quiet says something about the app. Nothing starts while a build, the Rust check, another measurement or any process
over 100% of a core runs (20% for `replayd`, `shot` and `eyes`), nor the whole app while the update lab runs or 47822 is taken.

**With `--memory`** only memory and frames at rest are measured (idle, hidden, long chat), so that a busy Mac doesn't matter. Fixed on
2026-12-22, before the first of these runs. The limits on compilers and load above don't count here. It still doesn't start beside a Rust or
Blood check, which can make the Mac swap. A run is spoiled instead by any of these,
from the first second to the last:
- the Mac's memory pressure isn't normal, its swap grows or shrinks, or a page is swapped in or out;
- the window changes its size. The table gives the size of every scene, and rounds of another size aren't compared;
- a touch, or another reason not to run (the next section), which throws the run away;
- the window is covered, or the focus changes, as above.

A spoiled run is repeated once, as above. CPU, the window server's CPU and start time stay empty, so that nobody uses them later. The table
gives the rest of the Mac's load, and the share of each other app that used over 20% of a core, for every round. Their names are only in `results.tsv`, which
stays on this Mac: the repo is public.

**Pictures held** are those of the window's own size in pixels, as a Metal layer keeps up to three of: at 1400 x 900 one is 19.6 MB. After
the last second macOS's `footprint` counts them and their MB. That and the frames drawn before the first second are there to explain a
figure. They change none and spoil no run, and are the same for both sides. `footprint`'s whole answer is beside the samples.

### What proves that the pictures cause the jumps
Written on 2026-12-22, before the first run of a real app with the count. It is looked at in five new rounds of the two-screen Rust app,
spoiled runs left out. The ten runs without the count prove nothing either way. The cause is proven only if both hold:
1. **There was a jump, and the count moved with it.** At least one scene has two runs whose memory differs by more than 10 MB.
2. **What the pictures take explains every difference.** For any two runs of the same scene, the difference in memory and the difference in
   the pictures' MB are no more than 5 MB apart. So a jump of 10 MB with an equal count refutes it, and so does another count without a jump.

Why 5 MB: it is about a quarter of one picture, so it can't confuse none with one. It leaves room for the 4 MB that the board had more in
round 3 of the first runs and that a picture doesn't explain; that was known when the number was chosen. What is left stays in the memory
without pictures and in its noise.

No jump in five rounds proves nothing and refutes nothing: then there are up to five more. If there is still none, the old noise rule
applies together with part 3 of the new one, the middle totals, because without jumps the old rule works.

The script that says which of the three it is, and judges Blood's memory by the rule in `PLAN.md`, isn't here yet: it is written when the
figures are taken. It wants five runs a side, taken in turn; one side may be two runs ahead, because a spoiled run is repeated at the end.
**It and whatever else serves only this proof go out again once the verdict is written down**, and their lines go back to step 8.

## An app that somebody uses
`beside.sh /Applications/An.app MINUTES` only looks, once a minute with `ps`: resident memory and CPU time of the app and its helpers, those
that run at the start. It starts, ends and asks nothing, and reads no arguments and no files, so it may run while the app is used. A fair
pair is two runs on the same Mac with the same boards, one before a change of the app and one after it. Resident memory isn't the footprint
of the other tables, so the two are never compared.

## Nobody at the Mac
The window lies over the user's, so a run starts only when nobody has touched the Mac for 5 minutes, the screen is neither locked nor
asleep, no app is in full screen (a window as large as the screen is fine), no microphone is in use, and nothing keeps the display
awake, as a film does (tools that do only that don't count). The first touch ends the app at once, any other of these reasons
within a second, and that run is thrown away. It is made again once the Mac has been left alone for another 5 minutes, and the finished
ones stay. The table says how many were thrown away. `--try` keeps to this too, and nothing turns it off: to try the script while
someone is at the Mac, there is `usage_tests.sh`, which opens no window.

Other scripts can use the same commands. They need nothing else from here: `swiftc -O usage.swift -o usage`. Each prints one line
with the reason, and nothing when a window may open:

| Command | 0 | 1 | 2 |
| --- | --- | --- | --- |
| `usage may` | a window may open now | not now | it failed, or was called wrongly |
| `usage touched PID` | someone touched the Mac, or another reason came up | process PID ended first | the same |
| `usage end PID` | the same, and PID and all it started are ended | process PID ended first | the same |

`touched` and `end` wait. They look for a touch 50 times a second and for the rest once a second, and say 0 at once if the last touch is
under 5 minutes ago, so ask `may` first. Give `end` the app, not your script, which has to clean up: start the app, then
`usage end $app & guard=$!`, which says "watching" once it runs, and after `wait $app` a `wait $guard` of 0 means that the run is worth nothing. `usage_tests.sh` plays each of them with made-up facts, as part of `check.sh`.

## What the figures leave out
- **Scenes run without the focus**, on both sides: the window never becomes key and knows nothing of the real pointer. An app in use may
  blink a caret or draw other colours. `--takes-focus` measures it that way.
- **Frames** are the drawables an app takes from its Metal layer, counted by the same code in both. What Core Animation moves by itself
  is drawn by the window server and is in no count. So read an app's CPU beside the next one.
- **The window server's CPU** has a column of its own, because work can move there from the app. It is information and no limit: the other
  windows on the screen are in it too, whichever app is measured.
- **The whole app's chat isn't 2,000 messages in memory.** 0.1.514 reads the last 300 and builds 30, then more. The two-screen app has all.
- **The whole app's spinner scene has two spinners**, over the chat and in it, both drawn by Rune. Its other scenes have none.
- **The whole app isn't live:** its home and data folder are temporary, so it has no T3 or Linear. `probe.m` makes it 1400 x 900.
- **Start** ends with the window on screen. macOS's first check of a new app isn't in it, as the app has been opened before.
