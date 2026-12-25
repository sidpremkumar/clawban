# Boards, columns and sections

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/board/canvas.rs` `ordering_puts_favorites_first_then_newest` | `rules/tidy_tests.blood` "a board's page has the favorites first, then the latest" |
| `clawban-domain/src/board/canvas.rs` `main_canvas_is_the_newest_favorite_else_the_newest` | `rules/tidy_tests.blood` "a board's page has the favorites first, then the latest" |
| `clawban-domain/src/board/canvas.rs` `mission_canvases_never_become_the_boards_canvas` | `rules/tidy_tests.blood` "a board's page has the favorites first, then the latest" |
| `clawban-domain/src/board/canvas_data.rs` `a_page_gets_the_columns_and_what_their_agents_do` | `screens/page/page_tests.blood` "a page gets the columns that show, and what the agents on their cards do" |
| `clawban-domain/src/board/canvas_data.rs` `a_hands_off_cards_agent_is_not_shown` | `screens/page/page_tests.blood` "a page gets the columns that show, and what the agents on their cards do" |
| `clawban-domain/src/board/card_refs.rs` `counts_match_next_bar_and_mission_definitions` | later: step 8: the bar over the board, with its counts and popovers |
| `clawban-domain/src/board/card_refs.rs` `groups_order_by_board_columns_and_sort_order` | later: step 8: the bar over the board, with its counts and popovers |
| `clawban-domain/src/board/card_refs.rs` `mission_scoping_filters_counts_and_cards` | later: step 8: the bar over the board, with its counts and popovers |
| `clawban-domain/src/board/card_refs.rs` `orphaned_column_cards_stay_visible_in_open_group` | later: step 8: the bar over the board, with its counts and popovers |
| `clawban-domain/src/board/card_refs.rs` `display_prs_put_open_first` | later: step 8: the bar over the board, with its counts and popovers |
| `clawban-domain/src/board/card_refs.rs` `copyable_reference_prefers_linear_then_pr_then_deep_link` | later: step 8: the bar over the board, with its counts and popovers |
| `clawban-domain/src/board/card_refs.rs` `status_line_and_summary_formatting` | later: step 8: the bar over the board, with its counts and popovers |
| `clawban-domain/src/board/icon.rs` `the_first_bytes_tell_the_kind` | `engine/pictures_tests.blood` "a picture that can't be used refuses the whole command, and nothing is written", `engine/pictures_tests.blood` "a picture is known by its first bytes" |
| `clawban-domain/src/board/link.rs` `a_captains_first_name_is_read_however_the_link_ends` | `mac/places_tests.blood` "each form of a link is read under both schemes, and other addresses are no links" |
| `clawban-domain/src/board/review.rs` `a_board_from_before_presets_fits_the_one_its_searches_mean` | not covered: nothing in the Rust app calls it outside its tests. A board without a kind stays one, and `BoardRow.review` says so |
| `clawban-domain/src/board/review.rs` `a_config_with_only_its_searches_reads_and_saves_small` | `data/files_tests.blood` "a file with unknown keys at every level comes back as it was". `acme/garden#7` as text is the search's to read |
| `clawban-domain/src/board/tests.rs` `finished_without_pr_is_your_turn` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `open_or_unknown_pr_is_not_your_turn` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `merged_pr_is_not_your_turn` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `only_closed_prs_is_your_turn` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `settled_is_not_your_turn` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `running_or_background_work_is_not_your_turn` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `failed_or_stopped_keep_their_states` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `done_or_canceled_column_is_not_your_turn` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `needs_input_takes_precedence` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `needs_you_count_lists_input_first` | `rules/pages_tests.blood` "the Bridge has what blocks before what is to be seen, the longest wait first, across boards", `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/board/tests.rs` `plan_settles_finished_agents_and_skips_live_ones` | `rules/boards_tests.blood` "completing a board settles the agents that are done, and leaves the others alone". The words of the question are the sidebar's |
| `clawban-domain/src/board/tests.rs` `old_board_json_without_flag_decodes` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-domain/src/board/tests.rs` `completed_board_gets_no_mate_notifications` | `rules/report_tests.blood` "an agent's news goes to its mission's mate, else to the minion, else to the captain" |
| `clawban-domain/src/board/tests.rs` `sidebar_icon_shows_check_while_completed` | `sidebar/sidebar_tests.blood` "a completed board has a check in its row, under a title that folds" |
| `clawban-domain/src/board/tests.rs` `visit_keeps_stable_slot_order` | later: step 8: `mac`: how many boards stay built |
| `clawban-domain/src/board/tests.rs` `evicts_least_recently_visited_past_capacity` | later: step 8: `mac`: how many boards stay built |
| `clawban-domain/src/board/tests.rs` `capacity_one_keeps_only_selected` | later: step 8: `mac`: how many boards stay built |
| `clawban-domain/src/board/tests.rs` `prune_drops_deleted_boards` | later: step 8: `mac`: how many boards stay built |
| `clawban-domain/src/board/tests.rs` `rendered_includes_selected_before_it_is_recorded` | later: step 8: `mac`: how many boards stay built |
| `clawban-domain/src/board/tests.rs` `accent_precedence_and_linear_sync_toggle` | later: step 8: `mac`: the colour of a column |
| `clawban-domain/src/board/tests.rs` `legacy_personal_board_color_hex_does_not_override_role_color` | later: step 8: `mac`: the colour of a column |
| `clawban-domain/src/board/tests.rs` `older_board_column_json_decodes_cleanly` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-domain/src/board/tests.rs` `sidebar_badge_counts_only_what_needs_the_user` | `rules/pages_tests.blood` "the sidebar counts what is open, at work and waiting on the user" |
| `clawban-domain/src/board/tests.rs` `old_board_json_without_inbox_decodes` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it" |
| `clawban-domain/src/board/tests.rs` `old_card_and_board_json_decode` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it", `rules/threads_tests.blood` "a session has an issue if that is asked for, else if the board says so" |
| `clawban-domain/src/board/tests.rs` `inbox_deep_link_round_trip` | `mac/places_tests.blood` "each form of a link is read under both schemes, and other addresses are no links", `kit/text/inline_tests.blood` "an app link reads back as it was written" |
| `clawban-domain/src/board/tests.rs` `a_full_board_round_trips_through_json` | `data/files_tests.blood` "a file with unknown keys at every level comes back as it was" |
| `clawban-domain/src/board/tests.rs` `canvas_links_escape_and_parse` | later: step 8: links, history and what they open come with the screens |
| `clawban-domain/src/board/tests.rs` `later_fields_are_saved_and_left_out_when_unset` | `rules/pages_tests.blood` "a board from before inboxes, captains and colours of one's own still reads, and nothing is made up for it", `data/files_tests.blood` "a file with unknown keys at every level comes back as it was" |
| `clawban-domain/src/board/tidy.rs` `a_mission_mate_tidies_only_its_own_missions_canvases` | `rules/tidy_tests.blood` "a mission's mate deletes its canvases, and everyone else the others" |
| `clawban-domain/src/board/tidy.rs` `the_captain_leaves_an_open_missions_canvases_to_its_mate_then_tidies_them_once_it_is_done` | `rules/tidy_tests.blood` "a mission's mate deletes its canvases, and everyone else the others" |
| `clawban-domain/src/board/tidy.rs` `an_open_missions_canvases_dont_count_against_the_captain` | `rules/tidy_tests.blood` "a new canvas too many asks an agent to tidy up, and names the oldest first" |
| `clawban-domain/src/board/tidy.rs` `past_the_threshold_the_nudge_names_the_oldest_first` | `rules/tidy_tests.blood` "a new canvas too many asks an agent to tidy up, and names the oldest first" |
| `clawban-domain/src/board/tidy.rs` `age_is_compact` | `base/time_tests.blood` "spans read as people say them" |
| `clawban-domain/src/board/workspace.rs` `link_for_project_keeps_board_settings_for_same_project` | `rules/threads_tests.blood` "a thread's card has its link, its agent and its project" |
| `clawban-domain/src/color.rs` `hex_normalization_and_color_round_trip` | `rules/boards_tests.blood` "a column is named, coloured, hidden and collapsed" |
| `clawban-engine/src/command/tests/boards.rs` `a_board_is_added_below_the_others_with_the_columns_asked_for` | `rules/boards_tests.blood` "a new board comes last, with the columns asked for, the usual ones, or its team's to come", `rules/boards_tests.blood` "a refused board command says why and changes nothing" |
| `clawban-engine/src/command/tests/boards.rs` `renaming_stays_here_and_a_linear_board_keeps_its_columns_names` | `rules/boards_tests.blood` "every setting of a board can be edited", `rules/boards_tests.blood` "a refused board command says why and changes nothing", `rules/boards_tests.blood` "a column is named, coloured, hidden and collapsed" |
| `clawban-engine/src/command/tests/boards.rs` `every_board_setting_can_be_edited` | `rules/boards_tests.blood` "every setting of a board can be edited" |
| `clawban-engine/src/command/tests/boards.rs` `only_a_linear_board_remembers_whether_sessions_get_tickets` | `rules/boards_tests.blood` "every setting of a board can be edited" |
| `clawban-engine/src/command/tests/boards.rs` `an_icon_image_replaces_the_last_one_and_its_file` | `engine/pictures_tests.blood` "the user's board gets its picture in the same save, and the last one's file goes" |
| `clawban-engine/src/command/tests/boards.rs` `completing_counts_the_first_time_and_reopening_forgets_it` | `rules/boards_tests.blood` "completing counts the first time, and reopening forgets it" |
| `clawban-engine/src/command/tests/boards.rs` `boards_are_reordered` | `rules/boards_tests.blood` "sections group boards, move, and give their boards back" |
| `clawban-engine/src/command/tests/boards.rs` `deleting_a_board_takes_everything_of_it_along` | `rules/boards_tests.blood` "a deleted board takes everything of it along", `engine/traces_tests.blood` "files go once what they belong to is gone and that is saved, and nothing else goes", `engine/changed_tests.blood` "a board tells of itself, and with it comes and goes what is on it" |
| `clawban-engine/src/command/tests/boards.rs` `a_column_is_coloured_hidden_and_collapsed` | `rules/boards_tests.blood` "a column is named, coloured, hidden and collapsed", `rules/boards_tests.blood` "a refused board command says why and changes nothing" |
| `clawban-engine/src/command/tests/boards.rs` `moving_a_column_skips_the_hidden_ones` | `rules/boards_tests.blood` "a moved column goes before another one, or behind the last on show" |
| `clawban-engine/src/command/tests/boards.rs` `moving_columns_makes_no_card_dirty_and_asks_for_no_sync` | `rules/boards_tests.blood` "a moved column goes before another one, or behind the last on show" |
| `clawban-engine/src/command/tests/boards.rs` `cards_of_a_removed_column_go_to_the_first` | `rules/boards_tests.blood` "cards of a removed column go to the first with their issues, and a kept column keeps what it had", `rules/boards_tests.blood` "a refused board command says why and changes nothing" |
| `clawban-engine/src/command/tests/boards.rs` `a_watch_is_replaced_kept_and_handed_to_a_new_thread` | `rules/watch_tests.blood` "watching again keeps since when, and a board watches only so many", `rules/crew_tests.blood` "who takes over has the digest and the pull requests of the one before, each once" |
| `clawban-engine/src/command/tests/boards.rs` `there_is_one_review_board_of_each_kind` | `rules/boards_tests.blood` "there is one review board of each kind, and its settings can be edited" |
| `clawban-engine/src/command/tests/boards.rs` `a_board_turns_into_a_review_board_whose_settings_can_be_edited` | later: step 8: the chat of a review. Its settings are in `rules/boards_tests.blood` "there is one review board of each kind, and its settings can be edited" |
| `clawban-engine/src/command/tests/boards.rs` `an_old_review_board_takes_the_kind_that_fits_when_it_is_free` | not covered: nothing in the Rust app calls it outside its tests. A board without a kind stays one, and `BoardRow.review` says so |
| `clawban-engine/src/command/tests/boards.rs` `the_first_start_gets_a_board_to_try` | `rules/boards_tests.blood` "a new user gets a board to try, and nobody else does" |
| `clawban-engine/src/command/tests/boards.rs` `a_due_today_board_is_made_once_and_then_filled` | `rules/due_today_tests.blood` "today's board is made once, the most urgent first, and then filled up" |
| `clawban-engine/src/command/tests/sections.rs` `sections_group_boards_and_deleting_one_returns_them` | `rules/boards_tests.blood` "sections group boards, move, and give their boards back" |
| `clawban-engine/src/command/tests/sections.rs` `boards_move_between_sections_and_sections_are_reordered` | `rules/boards_tests.blood` "sections group boards, move, and give their boards back" |
| `clawban-engine/src/command/tests/sections.rs` `a_section_that_is_gone_or_has_no_name_is_refused` | `rules/boards_tests.blood` "a refused board command says why and changes nothing" |
| `clawban-engine/src/command/tests/sections.rs` `completed_boards_leave_their_group` | `rules/pages_tests.blood` "the sidebar has the completed boards last, the latest first", `sidebar/sidebar_tests.blood` "a completed board has a check in its row, under a title that folds" |
| `clawban-engine/src/command/tests/panels.rs` `a_new_board_starts_closed_on_the_chat_at_the_usual_width` | `mac/panel_tests.blood` "each board has its panel as it was left, also the next time, and shows none before its page came" |
| `clawban-engine/src/command/tests/panels.rs` `tab_and_width_are_each_boards_own_and_survive_a_restart` | `mac/panel_tests.blood` "each board has its panel as it was left, also the next time, and shows none before its page came". The width is the same for all boards |
| `clawban-engine/src/command/tests/panels.rs` `a_width_stays_within_the_limits_and_the_shared_one_is_the_default` | `screens/captain/panel_tests.blood` "its edge makes it wider to the left, from 300 points to three quarters of the room" |
| `clawban-engine/src/command/tests/panels.rs` `a_new_width_tells_only_of_the_width` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/panels.rs` `a_panel_left_as_new_and_a_deleted_boards_panel_are_not_kept` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/panels.rs` `a_mention_shows_a_chat_one_can_write_in` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/panels.rs` `the_filter_follows_the_mission_and_the_board_chat_clears_it` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/panels.rs` `picking_a_chat_closes_the_message_board` | `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `clawban-engine/src/command/tests/panels.rs` `the_message_board_takes_the_place_of_an_agents_chat` | `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `clawban-engine/src/command/tests/panels.rs` `small_things_of_the_panel_are_remembered` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/panels.rs` `the_shipping_yard_covers_a_board_only_with_a_captain` | `mac/yard_tests.blood` "the menu offers the yard only on a board with a captain" |
| `clawban-engine/src/command/tests/panels.rs` `switching_boards_takes_the_shipping_yard_along` | `mac/yard_tests.blood` "another board is in the yard too, one at a time, and one without a captain ends it" |
| `clawban-engine/src/command/tests/panels.rs` `a_board_without_a_captain_closes_the_shipping_yard` | `mac/yard_tests.blood` "another board is in the yard too, one at a time, and one without a captain ends it" |
| `clawban-engine/src/command/tests/panels.rs` `a_selected_card_is_not_covered_by_the_shipping_yard` | `mac/yard_tests.blood` "a card that a link leads to is on its board, not behind the yard" |
| `clawban-engine/src/command/tests/panels.rs` `an_agents_chat_opens_inside_the_shipping_yard` | `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `clawban-engine/src/command/tests/panels.rs` `opening_a_finished_agents_chat_reads_the_finish` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/panels.rs` `only_the_board_on_show_starts_in_its_shipping_yard` | `mac/yard_tests.blood` "another board is in the yard too, one at a time, and one without a captain ends it" |
| `clawban-engine/src/command/tests/panels.rs` `the_rest_of_the_view_state_is_remembered` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/panels.rs` `a_mission_that_ends_no_longer_narrows_its_board` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/panels.rs` `an_agents_chat_switches_out_of_other_tabs_and_stands_over_remembered_tabs` | `mac/panel_tests.blood` "the way back from an agent's chat leads to the captain, whichever tab was open, and the yard leaves the tab as it was"; `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate" |
| `clawban-engine/src/command/tests/settings.rs` `every_group_of_settings_is_replaced_told_and_saved` | later: step 6: `engine` or the app's own state |
| `clawban-engine/src/command/tests/settings.rs` `a_rig_starts_with_no_settings_from_this_machine` | `data/files_tests.blood` "the settings of an empty file are the first ones, and unknown groups stay" |
| `clawban-engine/src/command/tests/linear.rs` `a_pass_brings_cards_up_to_date_and_asks_for_no_push` | `linear/sync_tests.blood` "a pull adds, changes and removes cards, and sends nothing back" |
| `clawban-engine/src/command/tests/linear.rs` `a_local_card_is_left_alone_until_it_becomes_a_ticket` | `linear/sync_tests.blood` "a local card is left alone until it isn't local, and then becomes one issue" |
| `clawban-engine/src/command/tests/linear.rs` `columns_follow_the_workflow` | `linear/columns_tests.blood` "columns mirror the states: names and colours follow, and the user's order and own colour stay", `linear/columns_tests.blood` "a new state goes after the one before it in Linear, and cards of a removed one to the first column" |
| `clawban-engine/src/command/tests/linear.rs` `a_passs_end_is_noted_on_the_board` | `rules/noticed_tests.blood` "a sync that went well clears the trouble of the last one, and one that didn't keeps its time; for another link it says nothing" |
| `clawban-engine/src/command/tests/linear.rs` `a_milestone_is_created_merged_and_forgotten` | `missions/seats_tests.blood` "a change in Linear is taken over, unless the mission changed too" |
| `clawban-engine/src/command/tests/linear.rs` `a_cancelled_mission_never_pulls_issues_back_from_its_milestone` | `linear/sync_tests.blood` "a refused milestone is told without undoing the card, and a cancelled mission takes no card back" |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_is_proposed_once` | `missions/rules_tests.blood` "a mission is proposed once, and only so many at a time" |
| `clawban-engine/src/command/tests/missions.rs` `approving_a_plan_makes_its_cards_and_leaves_the_rest_as_errands` | `missions/build_tests.blood` "approving freezes the plan and makes a card for each stage" |
| `clawban-engine/src/command/tests/missions.rs` `how_many_stages_run_at_once_comes_from_the_settings` | `missions/build_tests.blood` "the user chooses how many stages run at once" |
| `clawban-engine/src/command/tests/missions.rs` `a_stage_starts_only_while_there_is_room` | `missions/build_tests.blood` "stages run side by side only with a place, a worktree and files of their own" |
| `clawban-engine/src/command/tests/missions.rs` `what_was_seen_outside_counts` | `missions/build_tests.blood` "stages run side by side only with a place, a worktree and files of their own" |
| `clawban-engine/src/command/tests/missions.rs` `the_live_mission_and_its_milestone_are_set` | `missions/rules_tests.blood` "opening a mission's chat makes it the live one", `missions/seats_tests.blood` "a change in Linear is taken over, unless the mission changed too" |
| `clawban-engine/src/command/tests/missions.rs` `opening_a_missions_chat_makes_it_live_and_tells_who_has_it` | `missions/rules_tests.blood` "opening a mission's chat makes it the live one" |
| `clawban-engine/src/command/tests/missions.rs` `picking_the_board_chat_clears_the_filter` | `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it" |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_without_a_coordinator_wants_a_mate` | `missions/rules_tests.blood` "the user starts planning, and the mission gets a mate" |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_is_cancelled_in_every_open_phase_past_proposed` | `missions/checks_tests.blood` "a mission is cancelled in any phase after the proposal, and nothing waits on the user then" |
| `clawban-engine/src/command/tests/missions.rs` `a_mission_that_ended_is_not_cancelled` | `missions/rules_tests.blood` "each phase takes only its own commands" |
| `clawban-engine/src/command/tests/missions.rs` `cancelling_releases_the_cards_and_clears_what_waits_on_the_user` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on" |
| `clawban-engine/src/command/tests/missions.rs` `deleting_the_unstarted_cards_keeps_every_started_one` | `missions/checks_tests.blood` "cancelling stops nothing that runs, and deletes only what nothing was started on" |
| `clawban-engine/src/command/tests/missions.rs` `cancelling_clears_the_filter_that_shows_the_mission` | `screens/missions/missions_tests.blood` "a mission is cancelled from its menu, after it said what that touches" |
| `clawban-engine/src/command/tests/missions.rs` `a_deleted_stage_card_does_not_hold_up_a_change_of_its_brief` | `missions/amendments_tests.blood` "a stage whose card the user deleted holds nothing up" |
| `clawban-engine/src/command/tests/missions.rs` `a_caller_hears_its_own_step_in_the_answer_and_another_mate_as_an_errand` | `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-engine/src/command/tests/missions.rs` `a_stage_has_its_pull_request_and_says_when_its_proof_is_old` | `missions/page_tests.blood` "a mission's page says where each stage stands" |
| `clawban-engine/src/demo.rs` `a_demo_stays_in_the_folder_it_is_given` | later: step 6: the demo in `scenes` |
| `clawban-engine/src/demo.rs` `every_canvas_has_its_page` | later: step 6: the demo in `scenes` |
| `clawban-engine/src/demo.rs` `an_empty_one_has_no_boards` | later: step 6: the demo in `scenes` |
| `clawban-engine/src/demo.rs` `the_shipped_apps_folder_is_refused` | later: step 6: the demo in `scenes` |
