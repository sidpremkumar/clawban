# Goldens

`assert_golden` renders an app without a window and compares it with `rust/goldens/<area>/<name>.png`. Every golden is
made the same way, so the same code gives the same picture on every Mac:

- **Scale: 1.** One pixel a point (`SCALE`), whatever display the machine has.
- **Fonts: no system fonts.** `use_golden_fonts` turns them off and leaves the Inter that Rune carries and the IBM Plex
  Mono in `fonts/`. An app that shows monospaced text names it: `families: ("Inter", testing::MONO_FAMILY)`. Without
  that, monospaced text is drawn in Inter. Leave emoji out of a golden: no font here has them.
- **Tolerance: one, in `compare.rs`.** A pixel counts as changed when a channel moves by more than 24, and 8 pixels may
  change. Pass `Tolerance::default()` and never a looser one: when two Macs disagree, find what differs.
- **Time: settled.** The picture is the one Rune shows at rest (`--settle`). Loops stand at their first pose.

Keep other panes out of your golden, so that adding one doesn't change yours: give the test an app that shows only your
pane (`panes/kit/tests.rs` in the Workbench does).

To write goldens instead of checking them, run `CLAWBAN_BLESS=1 cargo test -p clawban-workbench` and look at every
picture that changed before you commit it. A picture that failed is in `rust/target/goldens/`.
