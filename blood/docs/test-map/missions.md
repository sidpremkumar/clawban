# Missions

What card 6b carries over, by Rust file. A row that waits says which package brings it.

Five things differ from Rust on purpose. A refusal says why in Clawban's words and has the mission's title, or other text from
outside, in `quoted`; Rust puts both in one sentence. The user approves a plan, or sends it back, by its revision: when another one came in
meanwhile they are asked to read it again. Rust takes the newest.
While a plan waits for the user, an agent changes nothing they read or approve but by a new plan. Rust lets it change the title, goal, base branch and assumptions.
A review that blocks a plan stays until there is a new plan, or until the minion, or the captain of a board without one, reviews it again.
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
| `clawban-domain/src/mission/tests/planning.rs` `asking_needs_planning_and_is_capped` | `missions/rules_tests.blood` "questions are asked a few at a time, and only while there is something to decide", `missions/saved_tests.blood` "a mission with everything in it survives a save" |
| `clawban-domain/src/mission/tests/planning.rs` `updating_sets_validates_and_clears_the_base_branch` | `missions/rules_tests.blood` "a mission's own words change, or none of them" |
| `clawban-domain/src/mission/tests/planning.rs` `updating_keeps_notes_and_defaults` | `missions/rules_tests.blood` "a mission's own words change, or none of them" |
| `clawban-domain/src/mission/tests/planning.rs` `a_submitted_plan_waits_for_approval_and_the_minion_vets_it` | `missions/plan_tests.blood` "a plan brings its stages, and nothing the build would have to earn", `missions/plan_tests.blood` "a minion is asked to vet the plan", `missions/checks_tests.blood` "the minion is asked for a review until that got through" |
| `clawban-domain/src/mission/tests/planning.rs` `a_plan_is_refused_with_thin_briefs_waiting_questions_or_in_the_wrong_phase` | `missions/plan_tests.blood` "a plan that isn't ready is refused with what is missing", `missions/plan_tests.blood` "a plan is only taken while it is being planned, and with nothing left to ask" |
| `clawban-domain/src/mission/tests/planning.rs` `without_a_minion_the_mate_is_told_to_vet_the_plan` | `missions/plan_tests.blood` "a plan brings its stages, and nothing the build would have to earn" |
| `clawban-domain/src/mission/tests/planning.rs` `the_minion_records_a_verdict_the_mate_hears` | `missions/checks_tests.blood` "a review counts only for the plan it read", `missions/checks_tests.blood` "the worst of a review's verdicts counts" |
| `clawban-domain/src/mission/tests/planning.rs` `resubmitting_clears_the_old_verdict` | `missions/plan_tests.blood` "a plan brings its stages, and nothing the build would have to earn", `missions/checks_tests.blood` "a review counts only for the plan it read" |
| `clawban-domain/src/mission/tests/planning.rs` `approving_makes_one_linked_card_per_stage_and_starts_the_build` | `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-domain/src/mission/tests/planning.rs` `keep_planning_sends_it_back_without_cards` | `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-domain/src/mission/tests/planning.rs` `briefs_without_a_proof_section_are_refused` | `missions/plan_tests.blood` "a plan that isn't ready is refused with what is missing" |
| `clawban-domain/src/mission/tests/planning.rs` `stage_agents_are_told_to_put_proof_in_the_pull_request` | `missions/mate_tests.blood` "a mission mate is told of its own mission and no other" |
| `clawban-domain/src/mission/tests/planning.rs` `run_to_end_waits_for_the_merge_before_dependent_stages` | `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage", `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/planning.rs` `a_plans_graph_is_validated_and_gives_waves_deps_and_scopes` | `missions/plan_tests.blood` "an order that doesn't hold is refused by name", `missions/scopes_tests.blood` "without a list of files globs are compared as patterns", `missions/plan_tests.blood` "waves follow the order, and a plan without one goes stage by stage" |
| `clawban-domain/src/mission/tests/planning.rs` `asking_for_a_boards_canvas_names_the_one_to_reuse` | `rules/crew_tests.blood` "only the user asks the captain for the board's canvas, in Clawban's own words, and once while that is on its way" |

## `clawban-domain/src/mission/tests/artifacts.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/artifacts.rs` `a_mission_from_before_planning_artifacts_decodes_without_loss` | `missions/saved_tests.blood` "a mission from before a field was there still loads" |
| `clawban-domain/src/mission/tests/artifacts.rs` `planning_artifacts_survive_a_save` | `missions/saved_tests.blood` "a mission with everything in it survives a save" |
| `clawban-domain/src/mission/tests/artifacts.rs` `the_plan_digest_is_the_same_as_swifts_and_ignores_what_happens_in_the_build` | `missions/digest_tests.blood` "digests are the older app's", "what the build changes isn't in the digest", `missions/amendments_tests.blood` "amendments apply in the order of their numbers, however they were approved" |
| `clawban-domain/src/mission/tests/artifacts.rs` `scoping_and_criteria_are_validated_and_approving_freezes_the_plan` | `missions/plan_tests.blood` "criteria and scoping are checked", `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-domain/src/mission/tests/artifacts.rs` `a_frozen_plan_changes_only_through_amendments_the_user_resolves` | `missions/amendments_tests.blood` "an approved plan changes only through an amendment that the user approves", `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-domain/src/mission/tests/artifacts.rs` `a_card_that_drifted_from_its_frozen_brief_cant_start_until_amended` | `missions/amendments_tests.blood` "a new brief goes on the card, and lets a stage start whose notes had drifted", `missions/build_tests.blood` "a stage starts only after those it builds on have really merged" |
| `clawban-domain/src/mission/tests/artifacts.rs` `a_criterion_passes_only_on_evidence_of_its_own` | `missions/proof_tests.blood` "criteria turn passing only on evidence of their own, for their stage and a commit", `missions/proof_tests.blood` "a criterion is met only by a line that says so" |
| `clawban-domain/src/mission/tests/artifacts.rs` `the_handoff_digest_survives_a_save` | `missions/saved_tests.blood` "a mission with everything in it survives a save" |
| `clawban-domain/src/mission/tests/artifacts.rs` `a_plan_that_comes_after_approval_or_a_question_is_refused` | `missions/plan_tests.blood` "a plan is only taken while it is being planned, and with nothing left to ask", `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-domain/src/mission/tests/artifacts.rs` `scoping_and_criteria_cant_be_edited_in_approve` | `missions/plan_tests.blood` "scoping and criteria change only while it is planned" |
| `clawban-domain/src/mission/tests/artifacts.rs` `amendments_cant_collide_and_apply_in_their_own_order` | `missions/amendments_tests.blood` "amendments apply in the order of their numbers, however they were approved" |
| `clawban-domain/src/mission/tests/artifacts.rs` `a_moved_head_makes_passing_criteria_stale_while_the_pull_request_is_open` | `missions/proof_tests.blood` "recorded proof is of the commit that is given, or else of the pull request's" |
| `clawban-domain/src/mission/tests/artifacts.rs` `amendments_are_only_proposed_in_build` | `missions/amendments_tests.blood` "an amendment that doesn't hold up is refused" |
| `clawban-domain/src/mission/tests/artifacts.rs` `a_lens_saved_twice_counts_once_and_the_last_wins` | later: step 8: open. not shown: read in `screens/missions/words.blood`: of two saved scopings by one lens the last is shown. No test names it |
| `clawban-domain/src/mission/tests/artifacts.rs` `lists_and_briefs_have_limits` | `missions/plan_tests.blood` "criteria and scoping are checked", `missions/amendments_tests.blood` "an amendment that doesn't hold up is refused", `missions/amendments_tests.blood` "what planning missed is kept, all of it or none" |

## `clawban-domain/src/mission/tests/model.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/model.rs` `answers_are_numbered_in_the_users_words` | `missions/rules_tests.blood` "an answer becomes the next decision in the user's words" |
| `clawban-domain/src/mission/tests/model.rs` `a_blank_answer_changes_nothing` | `missions/rules_tests.blood` "an answer becomes the next decision in the user's words" |
| `clawban-domain/src/mission/tests/model.rs` `find_by_id_title_or_the_only_open_mission` | `mcp/tools/lookup_tests.blood` "a mission is found by id, link or name, and a mate has only its own" |
| `clawban-domain/src/mission/tests/model.rs` `progress_counts_cards_in_done_columns` | `missions/page_tests.blood` "a mission's page says where each stage stands" |
| `clawban-domain/src/mission/tests/model.rs` `messages_carry_what_the_mate_needs` | `missions/seats_tests.blood` "a new mission's mate is told, and so is the captain", `missions/rules_tests.blood` "opening a mission's chat makes it the live one", `missions/rules_tests.blood` "an answer becomes the next decision in the user's words" |
| `clawban-domain/src/mission/tests/model.rs` `missions_survive_a_save_and_reload` | `missions/saved_tests.blood` "a mission with everything in it survives a save" |
| `clawban-domain/src/mission/tests/model.rs` `starting_a_mission_proposes_it_and_waits_for_the_user` | `missions/rules_tests.blood` "a mission is proposed once, and only so many at a time" |
| `clawban-domain/src/mission/tests/model.rs` `a_missions_canvas_survives_a_save_and_old_data_loads` | `missions/saved_tests.blood` "a mission with everything in it survives a save", `missions/saved_tests.blood` "a mission from before a field was there still loads" |
| `clawban-domain/src/mission/tests/model.rs` `a_mission_saved_before_the_base_branch_still_decodes_and_the_field_round_trips` | `missions/saved_tests.blood` "a mission with everything in it survives a save", `missions/saved_tests.blood` "a mission from before a field was there still loads" |
| `clawban-domain/src/mission/tests/model.rs` `old_saved_missions_still_load` | `missions/saved_tests.blood` "a mission from before a field was there still loads" |
| `clawban-domain/src/mission/tests/model.rs` `old_saved_stages_without_build_fields_still_decode` | `missions/saved_tests.blood` "a mission from before a field was there still loads" |
| `clawban-domain/src/mission/tests/model.rs` `old_saved_proof_without_a_source_counts_as_the_mates` | `missions/saved_tests.blood` "a mission from before a field was there still loads" |
| `clawban-domain/src/mission/tests/model.rs` `stage_graph_fields_are_backward_compatible_in_saved_data` | `missions/saved_tests.blood` "a mission from before a field was there still loads", `missions/saved_tests.blood` "a mission with everything in it survives a save" |
| `clawban-domain/src/mission/tests/model.rs` `filter_keeps_only_that_missions_cards_and_none_keeps_all` | `screens/board/page_tests.blood` "a picked mission shows its cards alone and says how far it is", `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it", `mac/cards_tests.blood` "only a mission's cards show with its filter, also while the panel is closed" |
| `clawban-domain/src/mission/tests/model.rs` `board_filter_only_names_an_open_mission` | later: step 8: open. not shown: read in `mac/missions.blood`: the filter ends with its mission. No test names it |
| `clawban-domain/src/mission/tests/model.rs` `the_facts_the_board_needs_come_from_the_mission` | `missions/page_tests.blood` "a mission's page says where each stage stands", `missions/seats_tests.blood` "what waits on the user goes along with their words" |

