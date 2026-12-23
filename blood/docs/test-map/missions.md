# Missions

What card 6b carries over, by Rust file. A row that waits says which package brings it.

Three things differ from Rust on purpose. A refusal says why in Clawban's words and has the mission's title, or other text from
outside, in `quoted`; Rust puts both in one sentence. And the SHA-256 under a digest is Apple's, passed in, so the tests here
compare the exact text that Rust hashes. The user approves a plan, or sends it back, by its revision: when another one came in
meanwhile they are asked to read it again. Rust takes the newest.

## `clawban-domain/src/mission/tests/validator.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/validator.rs` `a_linear_plan_keeps_no_deps_and_goes_one_wave_after_another` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/validator.rs` `stage_tags_resolve_to_stable_ids_and_unknown_ones_are_rejected` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/validator.rs` `cycles_are_found_and_the_exact_path_is_named` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/validator.rs` `invalid_paths_lengths_and_nested_new_paths_are_rejected` | `missions/scopes_tests.blood` "an entry has to be a path in the repository" |
| `clawban-domain/src/mission/tests/validator.rs` `an_overlap_names_the_tracked_file_both_stages_would_write` | `missions/scopes_tests.blood` "globs that match the same tracked file overlap, and the file is named" |
| `clawban-domain/src/mission/tests/validator.rs` `overlapping_globs_over_a_new_folder_are_rejected_too` | `missions/scopes_tests.blood` "globs that match the same tracked file overlap, and the file is named" |
| `clawban-domain/src/mission/tests/validator.rs` `new_paths_conflict_with_what_is_under_them_and_globs_that_match_them` | `missions/scopes_tests.blood` "a new path meets what is in it and the globs that reach it" |
| `clawban-domain/src/mission/tests/validator.rs` `without_a_repository_globs_are_compared_segment_by_segment` | `missions/scopes_tests.blood` "without a list of files globs are compared as patterns" |
| `clawban-domain/src/mission/tests/validator.rs` `waves_of_a_diamond_several_roots_and_a_corrupted_cycle` | `missions/plan_tests.blood` "waves follow the order, and a plan without one goes stage by stage" |
