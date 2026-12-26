# Clawban in Blood: the plan

> **Approved** by the user on 22 December 2026. The board captain changed the checkpoint rule after that; those points are marked in
> [their own section](#changed-after-the-approval-by-the-captain).

Rewrite Clawban in [Blood](https://github.com/anomalyco/blood) 0.0.20, as released, with small Apple-native code beside it, until it
can replace the Rust app, which it since has. This file is the build's record. It changes only by PR, and the mission canvas shows the same steps.
What was built, by whom, and what is open is in [docs/features.md](docs/features.md); what was proven and what wasn't is in [docs/sign-off.md](docs/sign-off.md).
What the seven trials found is in [docs/go-no-go.md](docs/go-no-go.md); fixes to the Rust app that must be carried over are in
[docs/carry-over.md](docs/carry-over.md).

A step closes only when the captain has rerun its checks and said so. Work that doesn't depend on it goes on meanwhile.

- [What to know first](#what-to-know-first)
- [Size: a budget](#size-a-budget)
- [Time: a target, not a promise](#time-a-target-not-a-promise)
- [The 12 steps](#the-12-steps)
- [The checkpoint, and what counts as better](#the-checkpoint-and-what-counts-as-better)
- [The test bar](#the-test-bar)
- [Fixes to the Rust app meanwhile](#fixes-to-the-rust-app-meanwhile)
- [What needs the user](#what-needs-the-user)
- [Limits](#limits)
- [Done when](#done-when)

## What to know first

1. **Blood itself shows no memory or CPU saving so far.** The user chose to build knowing this. The trials made one run a scene.
   - Hidden, Blood's board held 71 MB against 49 for the same kind of board in Rune, which the Rust app uses. Visible, it held 64 MB
     plus a 10 MB helper, against 68.
   - It started slower (189 against 152 ms), was even when idle and scrolling, and used half the CPU in a drag, where Rune's board
     draws more.
   - Blood's own spinner took 23.4% CPU and 223 MB, against 9.8% and 216 MB for a shorter Rune chat. It still took 16.6% when hidden,
     where Rune's stops.
   - The same spinner as a native Core Animation layer took 0.03% and 92 MB. That saving is Apple's: the layer should give it to
     either app (not tried on Rust here).

   So things that keep moving use the native layer from the start, and nothing draws while the window is hidden. Lower memory and CPU
   stays the goal.
2. **Apple may refuse the iPhone app.** Blood calls two functions Apple doesn't publish. Ours replace them, but one more name stays in
   the program. Only an upload tells.
3. **A trap ends the whole app**, such as reading past the end of a list. Step 4 has to show how work is recovered.
4. **Updates.** The Rust app has a setting, "Install updates automatically", that installs a waiting update after 10 idle minutes or on
   quitting. The packaging trial had only the version where the user clicks, because Sparkle's silent path skips our certificate check.
   The plan is to keep the setting by starting the checked install ourselves. If that can't be made safe, the user is asked. Until the trial
   of `scripts/update/check.sh` has run in full, automatic installs are off in the code, and Settings have no switch for them.
5. **Text selection.** The Rust app can select text in past messages, across paragraphs, and copy it. Blood alone can't. The plan keeps
   it, with Apple's text view or a selection of our own over the lines we lay out. A Copy button would be a step back, so if neither
   works the user is asked.
6. **A Grafana token over plain http:** as in the Rust app for this Mac and the local network, with a warning in Settings for a full
   name.

## Size: a budget

The aim is no more than the Swift app's size: about 95,000 lines of product code and 40,000 of tests. Swift had about 94,000 and 41,000.
Rust has about 189,000 and 93,000, which is not the amount to write.

The last two columns are filled in as each step closes.

| Step | Product code | Tests | Product code, counted | Tests, counted |
| --- | ---: | ---: | --- | --- |
| [1 Measuring](#1-measuring) | 0 | 1,201 | | |
| [2 Window](#2-window) | 15,801 | 15,394 | | |
| [3 Board and chat](#3-board-and-chat) | 7,805 | 6,483 | | |
| [4 Early proofs](#4-early-proofs) | 0 | 0 | 902 | 561 |
| [5 Interfaces and shared layers](#5-interfaces-and-shared-layers) | 7,784 | 5,291 | | |
| [6 Data, rules and engine](#6-data-rules-and-engine) | 28,533 | 32,941 | | |
| [7 MCP, bridge and hook](#7-mcp-bridge-and-hook) | 6,209 | 5,542 | | |
| [8 Other Mac screens](#8-other-mac-screens) | 30,747 | 25,759 | | |
| [9 iPhone](#9-iphone) | 4,827 | 3,029 | | |
| [10 Updates and signing](#10-updates-and-signing) | 1,325 | 2,023 | | |
| [11 Comparison](#11-comparison) and [12 QA](#12-qa), together | 0 | 0 | | |
| **Total** | **103,031** | **97,663** | | |

Step 1's 1,000 lines moved from product code to tests because `check.sh` counts scripts as tests, plus 50 more; the aim of about 95,000
and 40,000 stands. Another 250 came from step 8's tests: 125 for measuring only when nobody is at the Mac, and 125 for memory
on a busy Mac, the pictures an app holds and the verdict on memory. That is step 1's last increase. The verdict's lines aren't used yet: its
script is written when the figures are taken. What serves only the verdict goes out again after it, and its lines go back to step 8.

The captain has set every row anew since, and those of steps 2, 5, 6 and 8 once more: the review pages and the other screens were estimated
too low, and no feature was added for it. **Product code, counted without the proofs, stays within 102,500 lines. That is
the working limit, which the captain allowed, until one clean-up round over all the code, after the features are in and before step 11.** It is
exceeded now by the mends of the sweeps and by movement, which the captain accepted up to the number in `scripts/budget.txt`, never above 104,300. It is
a loan until the clean-up round. After that round, the removal of `takeover` and the saving of windows, the limit is 103,050. The earlier aim of
less than 101,000 wasn't reached. That round takes out what is written twice, and no feature,
test or check is cut for it. The rows add up to 103,031. Below that, lines may move between steps when the pull request names it.
Step 4 is the one proof that is left, and step 12 removes it, so its row is 0. Until then
`blood/scripts/budget.txt` allows it the lines it has.

950 lines of product went to tests: 800 to steps 6 and 7, of which steps 2 and 3 gave 300 each and steps 11 and 12 gave 200, and 150 to
step 2's own, with the made-up pages that moved out of the app into a test program. No feature is cut for it.

**Moved, not saved:** 2,228 lines of product left the app for `scripts/`, where they count as tests. They are the scene viewer with what it reads,
the page of the kit's parts, the made-up conversations and missions, and what writes the generated tables. The programs that use them do what
they did, and no test went. With them the product was 101,164 lines and is 98,936; the tests were 82,964 and are 85,242, 50 more than moved,
for the manifests of three packages and a test that draws every scene. Anyone who compares with an earlier count adds the 2,228 back.

| Step | Product code, moved out | Tests, moved in | What |
| --- | ---: | ---: | --- |
| 2 | 380 | 396 | The page of the kit's parts, `scripts/parts` |
| 3 | 1,310 | 1,326 | The scene viewer, `scripts/scenes`, with the files of a measurement it reads, and the conversations in `scripts/samples` |
| 5 | 67 | 73 | What writes the generated tables, `scripts/tables` |
| 8 | 471 | 483 | The viewer's scenes of step 8, and the missions in `scripts/samples` |
| **Total** | **2,228** | **2,278** | |

**Step 10 is down to what it has:** the change from the older app was made once, by release 0.1.4734, and its code is gone. 11 of its lines of product
went to step 5, for clearing the folder that the change left beside the app, 98 lines of tests to step 2, for the guard's cases with real programs, which ran
there, and 20 to step 6, for the test of that clearing. The other 662 and 359 are saved.

What a package of step 6 needs more comes from another of its rows. Lines of product it doesn't use are saved, unless a pull request moves them.
Whoever sees that step 7's packages don't fit says so before the lines are written. The
engine's side of the settings, `engine/settings.blood` and `engine/checking.blood` with their tests, counts in step 8, whose screen it is for. So does
`engine/sweeping.blood`, for the worktrees of a board.

- Each step reports its count when it closes, with native code in it. Generated files are counted apart, and so is `blood/spikes/`,
  which step 12 removes.
- Tests are `*_tests.blood`, `*Tests.swift` and `blood/scripts/`. In `blood/proofs/`, a script that only starts, checks or pictures a proof
  counts as a test too: `scripts/`, `tests/`, `proof.*`, `drive.*` and `check-*`. Code that is part of a proof's app, or that the real app will
  take over, is product.
- `blood/scripts/store/check.sh` has its boards in `samples/`, as the older app's own store wrote them. What ran that store beside ours, there and in the check of the way
  back, went with `rust/`.
- Step 12 removes `blood/proofs/`, so `blood/scripts/facts.py lines` also prints the total without it. Beside the lines of product it prints
  their characters. Those have no limit: they show whether code got shorter or only denser.
- A step that goes over its share goes to the captain with the reason before it continues. If they accept it, its budget and the total stay as
  they are, the table shows its true count beside the budget, and `blood/scripts/budget.txt` gets a line with the highest numbers allowed.
- Lines are saved by design: not by dense code, dropped features, or less safety and error handling.
- **The target is not proven.** The one part that all three have says Blood isn't shorter by itself: the bridge is 428 lines in Swift,
  818 in Rust and 752 in the Blood trial. SwiftUI also gave the Swift app its text, lists and menus, which Blood needs from us; that is
  why step 2 has 12,750. Steps 2 and 3 show whether the target holds, and the checkpoint reports it with figures. Going on past it is not
  a claim that it holds.

**How the size is kept down**

- Port what the app does, not Rust's files line by line. Each area starts with a list of what it must do, and what Rust has twice or
  only because of Rust or Rune.
- One kit of screen parts, one HTTP layer, one JSON layer, one storage layer.
- Tables for repeated rules, tools and settings. One script makes the 55 tool definitions.
- Pictures: the 313 are redone, since another toolkit draws them. The captain accepts small visual differences.
- Dropped: the Workbench, a developer tool, replaced by a small scene viewer. Any feature a user would miss goes to the user.

## Time: a target, not a promise

- **Aim:** under 36 hours of work, which is what the Swift to Rust port took by the user's reckoning. In git, its merges run over 25
  hours.
- **Basis:** that port wrote about 281,000 lines, so 8,000 to 11,000 an hour with many agents. At that pace 135,000 lines take 12 to 17
  hours. Double it for a language agents know less well, and it is 24 to 34.
- **What could break it:** Blood is young and its gaps show late; review and rechecks; going over the size budget; and waiting for the
  user, Apple or Sid's Mac, which isn't in the hours.
- It uses the user's agent allowance. How much was not measured.

## The 12 steps

Each step is a group of cards with their own files. Later cards can't be known in full yet: each is written when its step starts, and
needs no new approval while the goal and the limits stay the same.

Steps 6 to 10 run side by side once step 5 is in, each against the fixed interfaces. As many agents run at once as have files of their
own and the Mac can carry. Builds stop only for measurements.

For every step, "done" also means its Blood tests pass plain and with Blood's sanitizers, its line count is in the
[budget table](#size-a-budget), and the captain has rerun the proof.

### 1 Measuring

*Budget: no product code, 1,323 lines of tests, which is where scripts count.*

This file, the [trial report](docs/go-no-go.md), the measuring script, the Rust baseline and the margins.

- **Done when:** the script measures every scene of [the checkpoint](#the-checkpoint-and-what-counts-as-better) on the Rust side, and
  [both baselines](#the-margins), the two-screen build and the whole app, are filled from five Rust runs a scene, by a PR merged before the
  comparison takes any Blood figure. The 30-minute scene isn't part of this.
- **Proof:** the command, the figures of all five runs a scene, and the two Rust builds they came from.

### 2 Window

*Budget: 15,801 lines, 15,394 of tests.*

Only the foundations it needs (ids, time, theme, checks and test harness), our own loop, menus and right click, the native composer, the
web view, scroll bars and bounce, focus and VoiceOver, and displays that aren't 2x. One card owns start time, start and drag peaks, and
memory when hidden.

- **Done when:** each of these works in one window on made-up data, things that keep moving are native layers, nothing draws while the
  window is hidden, and the start, peak and hidden figures are reported.
- **Proof:** pictures of each part, also on a display that isn't 2x; the accessibility tree, and what was heard with VoiceOver; frames
  drawn while hidden; the figures of the start and memory card.

### 3 Board and chat

*Budget: 7,805 lines, 6,483 of tests.*

The board and one chat screen on made-up data. Text in past messages can be selected across paragraphs, as in the Rust app.

- **Done when:** both screens work on made-up data, text is selected across paragraphs and copied, and **the checkpoint** has been
  measured and reported to the user, misses included. Each scene that is worse than Rust has a card with an owner. The report says with
  figures whether the size target holds.
- **Proof:** pictures of both screens beside Rust's; a selection across paragraphs and what it copied; the checkpoint's table with every
  run.

### 4 Early proofs

*Budget: none that lasts, since step 12 removes them. Until then up to 902 lines, 561 of tests. Beside steps 1 to 3, and never holding them up.*

These cards work in `blood/proofs/`, so later cards find the code and the findings there.

- The engine and MCP server as two processes, with the engine as the only owner of the boards: how they talk, and what happens to a call
  in flight when either ends.
- A tool that waits minutes without holding up others.
- Crash reports and recovery on Mac and iPhone. After a trap the iPhone view stops drawing: say what the user sees.
- A minimal iPhone app as an unsigned archive, with the scripts that sign and upload it to TestFlight ready. Signing and uploading wait for
  the user.

- **Done when:** each of the four is shown working or its limit is written down, the unsigned iPhone archive passes our offline checks, and
  the signing and upload scripts are ready.
- **Proof:** a run that ends each process with a call in flight and shows what the caller and the boards got; other tools answering while
  one waits for minutes; a planted trap on Mac and iPhone, its crash report and what the user sees; the output of the offline checks on the
  unsigned iPhone archive.

*Corrected after the approval, by the mission mate:* the approved text says "a minimal signed iPhone app". Signing uses keys, and those are
the user's.

### 5 Interfaces and shared layers

*Budget: 7,784 lines, 5,291 of tests.*

The interfaces between steps 6 to 10, fixed first by PR, and the shared layers: storage, HTTP, JSON, secrets.

- **Done when:** the interfaces are merged before the steps that use them start, and there is one layer each for storage, HTTP, JSON and
  secrets, with tests.
- **Proof:** the PR that fixes the interfaces; the layers' test runs; a board file from Rust read and written back with nothing lost.

### 6 Data, rules and engine

*Budget: 28,533 lines, 32,941 of tests.*

Records, the domain with its missions, monitor, notify, sync, T3, Rex, Linear, GitHub, Grafana, worktrees. When it joins, the app is
measured again, against the whole Rust app.

- **Done when:** the Rust tests of these areas are in the [test map](#the-test-bar), each with a Blood case or a written reason; the
  engine runs behind the screens; and the whole app has been measured against Rust 0.1.514.
- **Proof:** the test map's rows for these areas, a made-up board and mission taken through the engine, and the measurement's table.

### 7 MCP, bridge and hook

*Budget: 6,209 lines, 5,542 of tests.*

The MCP server, its 55 tools, the bridge and the Rex hook, compared with Rust call by call.

- **Done when:** the 55 tools answer as Rust's do, and so do the bridge and the hook. From here on the MCP process counts in the
  measurements.
- **Proof:** the comparison's output, call by call, with every difference listed and explained; the same bad input sent to both.

### 8 Other Mac screens

*Budget: 30,747 lines, 25,759 of tests.*

Captain, missions, card, PR review, settings, canvases, bridge, inbox, search, import, tour.

- **Done when:** each screen does what its list says it must, and its pictures are redone and compared with Rust's.
- **Proof:** both apps' pictures of each screen, with the differences listed and the captain's word on them.

### 9 iPhone

*Budget: 4,827 lines, 3,029 of tests.*

The iPhone app, compared with the Rust one; on a real iPhone if the user can lend one.

- **Done when:** its screens do what the Rust app's do, and its pictures are redone and compared.
- **Proof:** both apps' pictures, the UI test run in the simulator, and a run on a real iPhone or the words "not tried on a real iPhone".

### 10 Updates and signing

*Budget: 1,325 lines, 2,023 of tests.*

Bundling, signing and Sparkle updates, with the Rust app updating to Blood and back in a lab; the TestFlight build script.

- **Done when:** the lab goes from Rust to Blood and back with the boards unchanged, bad updates are refused, "Install updates
  automatically" works with our certificate check or the user has been asked, and the TestFlight script builds without uploading.
- **Proof:** the lab run's output, each refusal included, and the script's archive.

### 11 Comparison

*Budget: no lines of its own, together with step 12.*

Comparison with the whole Rust app, screen by screen, and data safety on copies of made-up data: Rust to Blood, back to Rust, and after a
crash.

- **Done when:** every screen is compared, the data comes back with nothing lost, and the whole app has been measured by itself against
  limits written down before the first figure. The result says "ours takes this much, and we have no fair figure for the old one". Only
  loading and saving 5,000 cards are compared, as the same script takes both on the same file.
- **The verdict on the whole app comes after the switch:** `scripts/measure/beside.sh` on the user's Mac with the same boards, before and
  after it. Until then nobody says that ours takes less.
- **Proof:** the comparison tables and pictures, the data comparison, and every run of the measurement.

### 12 QA

*Budget: in step 11's.*

QA rounds: use both apps side by side, list what differs, fix, and repeat until a round finds nothing serious and both closing sweeps
pass. This step also removes `blood/spikes/`, and `blood/proofs/` once what is worth keeping has
moved into the real packages.

- **Done when:** the last round found nothing serious, both closing sweeps pass, `carry-over.md` has no open row, every line of
  [features.md](docs/features.md) says "merged", and everything under [Done when](#done-when) is ticked.
- **Proof:** `blood/docs/sign-off.md`, with the last round's findings and what was not proven.

## The checkpoint, and what counts as better

- **Like with like:** the same board and chat screens on the same made-up data, on both sides, with no engine or MCP server in either.
  On the Rust side that is a small build of only those two Rune screens, made from the 0.1.514 sources plus the native spinner layer in our
  own code. It is kept in `blood/` and changes nothing in `rust/`.
- **Scenes:** idle and visible, idle and hidden, one spinner, scrolling a 2,000-card board, a drag, a long chat, 30 minutes in view, and
  start time. For each: average and peak CPU, memory footprint and frames drawn. Same window, duration and Mac, release builds, own data
  folder and lab id.
- **Memory counts every process an app has running**, on both sides: Blood's SafariPlatformSupport helper, and the web view's processes
  when one is open. Moving memory into another process saves nothing.
- **The margin comes from Rust first:** five runs a scene. Noise is the gap between its highest and lowest run, and at least 5% for memory
  and time and half a percentage point of a core for CPU. These numbers go into the tables below by PR before this comparison takes any
  Blood figure.
- **Then at least three Blood runs a scene**, comparing the middle values. "No worse" is within noise of Rust. "Better" is lower than
  Rust by more than twice the noise and by at least 10%. For memory, see also "The window-sized pictures" below.
- **It passes if** memory at rest, visible and hidden, is better, and no other scene is worse. If the frames drawn differ by more than 5%,
  CPU is compared per frame.
- **The checkpoint doesn't stop the build.** Each scene that is worse than Rust gets a card with an owner, and the other work goes on. The
  captain reports the figures to the user, misses included.
- **The whole app gets its verdict from the user's Mac, before and after the switch**, not from step 11: resident memory and CPU time of
  the app and all its helpers, taken by the same script on the same boards. A miss goes to the user, who decides.

### Changed after the approval, by the captain

These points differ from the text the user approved, and count in its place:

- **The spinner.** When both sides have the native animation layer, spinner CPU must be "no worse", not "better": two figures near zero
  can't differ by the margin. If the Rust side has no layer, the spinner still doesn't count as a Blood gain. Any gain that comes from the
  layer is reported as Apple's, not Blood's.
- **There are two Rust baselines.** The checkpoint compares against the small two-screen build, which has the native spinner layer. Steps 6
  and 11 compare against the whole app, 0.1.514 as published, without F23's spinner change, and labelled so. If F23 works, the whole app is
  measured again for the spinner scenes only.
- **The runs of a baseline:** five a scene, 60 seconds or less each, one scene after the other, about 30 to 40 minutes in all.
- **The 30-minute scene isn't in either baseline.** It gets one run before the switch and one after it. So what it shows **rests on a
  single run**, with no margin from runs of its own.
- **The window-sized pictures (2026-12-22, before any Blood figure).** An app holds one to three pictures as large as its window, of 19.6 MB
  each at 1400 x 900. In the first ten Rust runs the same scene jumped by about that much from one start to the next, 72 or 95 MB for the
  visible board. As noise, that would ask Blood to stay under about 26 MB instead of 65 there, and would let the long chat grow by 19 MB
  and still be "no worse". So memory is judged in three parts:
  1. **Memory without these pictures**, by the rule as it stands: better is lower by more than twice the noise and by at least 10%. The
     noise is taken from that same figure.
  2. **Pictures held:** Blood's middle count may not be higher than Rust's.
  3. **The total still counts:** Blood's middle total must be below Rust's middle total, over at least five runs a side, taken in turn
     (A B A B). No noise factor, but the range is printed beside it.

  "Better" for a scene needs all three. "No worse" means that 1 is within the noise, 2 holds, and the total is at most 2 MB above Rust's.

  **It applies only if the count of pictures proves that they cause the jumps.** `scripts/measure/README.md` says what proves it. If the
  count refutes it, the old rule stays until the reason is known. If there is no jump in five rounds, nor in up to five more, nothing is
  proven or refuted: then the old rule counts together with part 3, because without jumps the old rule works. There is no second change to
  the rule once Blood figures exist. All runs stay in the table, the one of 95 MB too. Until the five Rust rounds with the count are
  complete, these Rust figures are called "partly measured" wherever they are quoted. The verdict comes from a script, not by hand.

### The margins

Card 1b measures both baselines and fills these from its five runs a scene. "Rust" is the middle run; "noise" follows the rule above.

**For the checkpoint: the small two-screen build**, from the 0.1.514 sources plus the native spinner layer in our own code.

| Scene | Average CPU: Rust | Noise | Peak CPU: Rust | Noise | Memory: Rust | Noise | Frames drawn: Rust | Time: Rust | Noise |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Idle, visible | | | | | 72.2 MB, partly measured | 23.3 | 0 | n/a | n/a |
| Idle, hidden | | | | | 52.0 MB, partly measured | 3.9 | 0 | n/a | n/a |
| One spinner | | | | | | | | n/a | n/a |
| Scrolling a 2,000-card board | | | | | | | | n/a | n/a |
| A drag | | | | | | | | n/a | n/a |
| A long chat | | | | | 90.3 MB, partly measured | 19.4 | 0 | n/a | n/a |
| Start | | | | | | | | | |

**Partly measured** means: these are all ten runs there are, of 2026-12-22, without the count of the pictures held. They stopped in round 4,
when the user came back. They are no baseline, and the five rounds with the count replace them. The noise here is that of the old rule.

| Scene | Memory of each run, MB | Peak memory, MB | Frames drawn | Rest of the Mac, % of one core |
| --- | --- | --- | --- | --- |
| Idle, visible, 20 s | 72.3, 72.1, 95.4, 72.2 | 72.6, 72.4, 95.6, 72.5 | 0, 0, 0, 0 | 325, 224, 346, 328 |
| Idle, hidden, 20 s | 51.9, 52.0, 55.8 | 52.1, 52.3, 56.1 | 0, 0, 0 | 253, 308, 342 |
| A long chat, 15 s | 90.4, 90.3, 71.0 | 90.6, 90.6, 71.2 | 0, 0, 0 | 277, 242, 347 |

The Mac was busy: another heavy app used 49 to 167% of a core. So CPU and start weren't taken, and swap or memory pressure would have
spoiled a run; none was. The window was 1400 x 900 in every run. Mac15,7 (Apple M3 Pro), macOS 26.5 (25F71).

**For steps 6 and 11: the whole app, Rust 0.1.514 as published**, without F23's spinner change, so with no native spinner layer.

| Scene | Average CPU: Rust | Noise | Peak CPU: Rust | Noise | Memory: Rust | Noise | Frames drawn: Rust | Time: Rust | Noise |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Idle, visible | | | | | | | | n/a | n/a |
| Idle, hidden | | | | | | | | n/a | n/a |
| One spinner | | | | | | | | n/a | n/a |
| Scrolling a 2,000-card board | | | | | | | | n/a | n/a |
| A drag | | | | | | | | n/a | n/a |
| A long chat | | | | | | | | n/a | n/a |
| Start | | | | | | | | | |

The whole app again, only if F23 works: Rust with F23's spinner change.

| Scene | Average CPU: Rust | Noise | Peak CPU: Rust | Noise | Memory: Rust | Noise | Frames drawn: Rust |
| --- | --- | --- | --- | --- | --- | --- | --- |
| One spinner | | | | | | | |

30 minutes in view, the whole app, before and after the switch:

| Side | Average CPU | Peak CPU | Memory | Frames drawn |
| --- | --- | --- | --- | --- |
| Rust 0.1.514 | | | | |
| Blood | | | | |

## The test bar

Every test that `cargo test --workspace` runs in `rust/` on `main`, ignored ones listed apart. The captain's last run on `main` had 3,601
passed and 38 ignored. The number is recounted from a run at the start and at each merge of `main`, and written here with the commit.

| When | Commit of `main` | Passed | Ignored |
| --- | --- | --- | --- |
| At the start | | | |

The map goes from each Rust test to the Blood case that covers what it checks, or to a written reason. One table-driven test can hold many
cases. Coverage must not drop.

## Fixes to the Rust app meanwhile

The Rust app kept getting fixes on `main` until it was removed. When a step started, a PR brought `main` into `feat/blood-port`, and the captain merged it like
the others. [docs/carry-over.md](docs/carry-over.md) lists each `main` commit that touched `rust/`, with the Blood
change that carries it over or the reason it wasn't needed. No row is open.

## What needs the user

- A TestFlight upload
- Any PR into `main`, and the release label
- Anything with keys or real data
- A short stop of Rust changes before the switch
- Dropping any feature they would miss, text selection and automatic installs included
- What to do if the finished app misses its limits (step 11), or takes more than the old one after the switch

Changing CI is a proposal the user and Sid agree to first ([the proposal](docs/go-no-go.md#proposal-ci-for-blood)). Everything else goes
on; the captain checks and merges into `feat/blood-port`.

## Limits

- Only `blood/` changes, apart from the PRs that bring `main` in.
- Blood stays 0.0.20, unpatched. `PublicWaits.c` is tied to that version, and the build fails if Blood's wait operations change.
- No Blood crypto or TLS protects the user.
- One plain PR a card into `feat/blood-port`: no stacks, no labels.
- No builds while a measurement runs, and at least 10 GB of disk stay free.
- Never port 47821, the real data folder or preferences, or a bundle with the installed app's id.
- Only made-up data in the repo.

Out of scope: merging into `main`, releasing and uploading. `rust/` is gone; where this plan speaks of it, it is in git's history.

## Done when

As of 25 December 2026. A tick has its proof beside it, and an open one says what is missing. [Sign-off](docs/sign-off.md) has the whole of it.

- [ ] Every behaviour the Rust tests check is covered by a passing Blood test or has a written reason; Blood's tests pass plain and with
      its sanitizers. *The tests pass: 3,382, plain and with each sanitizer ([#826](https://github.com/sidpremkumar/clawban/pull/826)). Open: 385 of the
      3,665 rows of the [test map](docs/test-map/README.md) still wait for a step*
- [ ] The 313 pictures are redone, and the differences from Rust are listed and accepted by the captain. *Open: there is no such list*
- [x] The size budget is met, or each step that went over has the captain's word. *`scripts/facts.py lines`, in every check; the lines "accepted" in
      `scripts/budget.txt`. The aim of about 95,000 lines wasn't reached*
- [ ] The 55 tools answer as Rust's do. *Names, arguments and who may use each are Rust's, by test. Open: the answers of three tools were compared with Rust's
      by running both, those of the other 52 weren't*
- [ ] Data goes from Rust to Blood and back with nothing lost. *Boards, cards and their settings do. Open: the captain's word on four small facts that don't come back*
- [ ] The whole app's own figures are written down beside their limits, and the user has seen the misses. *Open: the last figures are being taken*
- [ ] After the switch: the before-and-after on the user's Mac, and the user has decided about a miss. *Open: not taken yet*
- [ ] A QA round finds nothing serious, `carry-over.md` has no open row, and every line of `features.md` says "merged". *`carry-over.md` is closed. Open: 22
      lines of `features.md`, and what the closing sweeps found was mended without another round after it*
- [ ] `blood/docs/sign-off.md` says all this, with what was not proven. *Open until the figures are in it*

**Verify:** `blood/scripts/check.sh`, the measuring round of step 11, and the lab update run. The captain reruns them.

**Proof:** open the Blood app on made-up boards with a lab id. Make a board, drag a card, start a made-up agent, answer it in the chat,
and open a canvas and a PR review. Quit, open the same folder in the Rust app, and see the same boards. Pictures of both apps go in
`blood/docs/proof/`.