## `clawban-domain/src/mission/tests/lifecycle.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/lifecycle.rs` `a_mission_goes_from_proposal_to_done` | `missions/sequences_tests.blood` "the rules hold in any order, and the sequences reach them", `missions/checks_tests.blood` "both checks have to pass, and the coordinator hears what the minion found" |
| `clawban-domain/src/mission/tests/lifecycle.rs` `a_stage_cant_start_before_what_it_builds_on` | `missions/build_tests.blood` "a stage starts only after those it builds on have really merged" |
| `clawban-domain/src/mission/tests/lifecycle.rs` `each_phase_takes_only_its_own_events` | `missions/rules_tests.blood` "each phase takes only its own commands" |
| `clawban-domain/src/mission/tests/lifecycle.rs` `a_cancelled_mission_starts_nothing` | `missions/rules_tests.blood` "the user says not now to a proposal", `missions/sequences_tests.blood` "the rules hold in any order, and the sequences reach them" |

## `clawban-domain/src/mission/tests/building.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/building.rs` `a_stages_status_follows_its_card` | `missions/build_tests.blood` "a stage stands where its card does" |
| `clawban-domain/src/mission/tests/building.rs` `the_checkpoint_is_sent_once_per_stage_and_pauses_the_mate` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `the_checkpoint_waits_while_the_agent_runs_or_a_decision_is_pending` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `the_checkpoint_differs_by_autonomy` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `a_paused_stage_is_asked_as_a_continue_card_with_a_notification` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions", `missions/build_tests.blood` "Continue lets the next stage go, for the user or whoever they said it to", `missions/seats_tests.blood` "what waits on the user goes along with their words" |
| `clawban-domain/src/mission/tests/building.rs` `the_mate_can_press_continue_when_the_user_says_to_go_on` | `missions/build_tests.blood` "Continue lets the next stage go, for the user or whoever they said it to" |
| `clawban-domain/src/mission/tests/building.rs` `continue_asks_the_mate_to_start_the_next_stage_after_the_merge` | `missions/build_tests.blood` "Continue lets the next stage go, for the user or whoever they said it to" |
| `clawban-domain/src/mission/tests/building.rs` `a_pause_does_not_start_the_next_stage_on_its_own_after_a_merge` | `missions/build_tests.blood` "a pause holds after a merge, and a run to the end goes on once" |
| `clawban-domain/src/mission/tests/building.rs` `run_to_end_starts_the_next_stage_only_after_the_merge_and_once` | `missions/build_tests.blood` "a pause holds after a merge, and a run to the end goes on once", `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `every_stage_merged_moves_to_checks_with_one_message` | `missions/build_tests.blood` "the mission moves to Checks when every stage has merged", `missions/checks_tests.blood` "the checks are asked for once every stage has merged, until that got through" |
| `clawban-domain/src/mission/tests/building.rs` `a_failed_send_is_retried_without_duplicates` | `missions/build_tests.blood` "a message that didn't get through stays owed", `missions/checks_tests.blood` "the checks are asked for once every stage has merged, until that got through" |
| `clawban-domain/src/mission/tests/building.rs` `asking_is_allowed_in_build_and_the_stepper_shows_plan_while_it_waits` | `missions/rules_tests.blood` "questions are asked a few at a time, and only while there is something to decide", `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions", `missions/page_tests.blood` "no Continue is offered while a decision waits" |
| `clawban-domain/src/mission/tests/building.rs` `a_stage_shows_its_status_pull_request_and_missing_proof` | `missions/build_tests.blood` "a stage stands where its card does", `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions" |
| `clawban-domain/src/mission/tests/building.rs` `an_unanswered_question_blocks_the_move_to_checks` | `missions/build_tests.blood` "a note counts for nothing when the mission moved on while it was sent", `missions/page_tests.blood` "no Continue is offered while a decision waits" |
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

## `clawban-domain/src/mission/tests/review.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/review.rs` `the_verdict_is_the_worst_of_the_overall_one_and_the_lenses` | `missions/checks_tests.blood` "the worst of a review's verdicts counts" |
| `clawban-domain/src/mission/tests/review.rs` `a_blocked_lens_blocks_approval_and_the_mate_hears_it` | `missions/checks_tests.blood` "a review counts only for the plan it read", `missions/build_tests.blood` "a plan that is blocked or not reviewed yet isn't approved", `missions/checks_tests.blood` "the worst of a review's verdicts counts" |
| `clawban-domain/src/mission/tests/review.rs` `each_submission_is_a_new_revision_and_stale_reviews_are_rejected` | `missions/checks_tests.blood` "a review counts only for the plan it read", `missions/plan_tests.blood` "a minion is asked to vet the plan" |
| `clawban-domain/src/mission/tests/review.rs` `a_lens_review_needs_all_five_once_and_caps_disagreements` | `missions/checks_tests.blood` "a review with lenses has all five, once each", `missions/checks_tests.blood` "a review counts only for the plan it read", `missions/checks_tests.blood` "the worst of a review's verdicts counts" |
| `clawban-domain/src/mission/tests/review.rs` `approving_waits_for_the_minions_review_of_this_revision` | `missions/build_tests.blood` "a plan that is blocked or not reviewed yet isn't approved" |
| `clawban-domain/src/mission/tests/review.rs` `approve_anyway_works_while_the_review_is_pending` | `missions/build_tests.blood` "a plan that is blocked or not reviewed yet isn't approved" |
| `clawban-domain/src/mission/tests/review.rs` `without_a_minion_approval_needs_no_review_but_blocked_still_blocks` | `missions/checks_tests.blood` "the worst of a review's verdicts counts", `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-domain/src/mission/tests/review.rs` `a_review_from_before_the_lenses_decodes_and_can_still_be_recorded` | `missions/saved_tests.blood` "a review from before there were lenses counts", `missions/checks_tests.blood` "a review counts only for the plan it read" |
| `clawban-domain/src/mission/tests/review.rs` `a_lens_review_must_name_its_revision` | `missions/checks_tests.blood` "a review counts only for the plan it read", `missions/checks_tests.blood` "a review with lenses has all five, once each" |
| `clawban-domain/src/mission/tests/review.rs` `a_lens_saved_twice_shows_once_and_the_worst_opens_first` | `screens/missions/missions_tests.blood` "a review opens on its worst lens, and a new one on its own" |
| `clawban-domain/src/mission/tests/review.rs` `revisions_zero_and_one_are_accepted` | not covered: 0 and 1 were numbers a JSON library read as true and false. Here the field is a `u32` |

## `clawban-domain/src/mission/tests/checking.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/checking.rs` `entering_checks_asks_the_minion_once_and_marks_both_running` | `missions/checks_tests.blood` "the checks are asked for once every stage has merged, until that got through" |
| `clawban-domain/src/mission/tests/checking.rs` `without_a_minion_the_mate_gets_the_request` | `missions/checks_tests.blood` "the checks are asked for once every stage has merged, until that got through" |
| `clawban-domain/src/mission/tests/checking.rs` `a_failed_request_is_retried_once_without_duplicates` | `missions/checks_tests.blood` "the checks are asked for once every stage has merged, until that got through" |
| `clawban-domain/src/mission/tests/checking.rs` `recording_a_pass_and_a_fail` | `missions/checks_tests.blood` "both checks have to pass, and the coordinator hears what the minion found" |
| `clawban-domain/src/mission/tests/checking.rs` `check_results_are_refused_when_they_say_nothing_or_come_at_the_wrong_time` | `missions/checks_tests.blood` "a result that says nothing is refused, and one that came early is kept" |
| `clawban-domain/src/mission/tests/checking.rs` `both_passed_finishes_the_mission_and_tells_the_mate_once` | `missions/checks_tests.blood` "both checks have to pass, and the coordinator hears what the minion found" |
| `clawban-domain/src/mission/tests/checking.rs` `the_mate_runs_the_checks_itself_when_there_is_no_minion` | `missions/checks_tests.blood` "a result that says nothing is refused, and one that came early is kept" |
| `clawban-domain/src/mission/tests/checking.rs` `running_the_checks_again_resets_them_and_asks_once` | `missions/checks_tests.blood` "both checks have to pass, and the coordinator hears what the minion found" |
| `clawban-domain/src/mission/tests/checking.rs` `finish_anyway_closes_the_mission_only_from_checks` | `missions/checks_tests.blood` "the user may finish without the checks, but only then" |
| `clawban-domain/src/mission/tests/checking.rs` `a_result_recorded_while_the_request_was_sending_is_kept` | `missions/checks_tests.blood` "a result that says nothing is refused, and one that came early is kept" |
| `clawban-domain/src/mission/tests/checking.rs` `old_saved_missions_without_checks_decode` | `missions/saved_tests.blood` "a mission from before a field was there still loads", `missions/checks_tests.blood` "the user may finish without the checks, but only then" |

## `clawban-domain/src/mission/tests/cancelling.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/cancelling.rs` `only_cards_nothing_was_started_on_are_unstarted` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on" |
| `clawban-domain/src/mission/tests/cancelling.rs` `the_preview_counts_running_agents_and_open_prs` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on" |
| `clawban-domain/src/mission/tests/cancelling.rs` `the_preview_uses_the_agent_and_pr_predicates` | `missions/checks_tests.blood` "a mission is cancelled in any phase after the proposal, and nothing waits on the user then". The sheet comes with step 8 |
| `clawban-domain/src/mission/tests/cancelling.rs` `cancelling_drops_the_stages_cards_and_tells_the_coordinator_what_was_deleted` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on" |
| `clawban-domain/src/mission/tests/cancelling.rs` `the_proposed_path_is_still_not_now` | `missions/rules_tests.blood` "the user says not now to a proposal" |
| `clawban-domain/src/mission/tests/cancelling.rs` `the_cancelled_message_tells_the_mate_to_stop_and_names_running_agents` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on" |

## `clawban-domain/src/mission/tests/properties.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/properties.rs` `the_rules_hold_and_the_sequences_reach_them` | `missions/sequences_tests.blood` "the rules hold in any order, and the sequences reach them", "the rules hold from a proposal on" |
| `clawban-domain/src/mission/tests/properties.rs` `done_takes_both_checks_or_the_users_word` | `missions/sequences_tests.blood` "the rules hold in any order, and the sequences reach them", "the rules hold from a proposal on" |
| `clawban-domain/src/mission/tests/properties.rs` `a_stage_waits_for_what_it_depends_on` | `missions/sequences_tests.blood` "the rules hold in any order, and the sequences reach them", "the rules hold from a proposal on" |
| `clawban-domain/src/mission/tests/properties.rs` `never_more_stages_run_than_the_limit` | `missions/sequences_tests.blood` "the rules hold in any order, and the sequences reach them", "the rules hold from a proposal on" |
| `clawban-domain/src/mission/tests/properties.rs` `cancelled_is_the_end` | `missions/sequences_tests.blood` "the rules hold in any order, and the sequences reach them", "the rules hold from a proposal on" |
| `clawban-domain/src/mission/tests/properties.rs` `only_an_approval_makes_cards` | `missions/sequences_tests.blood` "the rules hold in any order, and the sequences reach them", "the rules hold from a proposal on" |

## `clawban-domain/src/mission/tests/mates.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/mates.rs` `old_data_without_mates_or_messages_decodes` | `missions/saved_tests.blood` "a mission from before a field was there still loads" |
| `clawban-domain/src/mission/tests/mates.rs` `a_missions_mate_and_the_messages_survive_a_save` | `missions/saved_tests.blood` "a mission with everything in it survives a save" |
| `clawban-domain/src/mission/tests/mates.rs` `the_message_board_keeps_the_newest` | `rules/crew_tests.blood` "a board keeps its last notes, and a long one is cut" |
| `clawban-domain/src/mission/tests/mates.rs` `mission_mates_are_coordinators_while_the_mission_is_open` | `monitor/settling_tests.blood` "a mission mate's thread is settled for a card only once its mission is over", `monitor/settling_tests.blood` "a coordinator's thread is never settled for a card, whichever board it is the coordinator of" |
| `clawban-domain/src/mission/tests/mates.rs` `instruction_updates_know_a_mission_mates_role` | `crew/upkeep_tests.blood` "a mission's own mate hears of new instructions, and coordinators in Rex are only looked at and measured", `crew/upkeep_tests.blood` "one version below, a coordinator hears all of its instructions, and at the version or above nothing" |
| `clawban-domain/src/mission/tests/mates.rs` `a_mate_that_started_is_the_missions_until_it_is_settled` | `missions/seats_tests.blood` "a new mission's mate is told, and so is the captain", `missions/seats_tests.blood` "a mission that was under way is handed to its mate, and the captain hears so" |
| `clawban-domain/src/mission/tests/mates.rs` `review_and_check_messages_reach_the_missions_mate` | `missions/checks_tests.blood` "what a mission has to say goes to its own mate while it has one" |
| `clawban-domain/src/mission/tests/mates.rs` `a_mission_without_a_mate_still_reports_to_the_captain` | `missions/checks_tests.blood` "a review counts only for the plan it read", `missions/checks_tests.blood` "what a mission has to say goes to its own mate while it has one" |
| `clawban-domain/src/mission/tests/mates.rs` `posts_are_truncated` | `rules/crew_tests.blood` "a board keeps its last notes, and a long one is cut" |

## `clawban-domain/src/mission/tests/mate_routing.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/mate_routing.rs` `build_notes_go_to_the_missions_mate` | `missions/checks_tests.blood` "what a mission has to say goes to its own mate while it has one" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `a_mission_from_before_mission_mates_keeps_its_notes_with_the_captain` | `missions/build_tests.blood` "a pull request that is up is told once, and waits for the agent and for decisions", `missions/build_tests.blood` "the mission moves to Checks when every stage has merged". `told` names who hears it |
| `clawban-domain/src/mission/tests/mate_routing.rs` `a_settled_mate_falls_back_to_the_captain` | `missions/checks_tests.blood` "what a mission has to say goes to its own mate while it has one" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `checks_go_to_the_missions_mate_without_a_minion` | `missions/checks_tests.blood` "what a mission has to say goes to its own mate while it has one" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `checks_still_go_to_the_minion_when_there_is_one` | `missions/checks_tests.blood` "what a mission has to say goes to its own mate while it has one" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `checks_of_a_mission_without_a_mate_go_to_the_captain` | `missions/checks_tests.blood` "the checks are asked for once every stage has merged, until that got through" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `a_rex_mission_mate_gets_its_notes_too` | not covered: a mate's seat is told the same way in Rex; which program that is only `engine` knows |
| `clawban-domain/src/mission/tests/mate_routing.rs` `an_event_on_a_stages_card_reaches_the_missions_mate` | `rules/report_tests.blood` "an agent's news goes to its mission's mate, else to the minion, else to the captain" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `starting_a_mate_asks_for_one_and_a_second_is_ignored` | `missions/rules_tests.blood` "the user starts planning, and the mission gets a mate", `missions/seats_tests.blood` "a new mission's mate is told, and so is the captain" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `a_failed_start_keeps_the_captain_and_tells_the_user` | `missions/seats_tests.blood` "without a mate the captain keeps the mission, and the Inbox says so once" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `a_closed_mission_gets_no_mate` | `missions/seats_tests.blood` "a new mission's mate is told, and so is the captain" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `only_started_missions_without_a_mate_are_handed_off` | `missions/rules_tests.blood` "opening a mission's chat makes it the live one" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `a_handoff_respects_the_retry_delay` | `engine/seats_tests.blood` "two starts for one seat close together give one agent, and a failed one is made again after five minutes and not before" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `no_handoff_for_proposals_or_finished_missions` | `missions/rules_tests.blood` "opening a mission's chat makes it the live one" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `starting_planning_starts_the_missions_mate_and_tells_both` | `missions/rules_tests.blood` "the user starts planning, and the mission gets a mate", `missions/seats_tests.blood` "a new mission's mate is told, and so is the captain" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `starting_planning_falls_back_to_the_captain_without_the_note` | `missions/seats_tests.blood` "without a mate the captain keeps the mission, and the Inbox says so once" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `planning_only_starts_from_a_proposal` | `missions/rules_tests.blood` "the user starts planning, and the mission gets a mate" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `a_finished_missions_mate_settles_after_a_while_and_once` | `missions/seats_tests.blood` "a new mission's mate is told, and so is the captain". When it is settled is `engine`'s |
| `clawban-domain/src/mission/tests/mate_routing.rs` `an_open_missions_mate_is_never_settled` | `missions/seats_tests.blood` "a new mission's mate is told, and so is the captain" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `the_captain_hears_of_a_switch_only_while_it_runs_the_mission` | `missions/rules_tests.blood` "opening a mission's chat makes it the live one" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `completing_a_board_settles_its_open_missions_mates` | `rules/boards_tests.blood` "completing a board settles the agents that are done, and leaves the others alone"; the words are in `sidebar/sidebar_tests.blood` "before a board is completed the user reads who is settled and who is skipped" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `one_missions_mate_in_the_completion_message` | `sidebar/sidebar_tests.blood` "before a board is completed the user reads who is settled and who is skipped" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `a_hand_written_older_mission_decodes_without_a_mate` | `missions/saved_tests.blood` "a mission from before a field was there still loads" |
| `clawban-domain/src/mission/tests/mate_routing.rs` `an_older_mission_in_build_routes_to_the_captain_until_it_has_a_mate` | `missions/saved_tests.blood` "a mission from before a field was there still loads", `missions/seats_tests.blood` "a mission that was under way is handed to its mate, and the captain hears so", `missions/checks_tests.blood` "what a mission has to say goes to its own mate while it has one" |

## `clawban-domain/src/mission/tests/chat_route.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/chat_route.rs` `the_boards_tab_shows_the_captain` | `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate", `mac/missions_tests.blood` "the chat of a mission's mate has the mission's name, and the captain's has its own again after it", `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `clawban-domain/src/mission/tests/chat_route.rs` `a_mission_with_its_own_mate_shows_that_mate` | `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate", `mac/missions_tests.blood` "the chat of a mission's mate has the mission's name, and the captain's has its own again after it", `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `clawban-domain/src/mission/tests/chat_route.rs` `a_mission_from_before_mission_mates_stays_with_the_captain_while_it_is_handed_off` | `engine/seats_tests.blood` "two starts for one seat close together give one agent, and a failed one is made again after five minutes and not before", `engine/seats_tests.blood` "how a start went and what a dry run held back is remembered until the board and its missions go" |
| `clawban-domain/src/mission/tests/chat_route.rs` `a_settled_mate_on_an_open_mission_falls_back_to_the_captain` | `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate", `mac/missions_tests.blood` "the chat of a mission's mate has the mission's name, and the captain's has its own again after it", `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `clawban-domain/src/mission/tests/chat_route.rs` `after_a_failed_start_the_tab_says_with_board_captain_even_once_a_retry_is_allowed` | `engine/seats_tests.blood` "two starts for one seat close together give one agent, and a failed one is made again after five minutes and not before", `engine/seats_tests.blood` "how a start went and what a dry run held back is remembered until the board and its missions go" |
| `clawban-domain/src/mission/tests/chat_route.rs` `a_start_in_flight_says_handing_off` | `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate", `mac/missions_tests.blood` "the chat of a mission's mate has the mission's name, and the captain's has its own again after it", `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `clawban-domain/src/mission/tests/chat_route.rs` `recipients_are_the_captain_then_open_missions_with_their_own_mate` | `screens/inbox/crew_tests.blood` "a message goes once to the captain or to a mission's mate, and only to one who is there" |
| `clawban-domain/src/mission/tests/chat_route.rs` `no_captain_no_board_recipient` | `screens/inbox/crew_tests.blood` "a message goes once to the captain or to a mission's mate, and only to one who is there" |
| `clawban-domain/src/mission/tests/chat_route.rs` `a_message_is_kept_in_the_users_words_and_delivered_with_a_prefix` | `rules/tell_tests.blood` "a message says who sends it, and only those who may send it do" |
| `clawban-domain/src/mission/tests/chat_route.rs` `a_message_to_the_captain_says_how_to_reach_a_missions_mate` | `rules/tell_tests.blood` "a message says who sends it, and only those who may send it do" |
| `clawban-domain/src/mission/tests/chat_route.rs` `blank_text_is_no_message` | `screens/inbox/crew_tests.blood` "a message goes once to the captain or to a mission's mate, and only to one who is there" |
| `clawban-domain/src/mission/tests/chat_route.rs` `a_failed_send_says_the_message_was_kept` | `engine/outbox_tests.blood` "whoever tells a coordinator something hears why it waits, and nothing when it goes at once" |
| `clawban-domain/src/mission/tests/chat_route.rs` `short_names` | `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate", `mac/missions_tests.blood` "the chat of a mission's mate has the mission's name, and the captain's has its own again after it", `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |

