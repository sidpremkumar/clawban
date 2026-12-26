# Which Blood test covers a test of the older app

One file an area, `<area>.md`, for the tests that the older app, in Rust, had there. Every one of them has a row, so nothing it checked
is lost without a word:

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/ids.rs` `random_ids_are_version_four` | `base/ids_tests.blood` "new ids come from the random bytes passed in" |
| `clawban-kit/src/tokens.rs` `every_role_grows_with_the_zoom` | not covered: why never |
| `clawban-kit/src/theme/css.rs` `parses_hex_and_functions` | later: step 6: what it waits for |

- **Left:** the file, from `crates/`, `apps/` or `bins/` of that app, then the name of the function. This side is a record: the app is in git's history. Those a macro
  makes count too, such as `proptest!`, `webkit_tests!` or `goldens!`. A golden picture isn't ported as it is, since another
  toolkit draws ours, but it gets a row like any other: the case that takes ours, or a reason.
- **Right:** the test file from `blood/` and the test's name in quotes; more than one with a comma between. A case played into
  the app is named by its file: `scripts/drive/cases/mac/window.txt`.
- **`not covered: why`** is for a test Blood never gets. **`later: step 6: why`** is for one that a later step of the plan
  brings. The card that brings it replaces the row. All steps are closed: a row that says `open` now is one that nobody has shown.
- Several Rust tests may share one Blood test. Prefer a table there to a test for each.

`blood/scripts/check.sh` fails when a named Blood test or case doesn't exist, when a row says none of these, and when
it waits for a step that isn't among `STEPS` in `scripts/facts.py`. It
can't tell whether the Blood test really checks the same: that is for you and the reviewer.

`blood/scripts/facts.py map 6` lists the rows that still wait for step 6 and fails if there are any. A step isn't done before
that passes.
