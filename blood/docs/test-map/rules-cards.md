# Cards

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/card/place.rs` `a_card_is_put_above_below_and_between_the_others` | `rules/moves_tests.blood` "a drop goes where it was dropped, and anyone else's move to the top" |
| `clawban-domain/src/card/place.rs` `entering_a_column_is_noted_and_told` | `rules/moves_tests.blood` "a move says who made it, and none is noted when the card stays" |
| `clawban-domain/src/card/place.rs` `a_card_that_syncs_or_is_going_stays_on_its_board` | `rules/cards_tests.blood` "a refused card command says why and changes nothing", `rules/moves_tests.blood` "a card goes to the same kind of column on another board, else To Do, else the first" |
| `clawban-domain/src/card/session.rs` `quick_task_title` | `rules/threads_tests.blood` "a quick task is a card named after its first line, and its agent starts". A line with only emoji or signs outside ASCII counts as words: intended |
| `clawban-domain/src/card/session.rs` `quick_task_default_project` | later: step 8: `screens.search`: the project a quick task starts with |
| `clawban-domain/src/card/session.rs` `effective_project_prefers_card` | later: step 6: `rules`: starting an agent |
| `clawban-domain/src/card/session.rs` `a_session_goes_in_progress_else_to_do_else_first` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" and `rules/threads_tests.blood` "a quick task is a card named after its first line, and its agent starts". Without either it is Backlog, else the first on show, as for any new card: intended |
| `clawban-domain/src/card/session.rs` `an_agent_gets_a_worktree_unless_the_workspace_says_not_to` | later: step 6: `rules`: starting an agent |
| `clawban-domain/src/card/session.rs` `rex_ids_and_paths_are_checked` | `rules/threads_tests.blood` "a pane of the user's gets a card of its own, once, and always hands-off" |
| `clawban-domain/src/card/tests.rs` `prefix_any_board_name` | later: step 6: `monitor`: names and labels of threads |
| `clawban-domain/src/card/tests.rs` `prefix_is_idempotent_and_replaces_other_marks` | later: step 6: `monitor`: names and labels of threads |
| `clawban-domain/src/card/tests.rs` `strip_unprefixed_is_no_op` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" |
| `clawban-domain/src/card/tests.rs` `strip_drops_markdown_heading` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" |
| `clawban-domain/src/card/tests.rs` `old_card_agent_json_decodes` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-domain/src/card/tests.rs` `followed_title_ignores_mark` | later: step 6: `monitor`: names and labels of threads |
| `clawban-domain/src/card/tests.rs` `captain_titles_replace_older_marks` | later: step 6: `monitor`: names and labels of threads |
| `clawban-domain/src/card/tests.rs` `failure_classifier_detects_environmental_and_loop_kinds` | `rules/noticed_tests.blood` "what a failure is about is read from its words, and another time or commit is the same failure" |
| `clawban-domain/src/card/tests.rs` `signature_normalization_collapses_volatile_tokens` | `rules/noticed_tests.blood` "what a failure is about is read from its words, and another time or commit is the same failure" |
| `clawban-domain/src/card/tests.rs` `nudger_suppressed_while_loop_paused` | later: step 6: `monitor`: the loop guard |
| `clawban-domain/src/card/tests.rs` `backward_compatible_card_agent_decoding_without_loop_state` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-domain/src/card/tests.rs` `three_distinct_failures_trip_the_breaker_once` | `rules/noticed_tests.blood` "three failures pause a card and tell the user once" |
| `clawban-domain/src/card/tests.rs` `needs_you_matches_the_boards_own_rule` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state". There is one rule: the board, the Bridge and the counts all read it |
| `clawban-domain/src/card/tests.rs` `needs_you_says_what_the_agent_asked` | `rules/pages_tests.blood` "a card says what its agent does, or what is asked about it" |
| `clawban-domain/src/card/tests.rs` `details_line` | later: step 8: the panel of a card |
| `clawban-domain/src/card/tests.rs` `unread_finish_rules` | `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish" |
| `clawban-domain/src/card/tests.rs` `old_store_files_decode` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-domain/src/card/tests.rs` `debounce` | later: step 6: `monitor`: names and labels of threads |
| `clawban-domain/src/card/tests.rs` `agent_targets` | later: step 6: `monitor`: names and labels of threads |
| `clawban-domain/src/card/tests.rs` `pr_targets_skip_finished_and_duplicates` | later: step 6: `monitor`: which pull requests are read |
| `clawban-domain/src/card/tests.rs` `chunks_cap` | later: step 6: `monitor`: which pull requests are read |
| `clawban-domain/src/card/tests.rs` `hands_off_cards_allow_no_automation` | later: step 6: `monitor`: what it does by itself to a card. What agents may do is in `rules/guard_tests.blood` "agents leave a card alone that the user handles, whatever they would do to it" |
| `clawban-domain/src/card/tests.rs` `a_full_card_round_trips_through_json` | `data/files_tests.blood` "a file with unknown keys at every level comes back as it was" |
| `clawban-domain/src/card/tests.rs` `a_cards_labels_replace_the_boards_and_old_extras_add_to_them` | later: step 6: `monitor`: labelling pull requests |
| `clawban-domain/src/card/tests.rs` `a_cards_labels_decide_which_pull_requests_get_any` | later: step 6: `monitor`: labelling pull requests |
| `clawban-domain/src/card/tests.rs` `picked_labels_are_the_cards_own_only_when_they_differ` | later: step 8: the panel of a card, where its labels are picked |
| `clawban-domain/src/card/tests.rs` `a_missing_label_says_when_only_the_card_asked_for_it` | later: step 6: `monitor`: labelling pull requests |
| `clawban-domain/src/card/tests.rs` `a_dismissed_turn_is_not_the_users_and_is_saved` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/card/tests.rs` `the_display_state_shows_background_work` | `rules/pages_tests.blood` "a card says what its agent does, or what is asked about it" |
| `clawban-domain/src/card/tests.rs` `an_agent_watching_its_pr_works_and_does_not_wait_on_the_user` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/card/tests.rs` `an_agent_with_an_open_request_waits_on_the_user` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/card/tests.rs` `waiting_in_rex_still_awaits_the_user` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/card/tests.rs` `an_agent_saved_before_background_work_and_request_kinds_decodes` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it", `rules/pages_tests.blood` "a card says what its agent does, or what is asked about it" |
| `clawban-domain/src/card/tests.rs` `a_board_and_a_card_from_before_captains_decode` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-domain/src/card/threads.rs` `remember_keeps_order_dedupes_and_drops_current` | `rules/threads_tests.blood` "another thread on a card leaves it where it is and remembers the old one" |
| `clawban-domain/src/card/threads.rs` `candidates_same_title_or_past_running_first_never_others` | later: step 8: the session sheets come with the import screen |
| `clawban-domain/src/card/threads.rs` `key_and_thread_reference` | later: step 8: the session sheets come with the import screen |
| `clawban-domain/src/card/threads.rs` `rows_hide_captains_and_sub_threads_and_mark_threads_on_cards` | later: step 8: the session sheets come with the import screen |
| `clawban-domain/src/card/threads.rs` `column_follows_thread_state` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" |
| `clawban-domain/src/card/threads.rs` `the_agent_and_the_notes_of_a_card_come_from_its_thread` | `rules/threads_tests.blood` "a thread's card has its link, its agent and its project" |
| `clawban-domain/src/card/threads.rs` `a_card_named_after_a_thread_carries_no_mark` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" |
| `clawban-domain/src/subtask/tests.rs` `old_card_json_without_parent_fields_decodes` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-domain/src/subtask/tests.rs` `relations_resolve_by_card_id_and_by_identifier` | `rules/pages_tests.blood` "a card is part of the one it names, by id or by its issue, and never of itself or of one elsewhere" |
| `clawban-domain/src/subtask/tests.rs` `parent_not_on_board_keeps_its_identifier` | `rules/pages_tests.blood` "a card is part of the one it names, by id or by its issue, and never of itself or of one elsewhere". The issue's name is on the card's own page, in `CardPage.card` |
| `clawban-domain/src/subtask/tests.rs` `card_is_never_its_own_parent` | `rules/pages_tests.blood` "a card is part of the one it names, by id or by its issue, and never of itself or of one elsewhere" |
| `clawban-domain/src/subtask/tests.rs` `rollup_counts_and_canceled_are_excluded` | `rules/pages_tests.blood` "what was given up is still a part, and counts for nothing". The words are the panel's |
| `clawban-domain/src/subtask/tests.rs` `rollup_complete_when_all_non_canceled_are_done` | `rules/pages_tests.blood` "what was given up is still a part, and counts for nothing". The words are the panel's |
| `clawban-domain/src/subtask/tests.rs` `loops_are_found` | `rules/cards_tests.blood` "a card's parent is a card on its board or an issue, never itself" |
| `clawban-domain/src/subtask/tests.rs` `mate_update_v3_carries_subtasks_guidance` | later: step 6: `monitor`: what coordinators are told anew |
| `clawban-engine/src/command/tests/cards.rs` `a_card_is_added_at_the_bottom_and_told_about` | `rules/cards_tests.blood` "cards are added at the bottom, in the usual column when none is named" |
| `clawban-engine/src/command/tests/cards.rs` `a_card_needs_a_title_a_board_and_one_of_its_columns` | `rules/cards_tests.blood` "a refused card command says why and changes nothing" |
| `clawban-engine/src/command/tests/cards.rs` `renaming_cleans_the_title_ignores_no_ops_and_syncs` | `rules/cards_tests.blood` "a refused card command says why and changes nothing", `rules/cards_tests.blood` "only what syncs is waiting for Linear, and only for what Linear has" |
| `clawban-engine/src/command/tests/cards.rs` `a_local_only_card_is_never_dirty_and_never_asks_for_a_push` | `rules/cards_tests.blood` "only what syncs is waiting for Linear, and only for what Linear has", `rules/cards_tests.blood` "a deleted card is gone at once, unless Linear has to hear of it" |
| `clawban-engine/src/command/tests/cards.rs` `local_only_means_nothing_on_a_personal_board` | `rules/cards_tests.blood` "cards are added at the bottom, in the usual column when none is named" |
| `clawban-engine/src/command/tests/cards.rs` `making_a_ticket_goes_one_way` | `rules/cards_tests.blood` "only what syncs is waiting for Linear, and only for what Linear has", `rules/cards_tests.blood` "a refused card command says why and changes nothing" |
| `clawban-engine/src/command/tests/cards.rs` `each_field_can_be_edited_and_only_what_linear_has_is_pushed` | `rules/cards_tests.blood` "only what syncs is waiting for Linear, and only for what Linear has", `rules/cards_tests.blood` "a refused card command says why and changes nothing" |
| `clawban-engine/src/command/tests/cards.rs` `notes_from_a_tool_are_never_a_command_to_the_agent` | `rules/cards_tests.blood` "notes from a tool are no command to the agent" |
| `clawban-engine/src/command/tests/cards.rs` `pr_labels_of_a_card_replace_the_boards_and_drop_the_old_extras` | `rules/cards_tests.blood` "a card's own pull request labels replace the board's, and an edit keeps keys it doesn't know" |
| `clawban-engine/src/command/tests/cards.rs` `deleting_a_synced_card_waits_for_linear_and_due_today_remembers_it` | `rules/cards_tests.blood` "a deleted card is gone at once, unless Linear has to hear of it", `rules/issues_tests.blood` "an issue that can't be a card says why and changes nothing" |
| `clawban-engine/src/command/tests/cards.rs` `an_issue_is_imported_once` | `rules/issues_tests.blood` "an issue becomes a card that syncs on its team's board and refers to it elsewhere", `rules/issues_tests.blood` "an issue that can't be a card says why and changes nothing" |
| `clawban-engine/src/command/tests/cards.rs` `a_card_is_linked_to_an_issue_that_no_other_card_has` | `rules/issues_tests.blood` "a card goes to a Linear board and is linked there in one step", `rules/issues_tests.blood` "a linked card says what its issue says on a Linear board, and keeps its own words elsewhere", `rules/issues_tests.blood` "an issue that can't be a card says why and changes nothing" |
| `clawban-engine/src/command/tests/cards.rs` `taking_a_card_from_the_coordinators_drops_its_watches` | `rules/cards_tests.blood` "taking a card from the coordinators drops what they watch for it" |
| `clawban-engine/src/command/tests/cards.rs` `replacing_the_agent_remembers_the_old_thread` | `rules/threads_tests.blood` "another thread on a card leaves it where it is and remembers the old one" |
| `clawban-engine/src/command/tests/cards.rs` `a_labelled_pr_is_noted_once_and_a_turn_can_be_dismissed` | later: step 6: `monitor`: labelling pull requests. The turn is in `rules/cards_tests.blood` "a turn is dismissed and taken back, and a finish is read" |
| `clawban-engine/src/command/tests/cards.rs` `an_unread_finish_is_listed_until_it_is_read` | `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish", `rules/cards_tests.blood` "a turn is dismissed and taken back, and a finish is read" |
| `clawban-engine/src/command/tests/cards.rs` `clear_all_reads_every_recent_finish` | `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish" |
| `clawban-engine/src/command/tests/cards.rs` `a_visit_in_t3_reads_the_finish` | later: step 6: `monitor`: what it saw of an agent, and when the user looked |
| `clawban-engine/src/command/tests/cards.rs` `visits_reach_every_card_are_told_and_are_saved` | later: step 6: `monitor`: what it saw of an agent, and when the user looked |
| `clawban-engine/src/command/tests/cards.rs` `a_local_cards_parent_is_a_card_on_its_board_or_an_issue` | `rules/cards_tests.blood` "a card's parent is a card on its board or an issue, never itself", `rules/cards_tests.blood` "a refused card command says why and changes nothing" |
| `clawban-engine/src/command/tests/moves.rs` `a_move_goes_to_the_top_and_a_drop_where_it_was_dropped` | `rules/moves_tests.blood` "a drop goes where it was dropped, and anyone else's move to the top" |
| `clawban-engine/src/command/tests/moves.rs` `a_move_says_who_and_leaves_a_line_for_the_log` | later: step 6: `engine` writes moves.log and names the exact caller there. What the card shows is tested in `rules/moves_tests.blood`: "an agent" or "the captain" without a name, as intended |
| `clawban-engine/src/command/tests/moves.rs` `taking_a_card_out_of_done_by_hand_stops_auto_move` | `rules/moves_tests.blood` "taking a card with an agent out of Done by hand stops it from moving by itself" |
| `clawban-engine/src/command/tests/moves.rs` `moves_that_do_not_leave_done_keep_auto_move` | `rules/moves_tests.blood` "taking a card with an agent out of Done by hand stops it from moving by itself" |
| `clawban-engine/src/command/tests/moves.rs` `auto_move_turned_back_on_follows_linear` | `rules/moves_tests.blood` "auto-move turned back on follows Linear, and a move by hand unpins the card" |
| `clawban-engine/src/command/tests/moves.rs` `a_referenced_issue_follows_its_card_on_a_personal_board` | `rules/issues_tests.blood` "an issue a card refers to follows it to any other column, and nothing else sends anything" |
| `clawban-engine/src/command/tests/moves.rs` `a_moved_card_leaves_its_mission_and_forgets_the_old_milestone` | `rules/moves_tests.blood` "a card goes to the same kind of column on another board, else To Do, else the first", `rules/moves_tests.blood` "a card's issue goes with it to a Linear board, and stays a reference elsewhere" |
| `clawban-engine/src/command/tests/moves.rs` `a_synced_card_keeps_its_issue_and_role_on_another_linear_board` | `rules/moves_tests.blood` "a card's issue goes with it to a Linear board, and stays a reference elsewhere" |
| `clawban-engine/src/command/tests/moves.rs` `moving_to_another_team_without_a_project_clears_the_old_project` | `rules/moves_tests.blood` "a card's issue goes with it to a Linear board, and stays a reference elsewhere" |
| `clawban-engine/src/command/tests/moves.rs` `a_card_without_an_issue_gets_a_ticket_on_a_linear_board` | `rules/moves_tests.blood` "a card's issue goes with it to a Linear board, and stays a reference elsewhere" |
| `clawban-engine/src/command/tests/moves.rs` `a_referenced_issue_moves_with_its_card_to_a_linear_board` | `rules/moves_tests.blood` "a card's issue goes with it to a Linear board, and stays a reference elsewhere" |
| `clawban-engine/src/command/tests/moves.rs` `a_synced_card_on_a_personal_board_keeps_the_issue_as_a_reference` | `rules/moves_tests.blood` "a card's issue goes with it to a Linear board, and stays a reference elsewhere" |
| `clawban-engine/src/command/tests/moves.rs` `the_agent_and_pr_labels_stay_with_the_card` | `rules/moves_tests.blood` "the agent and its project stay with a card that changes boards" |
| `clawban-engine/src/command/tests/moves.rs` `an_issue_that_syncs_elsewhere_and_a_deleted_card_do_not_move` | `rules/cards_tests.blood` "a refused card command says why and changes nothing" |
| `clawban-engine/src/command/tests/sessions.rs` `a_quick_task_goes_in_progress_and_its_project_is_remembered` | `rules/threads_tests.blood` "a quick task is a card named after its first line, and its agent starts". The project is always the board's: `QuickTask` names no other |
| `clawban-engine/src/command/tests/sessions.rs` `a_quick_task_falls_back_to_the_to_do_column_and_takes_a_chosen_one` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" and `rules/threads_tests.blood` "a quick task is a card named after its first line, and its agent starts" |
| `clawban-engine/src/command/tests/sessions.rs` `a_quick_task_in_rex_remembers_the_repo` | `rules/threads_tests.blood` "a quick task is a card named after its first line, and its agent starts" |
| `clawban-engine/src/command/tests/sessions.rs` `a_sessions_ticket_follows_the_choice_and_then_the_board` | `rules/threads_tests.blood` "a session has an issue if that is asked for, else if the board says so" |
| `clawban-engine/src/command/tests/sessions.rs` `an_imported_thread_makes_a_card_that_follows_it` | `rules/threads_tests.blood` "a thread's card has its link, its agent and its project", `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" |
| `clawban-engine/src/command/tests/sessions.rs` `a_thread_that_someone_has_is_not_imported` | `rules/threads_tests.blood` "a thread that somebody has, or that nobody read, is not taken" |
| `clawban-engine/src/command/tests/sessions.rs` `a_thread_imported_on_a_linear_board_becomes_an_issue` | `rules/threads_tests.blood` "a session has an issue if that is asked for, else if the board says so" |
| `clawban-engine/src/command/tests/sessions.rs` `a_rex_pane_goes_on_a_board_of_its_own_once` | `rules/threads_tests.blood` "a pane of the user's gets a card of its own, once, and always hands-off". Whoever asks names the board: `AgentCommand.Import` has no room for "none", for which the Rust app makes "Rex Sessions". An open mission's mate has its pane, too, which the Rust app doesn't look at |
| `clawban-engine/src/command/tests/sessions.rs` `a_rex_pane_that_coordinates_a_board_is_no_card` | `rules/threads_tests.blood` "a pane of the user's gets a card of its own, once, and always hands-off" |
| `clawban-engine/src/command/tests/sessions.rs` `switching_threads_keeps_the_old_one_and_the_card_where_it_is` | `rules/threads_tests.blood` "another thread on a card leaves it where it is and remembers the old one", `rules/threads_tests.blood` "a thread that somebody has, or that nobody read, is not taken" |
| `clawban-integrations/src/linear/import_tests.rs` `parse_reference_reads_identifiers_and_addresses` | later: step 7: `mcp.tools` reads what an agent gives as an issue, and the import screen in step 8 what the user pastes |
| `clawban-integrations/src/linear/import_tests.rs` `local_board_mapping` | `rules/issues_tests.blood` "an issue becomes a card that syncs on its team's board and refers to it elsewhere" |
| `clawban-integrations/src/linear/import_tests.rs` `notes_keep_short_text_whole` | `rules/issues_tests.blood` "long notes are cut at a line or word and point to Linear" |
| `clawban-integrations/src/linear/import_tests.rs` `linear_board_mapping` | `rules/issues_tests.blood` "an issue becomes a card that syncs on its team's board and refers to it elsewhere" |
| `clawban-integrations/src/linear/import_tests.rs` `wrong_team_and_project_are_refused` | `rules/issues_tests.blood` "an issue that can't be a card says why and changes nothing" |
| `clawban-integrations/src/linear/import_tests.rs` `link_sets_issue_clears_local_only_and_stays_clean` | `rules/issues_tests.blood` "a linked card says what its issue says on a Linear board, and keeps its own words elsewhere" |
| `clawban-integrations/src/linear/import_tests.rs` `use_ticket_title` | `rules/issues_tests.blood` "a linked card says what its issue says on a Linear board, and keeps its own words elsewhere" |
| `clawban-integrations/src/linear/import_tests.rs` `keep_card_title` | `rules/issues_tests.blood` "a linked card says what its issue says on a Linear board, and keeps its own words elsewhere" |
| `clawban-integrations/src/linear/import_tests.rs` `a_card_that_cant_be_linked_says_why` | `rules/issues_tests.blood` "an issue that can't be a card says why and changes nothing" |
| `clawban-integrations/src/linear/import_tests.rs` `a_reference_on_a_personal_board_keeps_the_cards_details` | `rules/issues_tests.blood` "a linked card says what its issue says on a Linear board, and keeps its own words elsewhere" |
| `clawban-integrations/src/linear/import_tests.rs` `syncing_board_lookup` | later: step 6: `linear` |
| `clawban-integrations/src/linear/import_tests.rs` `search_hit_scope` | later: step 6: `linear` |
| `clawban-integrations/src/linear/import_tests.rs` `a_saved_card_without_an_import_still_decodes` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-integrations/src/linear/import_tests.rs` `an_imported_sub_issue_names_its_parent` | `rules/issues_tests.blood` "an issue becomes a card that syncs on its team's board and refers to it elsewhere" |
| `clawban-integrations/src/linear/due_today_tests.rs` `new_board_copies_linear_states_and_places_cards_by_state` | `rules/due_today_tests.blood` "today's board has the states as columns, and needs to know what is due" |
| `clawban-integrations/src/linear/due_today_tests.rs` `no_states_keeps_personal_columns` | `rules/due_today_tests.blood` "today's board is made once, the most urgent first, and then filled up" |
| `clawban-integrations/src/linear/due_today_tests.rs` `a_deleted_ticket_stays_off_top_ups_and_resync_brings_it_back` | `rules/due_today_tests.blood` "today's board is made once, the most urgent first, and then filled up" |
| `clawban-integrations/src/linear/due_today_tests.rs` `builds_a_board_most_urgent_first_then_tops_up_without_duplicates` | `rules/due_today_tests.blood` "today's board is made once, the most urgent first, and then filled up" |
| `clawban-integrations/src/linear/due_today_tests.rs` `nothing_due_makes_no_board` | `rules/due_today_tests.blood` "today's board has the states as columns, and needs to know what is due" |
| `clawban-integrations/src/linear/due_today_tests.rs` `a_captain_starts_only_for_a_new_board_with_instructions_and_a_project` | `rules/due_today_tests.blood` "a captain starts only for a new board with instructions and a place to work" |
| `clawban-integrations/src/linear/due_today_tests.rs` `no_instructions_means_no_captain` | `rules/due_today_tests.blood` "a captain starts only for a new board with instructions and a place to work" |
| `clawban-integrations/src/linear/due_today_tests.rs` `a_new_day_inherits_models_and_keeps_the_picked_ones` | `rules/due_today_tests.blood` "a board for another day takes what was asked for over the last such board" |
| `clawban-integrations/src/linear/due_today_tests.rs` `a_new_day_makes_a_new_board` | `rules/due_today_tests.blood` "a board for another day takes what was asked for over the last such board" |
| `clawban-integrations/src/linear/due_today_tests.rs` `a_due_day_board_can_be_named_and_given_another_day` | `rules/due_today_tests.blood` "a board for another day takes what was asked for over the last such board" |
| `clawban-integrations/src/linear/due_today_tests.rs` `a_new_day_board_is_named_for_its_day_with_the_calendar_emoji` | `rules/due_today_tests.blood` "today's board is made once, the most urgent first, and then filled up" |