## `clawban-domain/src/mission/tests/mentions.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/mentions.rs` `a_mission_link_round_trips` | `screens/pick/skills_tests.blood` "a name goes into the message as a link that Clawban opens" |
| `clawban-domain/src/mission/tests/mentions.rs` `search_lists_open_missions_only` | `rules/names_tests.blood` "a message can name this board's missions and cards first, then other boards with who is on them, and their cards last" |
| `clawban-domain/src/mission/tests/mentions.rs` `search_ranks_title_prefix_then_words_then_goal` | `kit/composer/offers_tests.blood` "this board's names come before other boards', and what is found by its branch, number or goal after what is called so" |
| `clawban-domain/src/mission/tests/mentions.rs` `typing_mission_lists_them_all` | `kit/composer/offers_tests.blood` "this board's names come before other boards', and what is found by its branch, number or goal after what is called so": "miss" |
| `clawban-domain/src/mission/tests/mentions.rs` `search_honours_the_limit` | `rules/names_tests.blood` "of thousands of cards a page has this board's, and says how many it leaves out" |
| `clawban-domain/src/mission/tests/mentions.rs` `a_reference_is_a_markdown_link_to_the_mission` | `screens/pick/skills_tests.blood` "a name goes into the message as a link that Clawban opens" |
| `clawban-domain/src/mission/tests/mentions.rs` `inserting_at_the_cursor_spaces_the_reference` | `kit/composer/offers_tests.blood` "a pick takes the place of what was typed, with one space after it" |
| `clawban-domain/src/mission/tests/mentions.rs` `inserting_replaces_the_at_token` | `kit/composer/offers_tests.blood` "a pick takes the place of what was typed, with one space after it" |
| `clawban-domain/src/mission/tests/mentions.rs` `mates_are_told_about_mission_links` | later: step 8: open. not shown: read in `rules/captain.blood`: a mate is told how to link to a mission. No test names it |

