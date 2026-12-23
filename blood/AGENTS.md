# Clawban in Blood: notes for agents

The app's third port: Rust and Rune (`rust/`) to Blood, for lower memory and CPU. Port what the app does, not Rust's files
line by line. The trials under `spikes/` answer "can Blood do X"; read their README before you solve something again.

## Commands

```sh
blood/scripts/check.sh                                       # what every change has to pass, about 15 seconds
blood/scripts/drive/play.sh PACKAGE CASE OUT                 # plays scripts/drive/cases/PACKAGE/CASE.txt into the app
blood/scripts/drive/play.sh mac empty /tmp/blood-empty       # the one case so far
```

Blood is exactly 0.0.19, unpatched. `blood guide list` has its manual, `blood show SYM` any symbol's source. CI doesn't run
any of this: run it yourself and say so in the PR.

## Packages

`scripts/check.sh` reads this table. A package that isn't in it, or a dependency that isn't, fails.

| Package | May depend on | Native code | What it is |
| --- | --- | --- | --- |
| `base` | nothing | no | Dates and ids. Plain values |
| `kit` | `base`, `ui`, `ui.tokens` | no | The parts screens are made of, and `kit/theme` |
| `shell` | `base`, `kit`, `ui`, `ui.app`, `ui.authority`, `ui.doc`, `ui.tokens` | yes | The main loop and all Objective-C (card 2b makes it) |
| `mac` | `base`, `kit`, `shell`, `ui`, `ui.app`, `ui.tokens` | no | The Mac app's entry |

- A new package goes in this table, in `workspace.blood` and in its step of `scripts/budget.txt`.
- **Only an entry gets the system's services.** `main` in `mac` has the clock, files and network; it passes on what a
  package needs, and each function says what it uses with `needs`. `base` and `kit` have `caps: []`, so they can't.
- **Nothing reads the time by itself.** Take a `base.Moment`, or a clock, as a parameter.
- Missing things are Objective-C in `shell`, through `ffi`. Don't use Blood's `objc` package (it fails `blood check`), nor
  its crypto or TLS.

## Names to build on

| Name | What |
| --- | --- |
| `base.Moment` | UTC to the millisecond, `Moment.parse(text)` and `.text()`, JSON as the Rust app writes it |
| `kit.Theme.new(look, device, zoom)` | Everything to draw with. Make it once per change, pass it by reference |
| `t.color(.Card)` | A `kit.Tone` as a `ui.Color`. The table with dark and light side by side is `kit/theme/tones.blood` |
| `t.font(.Body)` | A `kit.TextRole`: Title, Body, Meta, Mono, Micro. No other sizes |
| `t.scaled(32.0)` | A height that has to grow with the text |
| `kit.SPACE_XS`..`XL`, `kit.RADIUS_SM`..`LG` | Gaps and corners. They don't zoom |
| `kit.Look`, `kit.LookMode` | Dark or Light; and what Settings holds: System, Dark, Light |
| `kit.Srgb` | A colour as themes write it. Mix and compare in this, draw with `.color()` |

Put a new colour or size in those tables, never in a screen.

## Line budget

`scripts/budget.txt` has the most lines for each step of the plan, native code included; `check.sh` fails over it. Tests are
`*_tests.blood` and `scripts/`. Generated code goes in a folder named `generated` and isn't counted. Stay inside by design,
not by dense code or less error handling. If you will go over, say why before you write it.

## Tests

- `foo_tests.blood` beside `foo.blood`. Use a table where cases are alike.
- `check.sh` runs them plain, with `--asan` and with `--ubsan`. They don't run Objective-C: play a case for that.

## The user's Mac

**Never take the keyboard, the pointer or the front of the screen while someone uses this Mac.** `play.sh` is made for that:
the app gets no Dock icon, never becomes active, stays behind all windows, ignores the real pointer and has a pasteboard of
its own. Events go straight into its own queue, and pictures are taken of the window even when it is covered.

- `--takes-focus` is only for what really needs the keyboard: typing into a native text box, input methods, and AppKit
  menus. It refuses unless nobody has touched the Mac for 5 minutes, and stops when someone does. Say in the PR which cases
  need it. No case does yet.
- Don't open the app any other way for a check, and don't write a second harness. Add commands to `scripts/drive/drive.m`.
- The bundle id is `dev.clawban.blood`. Never use `com.sidpremkumar.clawban`, its preferences, `~/Library/Application
  Support/Clawban` or port 47821. `play.sh` sets `CLAWBAN_HOME` to a folder of its own.
- No builds or windows while a measurement or the Rust check runs. `blood/scripts/facts.py busy` tells: it prints why and
  exits 1. `check.sh` and `play.sh` ask it; other scripts should too.
- The repo is public: made-up data only, and no user names, home paths or thread ids in files, pictures or PRs.

## Limits of Blood 0.0.19 that cost the trials time

- `[T; N]` takes a number, not a named constant. A labelled argument can't skip one with a default before it.
- No `Copy` over 64 bytes: `lint` counts it as a finding. Parameters borrow anyway.
- `ui.app.Runner` draws before the app can place a native view, so it trails by a frame: hence our loop in `shell`.
- Blood sees no right clicks, no system dark mode, no Increase Contrast, and can't type into its own editor of several lines.
- A moving thing redraws the whole window at the display's rate, also when hidden: a spinner took 23% of a core. Use a Core
  Animation layer.
- `View.scroll` keeps its offset when content shrinks; `ui.VList` doesn't.
- `blood lint` also reports on Blood's own packages. `check.sh` drops those.
