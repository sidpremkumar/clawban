# Which Blood test covers a Rust test

One file an area, `<area>.md`, for the Rust tests the area had. Every one of them gets a row, so nothing the Rust app checks
is lost without a word:

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/ids.rs` `random_ids_are_version_four` | `base/ids_tests.blood` "new ids come from the random bytes passed in" |
| `clawban-kit/src/tokens.rs` `every_role_grows_with_the_zoom` | not covered: why |

- **Left:** the file from `rust/crates/` or `rust/apps/`, then the name of the function. A `proptest!` counts too.
- **Right:** the test file from `blood/` and the test's name in quotes; more than one with a comma between. A case played into
  the app is named by its file: `scripts/drive/cases/mac/empty.txt`. Or `not covered:` and the reason.
- Several Rust tests may share one Blood test. Prefer a table there to a test for each.

`blood/scripts/check.sh` fails when a named Rust test, Blood test or case doesn't exist, when a row says neither, and when a
Rust file named in a map has a test without a row. It can't tell whether the Blood test really checks the same: that is for
you and the reviewer.