## `clawban-domain/src/mission/tests/linear.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/linear.rs` `off_by_default` | `missions/saved_tests.blood` "a mission from before a field was there still loads". Which missions sync is `linear`'s |
| `clawban-domain/src/mission/tests/linear.rs` `no_project_or_no_linear_syncs_nothing` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync" |
| `clawban-domain/src/mission/tests/linear.rs` `only_missions_from_build_on_sync` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync", `monitor/milestones_tests.blood` "while a plan waits nothing is written or taken over, and a goal changed in Linear meanwhile isn't forgotten" |
| `clawban-domain/src/mission/tests/linear.rs` `a_local_rename_is_pushed` | `monitor/milestones_tests.blood` "a goal or title goes to the side that didn't change it, and nothing is written over a goal changed in Linear" |
| `clawban-domain/src/mission/tests/linear.rs` `a_remote_rename_is_pulled` | `missions/seats_tests.blood` "a change in Linear is taken over, unless the mission changed too" |
| `clawban-domain/src/mission/tests/linear.rs` `when_both_changed_the_mission_wins_field_by_field` | `missions/seats_tests.blood` "a change in Linear is taken over, unless the mission changed too" |
| `clawban-domain/src/mission/tests/linear.rs` `a_milestone_deleted_in_linear_turns_sync_off` | `missions/seats_tests.blood` "a change in Linear is taken over, unless the mission changed too" |
| `clawban-domain/src/mission/tests/linear.rs` `a_card_joining_or_leaving_a_mission_moves_its_issue` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `an_edited_card_that_left_a_synced_mission_clears_the_milestone` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `a_card_follows_its_issue_between_milestones` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `a_move_to_an_unmirrored_milestone_wins_even_when_none_was_known` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `a_mission_that_doesnt_sync_ignores_milestones` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `a_milestone_in_another_project_is_not_the_missions` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync" |
| `clawban-domain/src/mission/tests/linear.rs` `old_missions_decode_with_sync_off` | `missions/saved_tests.blood` "a mission from before a field was there still loads", `missions/saved_tests.blood` "a mission with everything in it survives a save" |

