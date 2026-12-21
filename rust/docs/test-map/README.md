# Test map

Every Swift test in `Tests/ClawbanTests/` is ported one for one, or deferred with a reason. Each stage records its share
here, in its own file `S<n>.md`, and touches no other stage's file:

```markdown
| Swift file | Swift test | Rust test path or `deferred: reason` |
| --- | --- | --- |
| BoardOrderTests.swift | testMovesCardToTop | clawban_domain::board::tests::moves_card_to_top |
| BoardOrderTests.swift | testDragPreview | deferred: needs the board view (wave B) |
```

One row per Swift test, three cells, no `|` inside a cell. A stage claims a Swift file by mapping any test in it.

```sh
rust/scripts/gen-test-map.sh           # every Swift file, its test count and how many are mapped
rust/scripts/gen-test-map.sh --check   # files no stage has claimed, then files only partly mapped
```

Both fail on a malformed row, a Swift test that doesn't exist, or a test mapped twice. Unclaimed files are listed, not
failed: they are the work that is left.
