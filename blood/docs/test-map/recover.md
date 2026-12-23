# Coming back after a fault

The Rust app has no tests for this: a panic there ends one task, not the app. In Blood:

- `recover/keep_tests.blood`: what is saved, the report without anything private, when the app opens again and when it asks.
- `scripts/drive/cases/mac/recover.txt`: the same in the real app, with a guard that hangs or dies, and with updates.
