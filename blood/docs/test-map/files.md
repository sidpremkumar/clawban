# Files that are replaced whole

| Rust test | Blood |
| --- | --- |
| `clawban-store/src/atomic.rs` `a_crash_before_the_rename_leaves_the_old_file_valid` | `files/folder_tests.blood` "on a real disk, files are private from their first moment, and a killed save leaves the old one" |
| `clawban-store/src/atomic.rs` `a_failed_write_leaves_nothing_behind` | `files/folder_tests.blood` "on a real disk, a link is replaced and never followed, and a save that fails leaves nothing" |
| `clawban-store/src/atomic.rs` `a_panic_before_the_rename_leaves_the_old_file_and_nothing_else` | not covered: a trap ends the whole Blood app without cleaning up, so it is the same as a crash; `clear_leftovers` takes the temporary file at the next start |
| `clawban-store/src/atomic.rs` `files_are_private_and_links_are_not_followed` | `files/folder_tests.blood` "on a real disk, a link is replaced and never followed, and a save that fails leaves nothing", "in memory: saved, read, replaced, removed, and every failure has its reason" |
