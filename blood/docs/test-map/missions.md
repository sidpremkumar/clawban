# Missions

What card 6b carries over, by Rust file. A row that waits says which package brings it.

Four things differ from Rust on purpose. A refusal says why in Clawban's words and has the mission's title, or other text from
outside, in `quoted`; Rust puts both in one sentence. The user approves a plan, or sends it back, by its revision: when another one came in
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

## `clawban-domain/src/mission/tests/waves.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/waves.rs` `one_continue_lets_the_whole_wave_go_and_refills_places` | `missions/build_tests.blood` "one Continue lets a whole wave go, and merges make room" |
| `clawban-domain/src/mission/tests/waves.rs` `side_by_side_starts_need_places_worktrees_and_separate_scopes` | `missions/build_tests.blood` "stages run side by side only with a place, a worktree and files of their own" |
| `clawban-domain/src/mission/tests/waves.rs` `the_limit_is_a_choice_with_a_default_and_a_ceiling` | `missions/build_tests.blood` "the user chooses how many stages run at once" |
| `clawban-domain/src/mission/tests/waves.rs` `a_higher_limit_starts_more_and_a_lower_one_fewer` | `missions/build_tests.blood` "the user chooses how many stages run at once", `missions/build_tests.blood` "stages run side by side only with a place, a worktree and files of their own" |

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
| `clawban-domain/src/mission/tests/planning.rs` `approving_makes_one_linked_card_per_stage_and_starts_the_build` | `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-domain/src/mission/tests/planning.rs` `keep_planning_sends_it_back_without_cards` | `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-domain/src/mission/tests/planning.rs` `briefs_without_a_proof_section_are_refused` | `missions/plan_tests.blood` "a plan that isn't ready is refused with what is missing" |
| `clawban-domain/src/mission/tests/planning.rs` `stage_agents_are_told_to_put_proof_in_the_pull_request` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/planning.rs` `run_to_end_waits_for_the_merge_before_dependent_stages` | `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage", `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/planning.rs` `a_plans_graph_is_validated_and_gives_waves_deps_and_scopes` | `missions/plan_tests.blood` "an order that doesn't hold is refused by name", `missions/scopes_tests.blood` "without a list of files globs are compared as patterns", `missions/plan_tests.blood` "waves follow the order, and a plan without one goes stage by stage" |
| `clawban-domain/src/mission/tests/planning.rs` `asking_for_a_boards_canvas_names_the_one_to_reuse` | later: step 8: the board's canvas is asked for from its screen |

## `clawban-domain/src/mission/tests/lifecycle.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/lifecycle.rs` `a_mission_goes_from_proposal_to_done` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/lifecycle.rs` `a_stage_cant_start_before_what_it_builds_on` | `missions/build_tests.blood` "a stage starts only after those it builds on have really merged" |
| `clawban-domain/src/mission/tests/lifecycle.rs` `each_phase_takes_only_its_own_events` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/lifecycle.rs` `a_cancelled_mission_starts_nothing` | later: step 6: a later part of `missions` |

## `clawban-domain/src/mission/tests/building.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/building.rs` `a_stages_status_follows_its_card` | `missions/build_tests.blood` "a stage stands where its card does" |
| `clawban-domain/src/mission/tests/building.rs` `the_checkpoint_is_sent_once_per_stage_and_pauses_the_mate` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `the_checkpoint_waits_while_the_agent_runs_or_a_decision_is_pending` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `the_checkpoint_differs_by_autonomy` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `a_paused_stage_is_asked_as_a_continue_card_with_a_notification` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/building.rs` `the_mate_can_press_continue_when_the_user_says_to_go_on` | `missions/build_tests.blood` "Continue lets the next stage go, for the user or whoever they said it to" |
| `clawban-domain/src/mission/tests/building.rs` `continue_asks_the_mate_to_start_the_next_stage_after_the_merge` | `missions/build_tests.blood` "Continue lets the next stage go, for the user or whoever they said it to" |
| `clawban-domain/src/mission/tests/building.rs` `a_pause_does_not_start_the_next_stage_on_its_own_after_a_merge` | `missions/build_tests.blood` "a pause holds after a merge, and a run to the end goes on once" |
| `clawban-domain/src/mission/tests/building.rs` `run_to_end_starts_the_next_stage_only_after_the_merge_and_once` | `missions/build_tests.blood` "a pause holds after a merge, and a run to the end goes on once", `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `every_stage_merged_moves_to_checks_with_one_message` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/building.rs` `a_failed_send_is_retried_without_duplicates` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/building.rs` `asking_is_allowed_in_build_and_the_stepper_shows_plan_while_it_waits` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/building.rs` `a_stage_shows_its_status_pull_request_and_missing_proof` | `missions/build_tests.blood` "a stage stands where its card does", `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `an_unanswered_question_blocks_the_move_to_checks` | later: step 6: a later part of `missions` |
| `clawban-domain/src/mission/tests/building.rs` `a_note_is_checked_again_once_it_was_sent` | `missions/build_tests.blood` "a note counts for nothing when the mission moved on while it was sent" |
| `clawban-domain/src/mission/tests/building.rs` `prerequisites_and_the_start_gate` | `missions/plan_tests.blood` "waves follow the order, and a plan without one goes stage by stage", `missions/build_tests.blood` "a stage starts only after those it builds on have really merged" |
| `clawban-domain/src/mission/tests/building.rs` `the_start_gate_holds_on_both_runtimes` | `missions/build_tests.blood` "a stage starts only after those it builds on have really merged", `missions/build_tests.blood` "a stage in Rex waits the same way" |
| `clawban-domain/src/mission/tests/building.rs` `the_stage_list_and_approval_include_wave_deps_and_scopes` | `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage", `missions/plan_tests.blood` "a minion is asked to vet the plan" |

