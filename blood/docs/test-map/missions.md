# Missions

What card 6b carries over, by Rust file. A row that waits says which package brings it.

Five things differ from Rust on purpose. A refusal says why in Clawban's words and has the mission's title, or other text from
outside, in `quoted`; Rust puts both in one sentence. And the SHA-256 under a digest is Apple's, passed in, so the tests here
compare the exact text that Rust hashes. The user approves a plan, or sends it back, by its revision: when another one came in
meanwhile they are asked to read it again. Rust takes the newest.
While a plan waits for the user, an agent changes nothing they read or approve but by a new plan. Rust lets it change the title, goal, base branch and assumptions.
A stage may name at most 50 write scopes, which Rust doesn't limit: each is held against every file of the repository.

## `clawban-domain/src/mission/tests/validator.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/validator.rs` `a_linear_plan_keeps_no_deps_and_goes_one_wave_after_another` | `missions/plan_tests.blood` "waves follow the order, and a plan without one goes stage by stage", `missions/plan_tests.blood` "a plan brings its stages, and nothing the build would have to earn" |
| `clawban-domain/src/mission/tests/validator.rs` `stage_tags_resolve_to_stable_ids_and_unknown_ones_are_rejected` | `missions/plan_tests.blood` "an order that doesn't hold is refused by name" |
| `clawban-domain/src/mission/tests/validator.rs` `cycles_are_found_and_the_exact_path_is_named` | `missions/plan_tests.blood` "an order that doesn't hold is refused by name" |
| `clawban-domain/src/mission/tests/validator.rs` `invalid_paths_lengths_and_nested_new_paths_are_rejected` | `missions/scopes_tests.blood` "an entry has to be a path in the repository" |
| `clawban-domain/src/mission/tests/validator.rs` `an_overlap_names_the_tracked_file_both_stages_would_write` | `missions/scopes_tests.blood` "globs that match the same tracked file overlap, and the file is named" |
| `clawban-domain/src/mission/tests/validator.rs` `overlapping_globs_over_a_new_folder_are_rejected_too` | `missions/scopes_tests.blood` "globs that match the same tracked file overlap, and the file is named" |
| `clawban-domain/src/mission/tests/validator.rs` `new_paths_conflict_with_what_is_under_them_and_globs_that_match_them` | `missions/scopes_tests.blood` "a new path meets what is in it and the globs that reach it" |
| `clawban-domain/src/mission/tests/validator.rs` `without_a_repository_globs_are_compared_segment_by_segment` | `missions/scopes_tests.blood` "without a list of files globs are compared as patterns" |
| `clawban-domain/src/mission/tests/validator.rs` `waves_of_a_diamond_several_roots_and_a_corrupted_cycle` | `missions/plan_tests.blood` "waves follow the order, and a plan without one goes stage by stage" |

## `clawban-domain/src/mission/tests/planning.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/planning.rs` `asking_needs_planning_and_is_capped` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/planning.rs` `updating_sets_validates_and_clears_the_base_branch` | `missions/rules_tests.blood` "a mission's own words change, or none of them" |
| `clawban-domain/src/mission/tests/planning.rs` `updating_keeps_notes_and_defaults` | `missions/rules_tests.blood` "a mission's own words change, or none of them" |
| `clawban-domain/src/mission/tests/planning.rs` `a_submitted_plan_waits_for_approval_and_the_minion_vets_it` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/planning.rs` `a_plan_is_refused_with_thin_briefs_waiting_questions_or_in_the_wrong_phase` | `missions/plan_tests.blood` "a plan that isn't ready is refused with what is missing", `missions/plan_tests.blood` "a plan is only taken while it is being planned, and with nothing left to ask" |
| `clawban-domain/src/mission/tests/planning.rs` `without_a_minion_the_mate_is_told_to_vet_the_plan` | `missions/plan_tests.blood` "a plan brings its stages, and nothing the build would have to earn" |
| `clawban-domain/src/mission/tests/planning.rs` `the_minion_records_a_verdict_the_mate_hears` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/planning.rs` `resubmitting_clears_the_old_verdict` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/planning.rs` `approving_makes_one_linked_card_per_stage_and_starts_the_build` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/planning.rs` `keep_planning_sends_it_back_without_cards` | `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-domain/src/mission/tests/planning.rs` `briefs_without_a_proof_section_are_refused` | `missions/plan_tests.blood` "a plan that isn't ready is refused with what is missing" |
| `clawban-domain/src/mission/tests/planning.rs` `stage_agents_are_told_to_put_proof_in_the_pull_request` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/planning.rs` `run_to_end_waits_for_the_merge_before_dependent_stages` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/planning.rs` `a_plans_graph_is_validated_and_gives_waves_deps_and_scopes` | `missions/plan_tests.blood` "an order that doesn't hold is refused by name", `missions/scopes_tests.blood` "without a list of files globs are compared as patterns", `missions/plan_tests.blood` "waves follow the order, and a plan without one goes stage by stage" |
| `clawban-domain/src/mission/tests/planning.rs` `asking_for_a_boards_canvas_names_the_one_to_reuse` | later: step 8: the board's canvas is asked for from its screen |