## `clawban-domain/src/mission/tests/parity.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/parity.rs` `every_label_is_swifts` | not covered: it holds the Rust app's words against the Swift app's, which is gone. The words here are Rust's, and the cases look for their parts |
| `clawban-domain/src/mission/tests/parity.rs` `every_word_of_ours_is_swifts` | not covered: it holds the Rust app's words against the Swift app's, which is gone. The words here are Rust's, and the cases look for their parts |
| `clawban-domain/src/mission/tests/parity.rs` `no_word_of_swifts_is_missing` | not covered: it holds the Rust app's words against the Swift app's, which is gone. The words here are Rust's, and the cases look for their parts |

## `clawban-engine/src/command/tests/missions.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_is_proposed_once` | `missions/rules_tests.blood` "a mission is proposed once, and only so many at a time" |
| `clawban-engine/src/command/tests/missions.rs` `approving_a_plan_makes_its_cards_and_leaves_the_rest_as_errands` | `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage", `missions/build_tests.blood` "a plan that is blocked or not reviewed yet isn't approved" |
| `clawban-engine/src/command/tests/missions.rs` `how_many_stages_run_at_once_comes_from_the_settings` | `missions/build_tests.blood` "the user chooses how many stages run at once", `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-engine/src/command/tests/missions.rs` `a_stage_starts_only_while_there_is_room` | `missions/build_tests.blood` "stages run side by side only with a place, a worktree and files of their own" |
| `clawban-engine/src/command/tests/missions.rs` `what_was_seen_outside_counts` | `missions/build_tests.blood` "stages run side by side only with a place, a worktree and files of their own" |
| `clawban-engine/src/command/tests/missions.rs` `the_live_mission_and_its_milestone_are_set` | `missions/rules_tests.blood` "opening a mission's chat makes it the live one", `missions/seats_tests.blood` "a change in Linear is taken over, unless the mission changed too" |
| `clawban-engine/src/command/tests/missions.rs` `opening_a_missions_chat_makes_it_live_and_tells_who_has_it` | `missions/rules_tests.blood` "opening a mission's chat makes it the live one" |
| `clawban-engine/src/command/tests/missions.rs` `picking_the_board_chat_clears_the_filter` | `missions/rules_tests.blood` "opening a mission's chat makes it the live one" and `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it" |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_without_a_coordinator_wants_a_mate` | `missions/rules_tests.blood` "the user starts planning, and the mission gets a mate" |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_is_cancelled_in_every_open_phase_past_proposed` | `missions/checks_tests.blood` "a mission is cancelled in any phase after the proposal, and nothing waits on the user then" |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_that_ended_is_not_cancelled` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on", `missions/checks_tests.blood` "a mission is cancelled in any phase after the proposal, and nothing waits on the user then" |
| `clawban-engine/src/command/tests/missions.rs` `cancelling_releases_the_cards_and_clears_what_waits_on_the_user` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on", `missions/checks_tests.blood` "a mission is cancelled in any phase after the proposal, and nothing waits on the user then" |
| `clawban-engine/src/command/tests/missions.rs` `deleting_the_unstarted_cards_keeps_every_started_one` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on" |
| `clawban-engine/src/command/tests/missions.rs` `cancelling_clears_the_filter_that_shows_the_mission` | `screens/missions/missions_tests.blood` "a mission is cancelled from its menu, after it said what that touches" |
| `clawban-engine/src/command/tests/missions.rs` `a_deleted_stage_card_does_not_hold_up_a_change_of_its_brief` | `missions/amendments_tests.blood` "a stage whose card the user deleted holds nothing up" |
| `clawban-engine/src/command/tests/missions.rs` `a_caller_hears_its_own_step_in_the_answer_and_another_mate_as_an_errand` | `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-engine/src/command/tests/missions.rs` `a_stage_has_its_pull_request_and_says_when_its_proof_is_old` | `missions/page_tests.blood` "a mission's page says where each stage stands", `missions/proof_tests.blood` "proof stays with the commit it was seen on, and goes stale when that moves" |