## `clawban-domain/src/mission/tests/proof.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/proof.rs` `a_stages_proof_is_recorded_only_in_build` | `missions/proof_tests.blood` "a stage's proof is recorded, by tag or card, only in Build" |
| `clawban-domain/src/mission/tests/proof.rs` `proof_is_taken_from_the_pull_request_once_and_the_checkpoint_says_so` | `missions/proof_tests.blood` "proof is taken from the pull request, follows its words, and stays when they go" |
| `clawban-domain/src/mission/tests/proof.rs` `a_pull_request_without_a_proof_section_leaves_it_missing` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions", `missions/proof_tests.blood` "proof is taken from the pull request, follows its words, and stays when they go" |
| `clawban-domain/src/mission/tests/proof.rs` `the_mates_proof_is_never_replaced` | `missions/proof_tests.blood` "proof is taken from the pull request, follows its words, and stays when they go" |
| `clawban-domain/src/mission/tests/proof.rs` `the_mate_can_replace_proof_taken_from_the_pull_request_and_it_then_stays` | `missions/proof_tests.blood` "proof is taken from the pull request, follows its words, and stays when they go" |
| `clawban-domain/src/mission/tests/proof.rs` `proof_from_the_pull_request_follows_edits_and_is_kept_when_the_section_goes` | `missions/proof_tests.blood` "proof is taken from the pull request, follows its words, and stays when they go" |
| `clawban-domain/src/mission/tests/proof.rs` `proof_is_only_taken_in_build` | `missions/proof_tests.blood` "proof is taken from the pull request, follows its words, and stays when they go" |
| `clawban-domain/src/mission/tests/proof.rs` `proof_goes_stale_only_when_an_open_pull_requests_head_moves` | `missions/proof_tests.blood` "proof stays with the commit it was seen on, and goes stale when that moves" |
| `clawban-domain/src/mission/tests/proof.rs` `taken_proof_is_pinned_to_its_commit_and_unchanged_text_never_moves_it` | `missions/proof_tests.blood` "proof stays with the commit it was seen on, and goes stale when that moves", `missions/proof_tests.blood` "criteria turn passing only on evidence of their own, for their stage and a commit" |
| `clawban-domain/src/mission/tests/proof.rs` `recorded_proof_takes_the_given_commit_or_the_pull_requests` | `missions/proof_tests.blood` "recorded proof is of the commit that is given, or else of the pull request's" |
| `clawban-domain/src/mission/tests/proof.rs` `the_checkpoint_warns_of_stale_proof_on_an_open_pull_request_only` | `missions/proof_tests.blood` "proof stays with the commit it was seen on, and goes stale when that moves" |

## `clawban-domain/src/mission/tests/pr_proof.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/pr_proof.rs` `every_heading_level_counts` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `heading_names_are_case_insensitive_and_bare` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `no_section_or_no_body` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `an_empty_section_is_no_proof` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `the_first_section_wins` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `a_section_ends_at_a_same_or_higher_heading_and_keeps_lower_ones` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `a_heading_inside_a_code_fence_is_ignored` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `html_comments_are_stripped` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `links_are_kept_as_written` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `windows_line_endings` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `long_proof_is_capped` | `missions/proof_tests.blood` "the proof section is the one under a heading that names proof" |
| `clawban-domain/src/mission/tests/pr_proof.rs` `details_decode_with_and_without_proof_text` | not covered: Rust saved what it read of a pull request. Blood keeps `data.Pull` in memory only |
| `clawban-domain/src/mission/tests/pr_proof.rs` `the_head_commit_survives_a_save` | not covered: the same; nothing of it is saved |

## `clawban-engine/src/command/tests/missions.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_is_proposed_once` | `missions/rules_tests.blood` "a mission is proposed once, and only so many at a time" |
| `clawban-engine/src/command/tests/missions.rs` `approving_a_plan_makes_its_cards_and_leaves_the_rest_as_errands` | `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage", `missions/build_tests.blood` "a plan that is blocked or not reviewed yet isn't approved" |
| `clawban-engine/src/command/tests/missions.rs` `how_many_stages_run_at_once_comes_from_the_settings` | `missions/build_tests.blood` "the user chooses how many stages run at once", `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-engine/src/command/tests/missions.rs` `a_stage_starts_only_while_there_is_room` | `missions/build_tests.blood` "stages run side by side only with a place, a worktree and files of their own" |
| `clawban-engine/src/command/tests/missions.rs` `what_was_seen_outside_counts` | `missions/build_tests.blood` "stages run side by side only with a place, a worktree and files of their own" |
| `clawban-engine/src/command/tests/missions.rs` `the_live_mission_and_its_milestone_are_set` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `opening_a_missions_chat_makes_it_live_and_tells_who_has_it` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `picking_the_board_chat_clears_the_filter` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_without_a_coordinator_wants_a_mate` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_is_cancelled_in_every_open_phase_past_proposed` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_that_ended_is_not_cancelled` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `cancelling_releases_the_cards_and_clears_what_waits_on_the_user` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `deleting_the_unstarted_cards_keeps_every_started_one` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `cancelling_clears_the_filter_that_shows_the_mission` | later: step 8: the board screen's filter by mission |
| `clawban-engine/src/command/tests/missions.rs` `a_deleted_stage_card_does_not_hold_up_a_change_of_its_brief` | later: step 6: a later part of `missions` |
| `clawban-engine/src/command/tests/missions.rs` `a_caller_hears_its_own_step_in_the_answer_and_another_mate_as_an_errand` | `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-engine/src/command/tests/missions.rs` `a_stage_has_its_pull_request_and_says_when_its_proof_is_old` | later: step 6: a later part of `missions` |
