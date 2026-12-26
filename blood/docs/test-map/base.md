# Ids and time

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/ids.rs` `uuid_ids_round_trip_in_either_case_and_print_uppercase` | `base/ids_tests.blood` "ids are read in either case, written in capitals, and refuse what isn't one" |
| `clawban-domain/src/ids.rs` `random_ids_are_version_four` | `base/ids_tests.blood` "new ids come from the random bytes passed in" |
| `clawban-domain/src/time.rs` `parses_t3_timestamps` | `base/time_tests.blood` "moments are read and written as the older app does" |
| `clawban-domain/src/time.rs` `counts_from_2001_as_swift_does` | `base/time_tests.blood` "dates count from 2001 as Swift's do" |
| `clawban-domain/src/time.rs` `reads_offsets_and_refuses_impossible_dates` | `base/time_tests.blood` "moments are read and written as the older app does" |
| `clawban-domain/src/time.rs` `spans_read_as_people_say_them` | `base/time_tests.blood` "spans read as people say them" |
| `clawban-domain/src/time.rs` `every_moment_round_trips` | `base/time_tests.blood` "every moment comes back from its text" |
| `clawban-mcp/src/fencing.rs` `a_closing_tag_cant_end_the_fence` | `base/fence_tests.blood` "text from outside can't end its block, even when it knows the mark" |
| `clawban-mcp/src/fencing.rs` `prose_is_fenced_and_keys_to_look_things_up_by_are_not` | `mcp/marks_tests.blood` "prose is marked, and what other things are looked up by is not" |
| `clawban-mcp/src/fencing.rs` `a_summary_at_the_top_counts_by_where_the_data_comes_from` | `mcp/marks_tests.blood` "a summary at the top counts by where it comes from" |
| `clawban-mcp/src/fencing.rs` `the_reader_is_told_only_when_something_is_fenced` | `mcp/marks_tests.blood` "the reader is told only when something is marked, and only by our own mark" |

Version 4 UUIDs themselves are made by `std.Uuid.v4`, which is Blood's to test.
