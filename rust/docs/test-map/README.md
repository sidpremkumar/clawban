# Test map

Every test of the Swift app is ported one for one, or deferred with a reason that says where it stands. The Swift tests are gone;
`swift-tests.txt` keeps their names, 179 files and 1,789 tests, and is never edited. Each stage recorded its share here, in its own
file `S<n>.md`, and touches no other stage's file:

```markdown
| Swift file | Swift test | Rust test path or `deferred: reason` |
| --- | --- | --- |
| BoardOrderTests.swift | testMovesCardToTop | clawban_domain::board::tests::moves_card_to_top |
| BoardOrderTests.swift | testDragPreview | deferred: needs the board view (wave B) |
| BoardOrderTests.swift | testOldPasteboardType | deferred: not needed, Rune has no pasteboard types |
| BoardOrderTests.swift | testAutoscroll | deferred: open gap, the board doesn't scroll while a card is dragged |
```

One row per Swift test, three cells, no `|` inside a cell. A row's Rust path has to end in the name of a test that exists: a function
that isn't a test doesn't count. A `deferred:` row is one of these:

- `deferred: not needed, why`.
- `deferred: open gap, why`. `S24.md` lists them.
- `deferred: ` and what it waited for, once a later stage's file names the Rust test beside the Swift one, outside its table.

```sh
rust/scripts/gen-test-map.sh           # every Swift file, its test count and how many are mapped
rust/scripts/gen-test-map.sh --check   # what CI runs: fails when a Swift test has no row
```

Both fail on a malformed row, a Swift or Rust test that doesn't exist, a test mapped twice, and a `deferred:` row that is
none of the above. `scripts/check.sh` runs the second.