## `clawban-engine/src/crew/tests.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/crew/tests.rs` `every_prompt_is_filled_in_completely` | `rules/captain_tests.blood` "each seat is told its own part", `rules/captain_tests.blood` "a Rex board has its own words, and other seats none" |
| `clawban-engine/src/crew/tests.rs` `each_role_knows_its_part_of_the_inbox` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `whoever_runs_the_agents_knows_of_subtasks` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `a_captain_knows_how_missions_run` | `rules/captain_tests.blood` "each seat is told its own part", `rules/captain_tests.blood` "every tool the prompts name is on the list" |
| `clawban-engine/src/crew/tests.rs` `whoever_talks_to_the_user_keeps_it_to_two_sentences` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `version_10_tells_every_role_about_descriptions_and_favorites` | `crew/upkeep_tests.blood` "one version below, a coordinator hears all of its instructions, and at the version or above nothing", `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `each_role_is_told_what_it_is` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `captains_ask_with_a_picker_and_the_minion_never_does` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `captains_brief_the_user_before_a_question` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `captains_put_an_agents_question_to_the_user_and_the_minion_leaves_it_to_them` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `whoever_talks_to_the_user_draws_long_answers` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `both_know_who_an_agents_answer_goes_to` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `only_who_gets_the_boards_events_is_told_of_them` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `a_captain_asks_when_unsure` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `a_captain_doesnt_open_with_a_question` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `a_captain_speaks_through_its_canvases_and_tidies_them` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `linked_canvases_are_named` | `rules/captain_tests.blood` "the captain hears what the board is linked to, how many stages run at once and what the user wants" |
| `clawban-engine/src/crew/tests.rs` `a_linear_board_is_told_what_syncs_and_which_labels_it_gets` | `rules/captain_tests.blood` "the captain hears what the board is linked to, how many stages run at once and what the user wants" |
| `clawban-engine/src/crew/tests.rs` `the_chosen_number_of_stages_at_once_is_said_everywhere` | `prompts/sections_tests.blood` "the chosen number of stages at once is said everywhere" |
| `clawban-engine/src/crew/tests.rs` `the_users_instructions_come_last` | `prompts/sections_tests.blood` "the user's instructions come last, every board's first" |
| `clawban-engine/src/crew/tests.rs` `a_new_captain_takes_the_seat_and_knows_the_instructions` | `engine/seats_tests.blood` "the one before goes only once the new one has the seat, and a thread that left no handoff stays to be read" |
| `clawban-engine/src/crew/tests.rs` `a_board_without_a_project_gets_no_captain` | `crew/seats_tests.blood` "no coordinator starts without a place, in the other app, or for a mission that is over" |
| `clawban-engine/src/crew/tests.rs` `a_dry_run_seats_nobody` | `engine/seats_tests.blood` "a start that fails leaves whoever sits there, and the mission hears of it when nobody does" |
| `clawban-engine/src/crew/tests.rs` `the_minion_starts_first_so_the_captain_knows_of_it` | `engine/seats_tests.blood` "whoever asks for a start itself gets it at once after a failure, but no second one beside the first" |
| `clawban-engine/src/crew/tests.rs` `a_minion_that_cant_start_doesnt_keep_the_captain_from_it` | `engine/seats_tests.blood` "a minion that can't start doesn't keep the captain from it" |
| `clawban-engine/src/crew/tests.rs` `a_captain_that_runs_is_told_of_its_new_minion` | `rules/crew_tests.blood` "a captain that runs is told of the board's first minion, and of no other" |
| `clawban-engine/src/crew/tests.rs` `a_rex_captain_is_let_go_of_only_once_its_successor_runs` | `engine/seats_tests.blood` "the one before goes only once the new one has the seat, and a thread that left no handoff stays to be read" |
| `clawban-engine/src/crew/tests.rs` `a_captain_can_start_in_another_cli_than_the_boards` | `crew/seats_tests.blood` "in Rex a coordinator gets a pane for its seat, in the command line for it" |
| `clawban-engine/src/crew/tests.rs` `an_emptied_seat_lets_go_of_its_rex_pane_and_leaves_a_t3_thread` | `engine/seats_tests.blood` "a pane whose captain is taken off the board goes on without Clawban, and its token ends" |
| `clawban-engine/src/crew/tests.rs` `a_mission_handed_over_is_announced` | `missions/seats_tests.blood` "a mission that was under way is handed to its mate, and the captain hears so" |
| `clawban-engine/src/crew/tests.rs` `each_coordinator_gets_the_model_the_board_has_for_it` | `crew/seats_tests.blood` "a coordinator starts in the project's folder, under its mark and with the model for its seat" |
| `clawban-engine/src/crew/tests.rs` `a_board_keeps_the_minion_it_has` | `engine/seats_tests.blood` "whoever asks for a start itself gets it at once after a failure, but no second one beside the first" |
| `clawban-engine/src/crew/tests.rs` `a_minion_stays_when_the_captain_cant_start` | `engine/seats_tests.blood` "a start that fails leaves whoever sits there, and the mission hears of it when nobody does" |
| `clawban-engine/src/crew/tests.rs` `a_mission_mate_is_told_of_its_own_mission_and_no_other` | `missions/mate_tests.blood` "a mission mate is told of its own mission and no other" |
| `clawban-engine/src/crew/tests.rs` `a_mate_that_takes_over_is_told_where_the_mission_stands` | `missions/mate_tests.blood` "a mate that takes over is told where the mission stands" |
| `clawban-engine/src/crew/tests.rs` `a_mission_that_is_gone_gets_no_mate` | `crew/seats_tests.blood` "no coordinator starts without a place, in the other app, or for a mission that is over" |

## `clawban-engine/src/crew/errands/tests.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/crew/errands/tests.rs` `planning_starts_the_missions_mate_and_tells_it_and_the_captain` | `missions/rules_tests.blood` "the user starts planning, and the mission gets a mate", `missions/seats_tests.blood` "a new mission's mate is told, and so is the captain" |
| `clawban-engine/src/crew/errands/tests.rs` `a_captain_keeps_a_mission_whose_mate_cant_start` | `engine/seats_tests.blood` "a start that fails leaves whoever sits there, and the mission hears of it when nobody does" |
| `clawban-engine/src/crew/errands/tests.rs` `a_captain_keeps_a_mission_whose_mates_start_panics` | not covered: Blood can't catch a trap and go on: the whole engine starts again |
| `clawban-engine/src/crew/errands/tests.rs` `opening_a_tab_hands_an_older_mission_over_once` | `missions/seats_tests.blood` "a mission that was under way is handed to its mate, and the captain hears so", `engine/seats_tests.blood` "two starts for one seat close together give one agent, and a failed one is made again after five minutes and not before" |
| `clawban-engine/src/crew/errands/tests.rs` `a_failed_handover_is_told_once_and_tried_again_after_a_while` | `engine/seats_tests.blood` "two starts for one seat close together give one agent, and a failed one is made again after five minutes and not before" |
| `clawban-engine/src/crew/errands/tests.rs` `how_starting_a_mate_went_goes_with_its_mission` | `engine/seats_tests.blood` "how a start went and what a dry run held back is remembered until the board and its missions go" |
| `clawban-engine/src/crew/errands/tests.rs` `that_a_missing_mate_was_told_goes_with_its_mission` | `engine/seats_tests.blood` "how a start went and what a dry run held back is remembered until the board and its missions go" |
| `clawban-engine/src/crew/errands/tests.rs` `a_message_a_dry_run_holds_goes_with_its_mission` | `engine/seats_tests.blood` "how a start went and what a dry run held back is remembered until the board and its missions go" |
| `clawban-engine/src/crew/errands/tests.rs` `a_mate_that_comes_too_late_for_its_mission_is_let_go` | `engine/starting_tests.blood` "a mission's mate that isn't seated is stopped and loses its token, also when the mission is over by then" |
| `clawban-engine/src/crew/errands/tests.rs` `build_notes_go_to_the_missions_mate_and_are_repeated_until_they_got_through` | `engine/missions_tests.blood` "what a mission is owed goes once, also over a restart, and counts as told only once it arrived", `missions/checks_tests.blood` "the checks are asked for once every stage has merged, until that got through" |
| `clawban-engine/src/crew/errands/tests.rs` `a_minion_runs_the_checks_where_there_is_one_and_the_captain_without_a_mate` | `missions/checks_tests.blood` "what a mission has to say goes to its own mate while it has one", `missions/checks_tests.blood` "the checks are asked for once every stage has merged, until that got through" |
| `clawban-engine/src/crew/errands/tests.rs` `a_finished_boards_missions_are_not_polled` | `monitor/clock_tests.blood` "missions under way are looked at first of all, when their board has news, and every five minutes" |
| `clawban-engine/src/crew/errands/tests.rs` `a_message_for_a_mate_that_cant_be_told_goes_to_the_captain` | `engine/notes_tests.blood` "a message for a mission's mate who can't be told goes to the captain, and what the mission is owed doesn't" |
| `clawban-engine/src/crew/errands/tests.rs` `what_nobody_can_take_now_waits_in_the_outbox` | `engine/outbox_tests.blood` "messages for one seat go in their order, and those that wait go together" |
| `clawban-engine/src/crew/errands/tests.rs` `a_board_without_anybody_to_tell_says_so` | `engine/outbox_tests.blood` "a message goes to whoever has the seat then, and is given up when nobody has it" |
| `clawban-engine/src/crew/errands/tests.rs` `a_request_for_a_review_is_repeated_while_the_plan_waits_for_one` | `engine/notes_tests.blood` "a review is asked for only while the plan waits for that one" |
| `clawban-engine/src/crew/errands/tests.rs` `a_message_that_panics_is_due_again_and_the_next_one_goes_out` | not covered: Blood can't catch a trap and go on: the whole engine starts again |
| `clawban-engine/src/crew/errands/tests.rs` `an_agent_whose_start_panics_is_said_to_have_failed` | not covered: Blood can't catch a trap and go on: the whole engine starts again |
| `clawban-engine/src/crew/errands/tests.rs` `the_user_hears_of_a_question_with_a_way_to_the_mission` | `missions/page_tests.blood` "the user hears of a question once, with the mission that it opens" |
| `clawban-engine/src/crew/errands/tests.rs` `taking_a_card_from_its_coordinators_takes_back_what_waits_about_it` | `engine/outbox_tests.blood` "a card that goes hands-off takes back only its own lines, and not what is just being sent" |
| `clawban-engine/src/crew/errands/tests.rs` `an_agent_that_cant_start_is_reported` | `engine/agents_tests.blood` "an agent that can't start leaves the card as it was, and says so in the inbox" |
| `clawban-engine/src/crew/errands/tests.rs` `quitting_leaves_what_nobody_was_told_in_the_outbox` | `engine/outbox_tests.blood` "an engine that ends before, during or after a send loses no message and sends none twice" |
| `clawban-engine/src/crew/errands/tests.rs` `a_dry_run_writes_each_act_down_once_and_changes_nothing` | `engine/notes_tests.blood` "in a dry run what is owed is held back once, until there is something new in it" |
| `clawban-engine/src/crew/errands/tests.rs` `a_finished_missions_mate_goes_after_a_while_once_it_has_its_mail` | `crew/upkeep_tests.blood` "the mate of a finished mission goes after ten minutes, once it is done, and no other" |
| `clawban-engine/src/crew/errands/tests.rs` `an_open_missions_mate_stays` | `crew/upkeep_tests.blood` "the mate of a finished mission goes after ten minutes, once it is done, and no other" |
| `clawban-engine/src/crew/errands/tests.rs` `a_dry_run_lets_a_mate_go_on_paper_once` | `crew/upkeep_tests.blood` "the mate of a finished mission goes after ten minutes, once it is done, and no other" |

## `clawban-engine/src/crew/upkeep/tests.rs`

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/crew/upkeep/tests.rs` `instruction_updates_go_to_the_shown_board_and_others_wait_their_turn` | `crew/upkeep_tests.blood` "the coordinators of the board that the user opens get a new session once, then hear what changed" |
| `clawban-engine/src/crew/upkeep/tests.rs` `old_sessions_restart_once_per_build_before_the_message` | `crew/upkeep_tests.blood` "the coordinators of the board that the user opens get a new session once, then hear what changed" |
| `clawban-engine/src/crew/upkeep/tests.rs` `without_leave_no_session_is_restarted_and_nothing_is_sent` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_lost_connection_is_told_by_the_words_of_the_real_errors` | `crew/restarts_tests.blood` "lost tools are told by the words of the real errors, and not by other servers' or by talk" |
| `clawban-engine/src/crew/upkeep/tests.rs` `other_servers_and_ordinary_talk_are_no_lost_connection` | `crew/restarts_tests.blood` "lost tools are told by the words of the real errors, and not by other servers' or by talk" |
| `clawban-engine/src/crew/upkeep/tests.rs` `only_what_came_after_the_last_restart_counts` | `crew/restarts_tests.blood` "only what a tool, a notice or the agent said after the last restart counts" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_session_that_lost_its_tools_is_restarted_and_told_with_a_rest_between` | `crew/upkeep_tests.blood` "a session that lost its tools is started anew and told, but not in the middle of something" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_session_in_the_middle_of_a_turn_isnt_cut_off` | `crew/upkeep_tests.blood` "a session that lost its tools is started anew and told, but not in the middle of something" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_failure_from_before_the_board_was_shown_is_stale` | `crew/restarts_tests.blood` "only what a tool, a notice or the agent said after the last restart counts" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_session_that_keeps_losing_its_tools_is_restarted_three_times_a_day` | `crew/upkeep_tests.blood` "a session that lost its tools is started anew and told, but not in the middle of something" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_file_of_restarts_that_cant_be_read_is_left_alone_and_nothing_restarts` | `crew/upkeep_tests.blood` "a session that lost its tools is started anew and told, but not in the middle of something" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_file_of_restarts_that_breaks_meanwhile_isnt_replaced` | `engine/main/restarts_tests.blood` "from what can't be read nothing is known, and it stays as it is until somebody mends it" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_dry_run_changes_nobody_and_writes_each_thing_down_once` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again", `crew/upkeep_tests.blood` "the mate of a finished mission goes after ten minutes, once it is done, and no other" |
| `clawban-engine/src/crew/upkeep/tests.rs` `what_was_tried_with_a_coordinator_goes_with_its_board` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again" |
| `clawban-engine/src/crew/upkeep/tests.rs` `an_old_captain_is_told_what_changed_once` | `crew/upkeep_tests.blood` "the coordinators of the board that the user opens get a new session once, then hear what changed" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_captain_that_knows_everything_is_told_nothing` | `crew/upkeep_tests.blood` "one version below, a coordinator hears all of its instructions, and at the version or above nothing" |
| `clawban-engine/src/crew/upkeep/tests.rs` `the_minion_and_the_captain_are_each_told_what_is_for_them` | `crew/upkeep_tests.blood` "the coordinators of the board that the user opens get a new session once, then hear what changed" |
| `clawban-engine/src/crew/upkeep/tests.rs` `an_update_that_couldnt_be_sent_is_sent_later` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_completed_board_is_told_once_it_is_reopened` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again" |
| `clawban-engine/src/crew/upkeep/tests.rs` `only_the_mates_of_open_missions_hear_of_new_instructions` | `crew/upkeep_tests.blood` "a mission's own mate hears of new instructions, and coordinators in Rex are only looked at and measured" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_captains_thread_gets_its_mark_and_isnt_fought_over` | `crew/upkeep_tests.blood` "a captain's thread gets its mark and keeps its name, and nobody fights over it" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_marked_or_unknown_title_stays_and_so_does_any_without_leave` | `crew/upkeep_tests.blood` "a captain's thread gets its mark and keeps its name, and nobody fights over it" |
| `clawban-engine/src/crew/upkeep/tests.rs` `coordinators_in_rex_are_left_to_rex` | `crew/upkeep_tests.blood` "a mission's own mate hears of new instructions, and coordinators in Rex are only looked at and measured" |
| `s5/crew` `durable_board_suppresses_competing_legacy_auto_pull` | `crew/upkeep_tests.blood` "auto-pull To Do suppresses competing Legacy scheduling on Durable boards while Legacy and Shadow boards still wake" |
