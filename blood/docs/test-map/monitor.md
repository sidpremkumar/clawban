# What happens by itself: `monitor`

The Rust tests of `monitor`, `automation`, `notify`, `sync`, `crew`, `recycle` and `poller`. Those of `services` are in
`engine.md`. A row that waits is filled by the pull request that brings what it tests.

When T3 knows none of several threads, as with a new database, their agents are gone only when it still says so five minutes later. `monitor/watcher_tests.blood` has the cases.

The thread of a captain, a minion or an open mission's mate isn't settled for a card in Done, neither when that is decided nor right
before it happens. The cases are in `monitor/settling_tests.blood` and `rules/noticed_tests.blood`.

The first message the user types to an agent themselves is news when T3 said before that there was none yet. When T3 couldn't say,
it is only noted, as it may be old. An answer to a question is told as one: T3 marks the message that it keeps of it. The cases are in
`monitor/typed_tests.blood`.

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/monitor/real_eyes.rs` `a_folders_repo_is_known_for_a_while_and_then_goes` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `a_branch_is_named_after_the_issue_and_the_title` | `crew/launch_tests.blood` "a branch is named after the issue and the title" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `a_title_without_a_letter_still_names_a_branch` | `crew/launch_tests.blood` "a branch is named after the issue and the title" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `an_issues_prompt_has_its_latest_comments` | `crew/words_tests.blood` "from its ticket an agent hears the issue as it is in Linear, with the latest comments" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `a_comment_by_nobody_known_has_no_line_above_it` | `crew/words_tests.blood` "from its ticket an agent hears the issue as it is in Linear, with the latest comments" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `an_issue_for_rex_has_what_others_wrote_marked` | `crew/words_tests.blood` "a start from the ticket marks what others wrote, and without the ticket nothing starts" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `an_issues_prompt_is_marked_as_the_cards_is` | `crew/words_tests.blood` "a start from the ticket marks what others wrote, and without the ticket nothing starts" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `an_imported_issues_id_is_in_the_prompt_and_the_branch` | `crew/words_tests.blood` "an agent hears its card, what was added, its stage's proof, the board's canvases, and how to hand over", `crew/launch_tests.blood` "a branch is named after the issue and the title" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `a_slash_command_goes_as_typed_until_somebody_else_edits_it` | `crew/words_tests.blood` "a slash command goes as typed, as long as it is the user's" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `a_card_that_begins_with_a_slash_still_gets_its_heading` | `crew/words_tests.blood` "an agent hears its card, what was added, its stage's proof, the board's canvases, and how to hand over" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `text_mark_outside_cant_break_out_of_its_marks` | `crew/words_tests.blood` "for an agent that starts in Rex, what others may have written is marked, and can't end the mark" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `a_stages_agent_puts_its_proof_in_the_pull_request` | `crew/words_tests.blood` "an agent hears its card, what was added, its stage's proof, the board's canvases, and how to hand over" |
| `clawban-engine/src/monitor/start/tests/prompts.rs` `an_agent_is_told_of_the_boards_canvases` | `crew/words_tests.blood` "an agent hears its card, what was added, its stage's proof, the board's canvases, and how to hand over" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_start_is_refused_while_the_agent_works_or_is_starting` | `crew/launch_tests.blood` "a start is refused while the agent works or is starting, and where there is nowhere to work" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_new_agent_moves_its_card_and_its_start_is_no_news` | `rules/noticed_tests.blood` "a card goes to In Progress when its agent starts, unless it doesn't follow its agent or is further", `rules/noticed_tests.blood` "a new agent is on its card, which remembers the old thread, and the same said twice changes nothing" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_hands_off_card_stays_where_it_is` | `rules/noticed_tests.blood` "a card goes to In Progress when its agent starts, unless it doesn't follow its agent or is further" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_dry_run_starts_nothing` | later: step 6: starting an agent |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_board_without_a_project_starts_nothing` | `crew/launch_tests.blood` "a start is refused while the agent works or is starting, and where there is nowhere to work" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_thread_is_titled_after_its_board_and_card` | `crew/launch_tests.blood` "a thread is titled after its board and its card, or waits for the title T3 makes up" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `an_agent_gets_the_given_model_or_the_boards` | `crew/launch_tests.blood` "the model is the one asked for, else the board's, else the settings', else the project's" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_worktree_starts_from_the_missions_branch_or_the_boards` | `crew/launch_tests.blood` "a worktree starts from the branch asked for, else the mission's, else the board's", `crew/launch_tests.blood` "an agent works in the project's own folder only where that was chosen" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_folder_without_git_gets_no_worktree` | later: step 6: starting an agent |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_taken_branch_is_left_alone_and_the_next_name_is_used` | `t3/start_tests.blood` "a taken branch is left alone and the next name is used, and nothing else is tried again" for T3 Code |
| `clawban-engine/src/monitor/start/tests/starting.rs` `another_error_is_not_tried_again` | `t3/start_tests.blood` "a taken branch is left alone and the next name is used, and nothing else is tried again" for T3 Code |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_start_gives_up_when_every_name_is_taken` | `t3/start_tests.blood` "a taken branch is left alone and the next name is used, and nothing else is tried again" for T3 Code |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_new_agent_in_rex_keeps_the_pull_requests_and_lets_go_of_the_old_pane` | later: step 6: `engine`: closing the old pane. The pull requests are in `rules/noticed_tests.blood` |
| `clawban-engine/src/monitor/start/tests/starting.rs` `a_start_in_rex_without_a_cli_takes_the_boards_then_the_users_default_for_cards` | `crew/launch_tests.blood` "in Rex the command line is the one asked for, else the board's, else the settings', each with its own arguments" |
| `clawban-engine/src/monitor/start/tests/starting.rs` `two_stages_that_share_a_folder_dont_start_side_by_side` | later: step 6: starting an agent |
| `clawban-engine/src/monitor/start/tests/titles.rs` `the_title_t3_makes_up_gets_the_mark_once_and_the_card_follows_it` | later: step 6: starting an agent |
| `clawban-engine/src/monitor/start/tests/titles.rs` `without_leave_to_ask_t3_the_first_line_is_the_title` | `crew/launch_tests.blood` "a thread is titled after its board and its card, or waits for the title T3 makes up" |
| `clawban-engine/src/monitor/start/tests/titles.rs` `a_title_that_never_comes_is_not_waited_for_forever` | later: step 6: starting an agent |
| `clawban-engine/src/monitor/start/tests/titles.rs` `once_the_run_is_over_the_title_it_has_will_do` | later: step 6: starting an agent |
| `clawban-engine/src/monitor/start/tests/titles.rs` `a_rename_that_failed_is_tried_a_minute_later_and_not_without_leave` | later: step 6: starting an agent |
| `clawban-engine/src/monitor/start/tests/titles.rs` `a_card_the_user_renamed_keeps_its_name` | later: step 6: starting an agent |
| `clawban-engine/src/monitor/tests/acts.rs` `a_thread_is_settled_once_for_each_stay_in_done` | `monitor/carried_tests.blood` "each stay in Done counts anew, also after it was given up"; `rules/noticed_tests.blood` "a thread is settled for one stay in Done, and leaving Done unsettles nothing" |
| `clawban-engine/src/monitor/tests/acts.rs` `a_card_that_moved_to_done_by_itself_is_settled` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `cards_that_were_in_done_all_along_are_settled_once_even_after_a_launch` | `monitor/carried_tests.blood` "a finished thread in Done is settled once, in T3 and in Rex, and failures are tried three times"; that a noted stay is left alone, also after a start, is in `monitor/settling_tests.blood` "a finished thread in Done is settled, and each reason to leave one alone holds" |
| `clawban-engine/src/monitor/tests/acts.rs` `a_captains_thread_is_never_settled_for_a_card` | `monitor/settling_tests.blood` "a coordinator's thread is never settled for a card, whichever board it is the coordinator of" |
| `clawban-engine/src/monitor/tests/acts.rs` `an_agent_at_work_is_settled_once_it_is_done` | `monitor/settling_tests.blood` "a finished thread in Done is settled, and each reason to leave one alone holds" |
| `clawban-engine/src/monitor/tests/acts.rs` `settling_waits_for_a_connection_to_t3` | `monitor/carried_tests.blood` "a finished thread in Done is settled once, in T3 and in Rex, and failures are tried three times" |
| `clawban-engine/src/monitor/tests/acts.rs` `a_board_can_keep_its_threads` | `monitor/settling_tests.blood` "a finished thread in Done is settled, and each reason to leave one alone holds" |
| `clawban-engine/src/monitor/tests/acts.rs` `a_failed_settling_waits_and_is_given_up_after_three` | `monitor/carried_tests.blood` "a finished thread in Done is settled once, in T3 and in Rex, and failures are tried three times" |
| `clawban-engine/src/monitor/tests/acts.rs` `a_second_try_can_work` | `monitor/carried_tests.blood` "a finished thread in Done is settled once, in T3 and in Rex, and failures are tried three times" |
| `clawban-engine/src/monitor/tests/acts.rs` `a_hands_off_card_in_done_is_left_alone_in_t3_and_in_rex` | `monitor/carried_tests.blood` "a hands-off card in Done is left alone, which is said once, and one that went hands-off meanwhile too"; `rules/noticed_tests.blood` "the log says once told that a hands-off card in Done was left alone, and nothing is noted on it" |
| `clawban-engine/src/monitor/tests/acts.rs` `completing_a_board_settles_what_is_finished` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `a_board_is_completed_although_a_thread_could_not_be_settled` | `engine/doing_tests.blood` "the threads of a completed board's coordinators are filed away and taken back out, and one that fails keeps none of the others" |
| `clawban-engine/src/monitor/tests/acts.rs` `completing_a_board_connects_to_t3_first` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `completing_a_board_says_once_that_there_is_no_connection` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `settling_by_itself_never_connects_to_t3` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `reopening_a_board_takes_back_only_its_coordinators` | `engine/doing_tests.blood` "the threads of a completed board's coordinators are filed away and taken back out, and one that fails keeps none of the others" |
| `clawban-engine/src/monitor/tests/acts.rs` `a_message_puts_a_finished_pane_to_work_whatever_its_old_hook_says` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `a_pane_at_work_refuses_a_second_agent_and_names_rex` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `settling_a_pane_passes_on_whether_the_board_approves_cloves_steps` | `engine/doing_tests.blood` "only the user's own hand gives the work in a worktree up, and lets the repository's commands run" |
| `clawban-engine/src/monitor/tests/acts.rs` `completing_a_board_in_rex_counts_no_coordinator_and_speaks_of_panes` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `a_failed_message_changes_nothing` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `detaching_lets_go_of_a_pane_and_leaves_a_thread_be` | `engine/doing_tests.blood` "taking the agent off a card lets go of a pane and leaves a thread be"; `rules/noticed_tests.blood` "an agent that was let go of leaves its card, and one that took its place stays" |
| `clawban-engine/src/monitor/tests/acts.rs` `a_dry_run_keeps_the_boards_current_and_reaches_no_agent` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/acts.rs` `an_agent_that_settles_a_thread_doesnt_connect_clawban_to_t3` | `engine/doing_tests.blood` "an act says whether the user did it, and none is done again by itself" |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `closing_a_pane_by_hand_keeps_the_agent_and_a_deleted_thread_takes_it_away` | `rules/noticed_tests.blood` "a thread that is gone takes its agent away and nothing else, and a closed pane leaves its agent" |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `how_a_pane_ended_outlives_its_closing_and_what_an_old_hook_says` | later: step 6: how a pane's exit is said; what outlives it is in `rules/noticed_tests.blood` |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `a_settled_pane_is_never_looked_at_again` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `looks_go_one_at_a_time_and_one_from_before_a_message_is_thrown_away` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `a_look_that_comes_home_after_a_message_changes_nothing` | `monitor/watcher_tests.blood` "a look from before a message is thrown away and made again" |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `a_pane_stays_settled_and_one_in_a_shared_window_is_not_settled_by_itself` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `a_round_and_a_refresh_take_turns_and_an_old_panes_event_disturbs_neither` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `what_a_round_saw_counts_although_an_old_pane_closed_meanwhile` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `a_new_turn_begins_only_in_a_pane_whose_program_still_runs` | later: step 6: `rex` says whether the program still runs; the next turn is in `rules/noticed_tests.blood` |
| `clawban-engine/src/monitor/tests/lifecycle.rs` `no_step_leaves_fields_that_contradict_each_other` | `rules/noticed_tests.blood` "no look leaves things that contradict each other" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_card_with_auto_move_off_stays_put` | `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_merge_moves_a_card_to_done` | `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_card_that_did_not_leave_done_by_hand_goes_back_there` | `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work" |
| `clawban-engine/src/monitor/tests/moving.rs` `an_auto_move_goes_to_the_top` | `rules/noticed_tests.blood` "a moved card comes first in its column, and a board without that column leaves it" |
| `clawban-engine/src/monitor/tests/moving.rs` `finishing_without_a_pull_request_moves_to_review_only_where_wanted` | `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work", `rules/noticed_tests.blood` "an agent that ends without a pull request goes to In Review only where that is wanted" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_hands_off_card_stays_put_and_the_log_says_what_did_not_happen` | `rules/noticed_tests.blood` "a hands-off card stays put, nothing is counted on it, and the log says what did not happen", `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_thread_unsettled_in_t3_puts_its_card_back_to_work` | later: step 6: that it is settled again in Done; the move is in `rules/noticed_tests.blood` |
| `clawban-engine/src/monitor/tests/moving.rs` `an_unsettled_thread_moves_its_card_back_from_review` | `rules/noticed_tests.blood` "a thread unsettled in T3 puts its card back to work, and then only the user puts it in Done" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_card_in_progress_does_not_move_when_its_thread_is_unsettled` | `rules/noticed_tests.blood` "a thread unsettled in T3 puts its card back to work, and then only the user puts it in Done" |
| `clawban-engine/src/monitor/tests/moving.rs` `unsettling_reopens_a_card_with_auto_move_off` | `rules/noticed_tests.blood` "a thread unsettled in T3 puts its card back to work, and then only the user puts it in Done" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_board_with_auto_move_off_keeps_its_cards_where_they_are` | `rules/noticed_tests.blood` "a thread unsettled in T3 puts its card back to work, and then only the user puts it in Done" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_thread_that_was_never_settled_was_not_unsettled` | `rules/noticed_tests.blood` "a thread unsettled in T3 puts its card back to work, and then only the user puts it in Done" |
| `clawban-engine/src/monitor/tests/moving.rs` `settling_does_not_move_a_card` | `rules/noticed_tests.blood` "a thread unsettled in T3 puts its card back to work, and then only the user puts it in Done" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_move_on_a_linear_board_is_pushed` | `rules/noticed_tests.blood` "a thread unsettled in T3 puts its card back to work, and then only the user puts it in Done" |
| `clawban-engine/src/monitor/tests/moving.rs` `unsettling_from_clawban_moves_once_and_later_looks_leave_the_card_alone` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/moving.rs` `a_look_during_an_unsettling_of_clawbans_own_does_not_move_the_card` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/moving.rs` `unsettling_from_clawban_asks_the_board_and_not_the_card` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/moving.rs` `a_card_stays_when_unsettling_fails_or_its_thread_is_settled` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/moving.rs` `a_settled_card_whose_work_merged_is_looked_at_once_t3_shows_it_unsettled` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/moving.rs` `a_merged_card_is_looked_at_again_when_its_thread_ran_and_goes_back_to_review` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/moving.rs` `a_merged_card_is_looked_at_now_and_then_anyway` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/moving.rs` `a_merged_card_with_auto_move_off_stays_in_done_with_its_new_pull_request` | `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_merged_thread_is_rechecked_after_a_launch_a_run_or_a_while` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/moving.rs` `a_watched_pull_request_holds_the_card_until_the_watch_ends` | `rules/noticed_tests.blood` "work in the background holds a card until it ends" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_waiting_thread_that_asks_nothing_moves_on_once_its_wait_ends` | `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work", `rules/noticed_tests.blood` "work in the background holds a card until it ends", `rules/noticed_tests.blood` "an agent that ends without a pull request goes to In Review only where that is wanted" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_pull_request_opened_during_a_run_waits_for_its_end` | `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_card_in_review_stays_there_while_its_agent_watches` | `rules/noticed_tests.blood` "work in the background holds a card until it ends" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_merge_during_background_work_moves_to_done_once_that_ends` | `rules/noticed_tests.blood` "work in the background holds a card until it ends" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_dismissed_turn_comes_back_once_the_agent_runs_again` | `rules/noticed_tests.blood` "a look keeps what the app doesn't know, and a moved update time alone is no news" |
| `clawban-engine/src/monitor/tests/moving.rs` `a_card_moved_by_a_tool_that_unsettled_its_thread_says_so` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_failure_seen_again_counts_once` | `rules/noticed_tests.blood` "three failures pause a card and tell the user once" |
| `clawban-engine/src/monitor/tests/pulls.rs` `three_failures_pause_the_card_and_file_one_inbox_item` | `rules/noticed_tests.blood` "three failures pause a card and tell the user once" |
| `clawban-engine/src/monitor/tests/pulls.rs` `passing_checks_reset_the_guard_on_drafts_and_approved_ones_too` | `rules/noticed_tests.blood` "passing checks free a card, unless another pull request of it fails" |
| `clawban-engine/src/monitor/tests/pulls.rs` `nothing_is_counted_on_a_hands_off_card` | `rules/noticed_tests.blood` "a hands-off card stays put, nothing is counted on it, and the log says what did not happen" |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_paused_card_taken_over_by_hand_is_freed_when_its_pull_request_recovers` | `rules/noticed_tests.blood` "a hands-off card stays put, nothing is counted on it, and the log says what did not happen" |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_failed_run_without_a_time_counts_once_and_later_ones_go_on_from_there` | `rules/noticed_tests.blood` "a failed run without a time counts once, and later ones go on from there", `rules/noticed_tests.blood` "a message of the user's frees a paused card, and one sent to reset the loop does only that" |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_message_from_clawban_resets_the_guard` | `rules/noticed_tests.blood` "a message of the user's frees a paused card, and one sent to reset the loop does only that" |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_merge_on_github_moves_a_card_in_rex_to_done` | `rules/noticed_tests.blood` "a pull request that merged on GitHub moves a card of Rex, and T3 speaks for its own" |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_pull_request_on_the_branch_of_a_pane_is_found_read_and_labelled` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/pulls.rs` `open_pull_requests_are_read_first_and_each_once` | `monitor/watcher_tests.blood` "open pull requests are read first and each once" |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_new_pull_request_is_labelled_once_and_a_board_again_on_request` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_deleted_thread_takes_nothing_else_with_it` | `rules/noticed_tests.blood` "a thread that is gone takes its agent away and nothing else, and a closed pane leaves its agent" |
| `clawban-engine/src/monitor/tests/pulls.rs` `a_label_that_panics_failed_and_can_be_tried_again` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/real.rs` `threads_in_t3_are_read_as_they_are` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/real.rs` `an_unchanged_database_is_not_read_again_and_a_write_is_seen_at_once` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/real.rs` `a_read_that_failed_is_tried_again_though_t3_writes_nothing` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/real.rs` `whether_a_thread_can_be_settled_is_t3s_to_say_when_its_database_cannot_be_read` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/real.rs` `a_board_in_t3_starts_no_other_program` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/real.rs` `a_round_asks_rex_once_about_a_session_and_once_about_each_pane` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/real.rs` `a_pane_goes_from_its_hooks_file_to_the_end_of_its_program` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/real.rs` `an_event_that_is_cut_off_is_dropped_and_the_ones_around_it_count` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/rounds.rs` `an_error_goes_away_once_the_runtime_answers_again` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/rounds.rs` `an_update_time_that_moved_a_little_is_not_stored` | `monitor/watcher_tests.blood` "an update time that moved a little is not said, anything else is" |
| `clawban-engine/src/monitor/tests/rounds.rs` `anything_else_and_a_large_move_are_stored` | `monitor/watcher_tests.blood` "an update time that moved a little is not said, anything else is" |
| `clawban-engine/src/monitor/tests/rounds.rs` `a_running_agent_is_looked_at_every_five_seconds_and_less_often_in_the_background` | `monitor/pace_tests.blood` "how long an agent isn't looked at hangs on what it does" |
| `clawban-engine/src/monitor/tests/rounds.rs` `a_new_run_is_looked_at_at_once` | `monitor/watcher_tests.blood` "news of one thread has that one looked at, and not knowing since when has all looked at once" |
| `clawban-engine/src/monitor/tests/rounds.rs` `a_board_that_comes_to_the_front_is_read_again_but_not_twice_in_a_row` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/rounds.rs` `a_board_whose_reading_panics_is_read_again_later` | not covered: Blood can't catch a trap and go on: the whole engine starts again |
| `clawban-engine/src/monitor/tests/rounds.rs` `a_round_with_nothing_new_changes_nothing` | `monitor/watcher_tests.blood` "wake-ups in an hour are counted, and never more than Rust's" |
| `clawban-engine/src/monitor/tests/rounds.rs` `an_agents_fields_stand_for_one_state` | `monitor/pace_tests.blood` "an agent's fields stand for one state" |
| `clawban-engine/src/monitor/tests/rounds.rs` `two_hundred_unchanged_threads_cost_one_question_a_round` | `monitor/watcher_tests.blood` "while T3 is quiet two hundred finished agents cost one question a minute, and a look every ten" |
| `clawban-engine/src/monitor/tests/rounds.rs` `news_from_t3_a_new_card_and_a_long_time_are_each_a_reason_to_look` | `monitor/watcher_tests.blood` "news of one thread has that one looked at, and not knowing since when has all looked at once", "a new card is looked at at once, and other news wake nobody's agents", "while T3 is quiet two hundred finished agents cost one question a minute, and a look every ten" |
| `clawban-engine/src/monitor/tests/rounds.rs` `an_agent_at_work_is_looked_at_once_a_minute_while_t3_is_quiet` | `monitor/watcher_tests.blood` "an agent at work is looked at once a minute while T3 is quiet" |
| `clawban-engine/src/monitor/tests/rounds.rs` `a_look_that_failed_is_made_again_although_t3_is_quiet` | `monitor/watcher_tests.blood` "a look that failed is made again although T3 is quiet" |
| `clawban-engine/src/monitor/tests/telling.rs` `new_details_of_a_pull_request_are_told_to_the_boards_that_have_it` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/telling.rs` `a_missing_and_a_signed_out_gh_are_told_apart_and_each_once` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/telling.rs` `a_runtime_that_stops_answering_is_told_once` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/telling.rs` `a_start_is_told_when_it_begins_and_when_it_ends_however_it_does` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/tidy.rs` `how_a_threads_run_stood_goes_with_its_card` | `monitor/carried_tests.blood` "what is known of a card outlives its deletion for a while, as that may be undone, and then goes". A run has no signature of its own here: T3's news says that one began |
| `clawban-engine/src/monitor/tests/tidy.rs` `when_a_card_was_looked_at_goes_with_it` | `monitor/carried_tests.blood` "what is known of a card outlives its deletion for a while, as that may be undone, and then goes" |
| `clawban-engine/src/monitor/tests/tidy.rs` `how_settling_went_goes_with_its_card` | `monitor/carried_tests.blood` "what is known of a card outlives its deletion for a while, as that may be undone, and then goes" |
| `clawban-engine/src/monitor/tests/tidy.rs` `that_a_card_is_left_alone_goes_with_it` | `monitor/carried_tests.blood` "what is known of a card outlives its deletion for a while, as that may be undone, and then goes" |
| `clawban-engine/src/monitor/tests/tidy.rs` `when_a_thread_was_renamed_goes_with_its_card` | later: step 6: what follows from a look |
| `clawban-engine/src/monitor/tests/tidy.rs` `a_label_that_failed_goes_with_its_card_and_one_under_way_when_it_ends` | `monitor/carried_tests.blood` "what is known of a card outlives its deletion for a while, as that may be undone, and then goes". One at a time is under way, and the loop waits for its end |
| `clawban-engine/src/monitor/tests/tidy.rs` `a_folder_is_known_until_it_may_be_searched_again` | later: step 6: what follows from a look |
| `clawban-engine/src/automation/log.rs` `every_move_gets_a_line_in_the_data_folders_own_log` | later: step 6: the loop guard and labels |
| `clawban-engine/src/automation/tests.rs` `cards_only_go_forward` | `rules/noticed_tests.blood` "a card goes forward with its agent, and back only when there is more work" |
| `clawban-engine/src/automation/tests.rs` `a_board_without_a_column_for_it_leaves_the_card_where_it_is` | `rules/noticed_tests.blood` "a moved card comes first in its column, and a board without that column leaves it", `rules/noticed_tests.blood` "a thread unsettled in T3 puts its card back to work, and then only the user puts it in Done" |
| `clawban-engine/src/automation/tests.rs` `a_board_saved_before_the_setting_settles_threads` | `monitor/settling_tests.blood` "a finished thread in Done is settled, and each reason to leave one alone holds" |
| `clawban-engine/src/automation/tests.rs` `three_failed_tries_are_enough` | `monitor/settling_tests.blood` "one that failed is tried again after three minutes, and given up after three times" |
| `clawban-engine/src/automation/tests.rs` `a_missing_pane_is_not_settled` | `monitor/settling_tests.blood` "a finished thread in Done is settled, and each reason to leave one alone holds" |
| `clawban-engine/src/automation/tests.rs` `a_waiting_thread_is_not_settled_until_it_ends` | `monitor/settling_tests.blood` "a finished thread in Done is settled, and each reason to leave one alone holds" |
| `clawban-engine/src/automation/tests.rs` `a_label_is_worked_on_once_at_a_time_and_goes_again_after_a_failure` | `monitor/carried_tests.blood` "a pull request that appears on a thread is labelled once, and one that came with its thread isn't" |
| `clawban-engine/src/notify/tests/agents.rs` `only_a_request_for_the_user_notifies_them_and_only_once` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too", `rules/happened_tests.blood` "what a look, a read of a pull request or the user's own words say reaches the crew once", `monitor/happened_tests.blood` "what happens to an agent is told once, a finish at the end of its run and its pull request after the watch" |
| `clawban-engine/src/notify/tests/agents.rs` `a_request_for_approval_is_named_on_the_card_and_in_the_notification` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too" |
| `clawban-engine/src/notify/tests/agents.rs` `a_hands_off_agent_can_ask_its_user_but_nothing_reaches_a_coordinator` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too", `rules/report_tests.blood` "what a hands-off card would have said is counted in the log" |
| `clawban-engine/src/notify/tests/agents.rs` `a_hands_off_agent_finishes_silently` | `rules/report_tests.blood` "what a hands-off card would have said is counted in the log" |
| `clawban-engine/src/notify/tests/agents.rs` `neither_the_end_of_a_watch_nor_a_merge_notifies` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too", `monitor/happened_tests.blood` "what happens to an agent is told once, a finish at the end of its run and its pull request after the watch" |
| `clawban-engine/src/notify/tests/agents.rs` `a_watch_that_was_on_at_launch_ends_silently` | `monitor/happened_tests.blood` "how things stood when the watching began is no news, and a look that was thrown away loses none", `monitor/happened_tests.blood` "what happens to an agent is told once, a finish at the end of its run and its pull request after the watch" |
| `clawban-engine/src/notify/tests/agents.rs` `what_happened_before_the_launch_is_no_news` | `monitor/happened_tests.blood` "how things stood when the watching began is no news, and a look that was thrown away loses none" |
| `clawban-engine/src/notify/tests/agents.rs` `neither_a_stopped_nor_a_failed_run_notifies_the_user` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too" |
| `clawban-engine/src/notify/tests/agents.rs` `a_failure_is_told_once_with_the_error_and_what_to_do` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut" |
| `clawban-engine/src/notify/tests/agents.rs` `a_failure_without_details_gets_a_plain_message` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut", `rules/noticed_tests.blood` "no look leaves things that contradict each other" |
| `clawban-engine/src/notify/tests/agents.rs` `the_failure_of_an_agent_that_had_failed_before_is_noted_silently` | `rules/happened_tests.blood` "what a look at an agent says happened is news once, and only when the card is so after it" |
| `clawban-engine/src/notify/tests/agents.rs` `a_hands_off_agents_failure_reaches_no_coordinator` | `rules/report_tests.blood` "an agent's news goes to its mission's mate, else to the minion, else to the captain" |
| `clawban-engine/src/notify/tests/agents.rs` `a_card_that_waits_is_raised_again_until_the_inbox_has_it` | `rules/nudge_tests.blood` "whoever hears of a card is reminded after ten minutes and every two hours, three times and never of an old one", `rules/nudge_tests.blood` "a reminder is for work that waits and that nobody brought to the user" |
| `clawban-engine/src/notify/tests/agents.rs` `the_user_is_reminded_of_a_card_that_is_theirs` | `rules/nudge_tests.blood` "the user is reminded once a day, three times, of a card that is theirs" |
| `clawban-engine/src/notify/tests/agents.rs` `a_tools_notification_can_be_silent_and_open_a_chat_about_a_card` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/agents.rs` `hands_off_takes_back_that_cards_nudge_and_no_other` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/agents.rs` `a_card_taken_over_while_its_line_waits_to_go_again_is_left_out` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/agents.rs` `an_answer_to_the_captains_question_goes_back_to_the_captain` | `rules/report_tests.blood` "whoever wrote to the agent gets its answer, though its news goes to somebody else" |
| `clawban-engine/src/notify/tests/agents.rs` `a_captain_hears_when_the_run_it_asked_for_was_stopped` | `rules/report_tests.blood` "whoever wrote to the agent gets its answer, though its news goes to somebody else" |
| `clawban-engine/src/notify/tests/agents.rs` `a_captain_without_a_minion_hears_of_the_answer_once` | `rules/report_tests.blood` "whoever wrote to the agent gets its answer, though its news goes to somebody else" |
| `clawban-engine/src/notify/tests/agents.rs` `the_minions_own_messages_wait_for_no_answer` | `rules/report_tests.blood` "whoever wrote to the agent gets its answer, though its news goes to somebody else" |
| `clawban-engine/src/notify/tests/agents.rs` `a_waiting_pane_notifies_without_a_request_and_is_answered_in_rex` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too", `monitor/happened_tests.blood` "what happens to an agent is told once, a finish at the end of its run and its pull request after the watch" |
| `clawban-engine/src/notify/tests/agents.rs` `a_secret_in_a_question_stays_out_of_the_notification` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/agents.rs` `rex_holding_a_message_back_is_not_a_failure` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/agents.rs` `a_deleted_boards_nudges_go_nowhere` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/badge.rs` `it_follows_what_the_bridge_lists` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/badge.rs` `finished_work_the_inbox_asks_about_counts_once` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/badge.rs` `what_the_captain_has_yet_to_review_is_not_counted` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/badge.rs` `it_is_gone_while_the_user_has_it_off` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `new_items_go_to_a_quiet_captain` | `rules/triage_tests.blood` "a quiet captain is sent what is new, once, and the user hears of what it leaves once it has looked" |
| `clawban-engine/src/notify/tests/digests.rs` `the_user_hears_once_the_captain_reviewed_and_only_once` | `rules/triage_tests.blood` "a quiet captain is sent what is new, once, and the user hears of what it leaves once it has looked" |
| `clawban-engine/src/notify/tests/digests.rs` `a_notification_about_an_item_names_the_card_it_is_linked_to` | `rules/triage_tests.blood` "without a captain and a minion the user hears of an item after ten minutes, and later when they just spoke" |
| `clawban-engine/src/notify/tests/digests.rs` `an_item_taken_back_before_a_busy_captain_saw_it_never_reaches_the_user` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `filing_an_item_notifies_nobody` | `rules/triage_tests.blood` "a quiet captain is sent what is new, once, and the user hears of what it leaves once it has looked" |
| `clawban-engine/src/notify/tests/digests.rs` `an_item_is_sent_again_once_when_the_captains_run_failed_and_is_then_owed` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `sending_the_inbox_again_starts_the_captains_time_over` | `rules/waiting_tests.blood` "what got stuck shows on its board, and only the user has the Inbox sent again, which starts the captain's time over" |
| `clawban-engine/src/notify/tests/digests.rs` `a_captain_hears_that_the_minion_took_back_an_item_it_knows` | `rules/triage_tests.blood` "what the captain's run failed on is sent again once, and what the minion took back is said" |
| `clawban-engine/src/notify/tests/digests.rs` `what_was_taken_back_goes_along_with_what_is_new` | `rules/triage_tests.blood` "what the captain's run failed on is sent again once, and what the minion took back is said" |
| `clawban-engine/src/notify/tests/digests.rs` `a_captain_at_work_is_left_alone_and_that_is_no_try` | `rules/triage_tests.blood` "a captain at work, a board without a minion or that is done, and a digest on its way get none" |
| `clawban-engine/src/notify/tests/digests.rs` `a_digest_waits_until_the_captain_is_quiet` | `rules/triage_tests.blood` "a captain at work, a board without a minion or that is done, and a digest on its way get none" |
| `clawban-engine/src/notify/tests/digests.rs` `digests_keep_their_distance_and_repeat_nothing` | `rules/triage_tests.blood` "a captain at work, a board without a minion or that is done, and a digest on its way get none", `rules/triage_tests.blood` "a quiet captain is sent what is new, once, and the user hears of what it leaves once it has looked" |
| `clawban-engine/src/notify/tests/digests.rs` `a_digest_that_failed_goes_again_after_the_spacing` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `completed_boards_boards_without_a_minion_and_settled_items_get_no_digest` | `rules/triage_tests.blood` "a captain at work, a board without a minion or that is done, and a digest on its way get none" |
| `clawban-engine/src/notify/tests/digests.rs` `no_digest_goes_out_blind` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `a_captain_raises_what_waits_once_while_the_user_watches_its_chat` | `rules/triage_tests.blood` "a captain whose chat the user watches raises what waits about the open card, once" |
| `clawban-engine/src/notify/tests/digests.rs` `a_bug_report_can_say_when_the_inbox_was_looked_after` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `looking_away_starts_the_wait_over_and_a_busy_captain_is_not_asked` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `what_waits_goes_along_with_a_digest` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `a_settled_item_takes_its_notification_back_once` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/digests.rs` `an_items_notification_names_its_card` | `rules/triage_tests.blood` "without a captain and a minion the user hears of an item after ten minutes, and later when they just spoke" |
| `clawban-engine/src/notify/tests/digests.rs` `a_board_without_a_captain_has_nobody_to_send_the_inbox_to` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/mail.rs` `a_failed_send_is_tried_again_later_with_what_is_new` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/notify/tests/mail.rs` `what_waits_and_what_was_given_up_on_survive_a_restart` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/notify/tests/mail.rs` `lines_wait_a_moment_for_others_and_the_file_follows` | `engine/notes_tests.blood` "what Clawban noticed waits a moment for more, and what somebody said goes at once and takes it along" |
| `clawban-engine/src/notify/tests/mail.rs` `an_outbox_that_cannot_be_saved_says_so_until_it_is` | `engine/outbox_tests.blood` "nothing goes out that couldn't be noted" |
| `clawban-engine/src/notify/tests/mail.rs` `a_broken_outbox_file_is_left_alone_until_the_user_corrects_it` | not covered: the messages are in `workspace.json`, and one rule in `store` refuses a file that can't be read |
| `clawban-engine/src/notify/tests/mail.rs` `a_file_that_breaks_while_clawban_runs_is_not_replaced` | not covered: the messages are in `workspace.json`, and one rule in `store` refuses a file that can't be read |
| `clawban-engine/src/notify/tests/mail.rs` `five_failures_give_up_until_the_user_tries_again` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/notify/tests/mail.rs` `a_second_try_that_fails_waits_like_the_first` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/notify/tests/mail.rs` `completing_a_board_drops_what_waited_for_its_coordinators` | `engine/notes_tests.blood` "completing a board forgets its messages, and neither a send that ends later nor opening it again brings one back" |
| `clawban-engine/src/notify/tests/mail.rs` `while_t3_is_away_nothing_is_tried_or_given_up` | `engine/outbox_tests.blood` "messages for one seat go in their order, and those that wait go together" |
| `clawban-engine/src/notify/tests/mail.rs` `a_replaced_coordinators_mail_is_dropped` | `engine/outbox_tests.blood` "a message goes to whoever has the seat then, and is given up when nobody has it" |
| `clawban-engine/src/notify/tests/mail.rs` `a_send_that_fails_after_its_board_was_completed_brings_nothing_back` | `engine/notes_tests.blood` "completing a board forgets its messages, and neither a send that ends later nor opening it again brings one back" |
| `clawban-engine/src/notify/tests/mail.rs` `what_a_board_owes_is_announced_when_it_changes` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/notify/tests/mail.rs` `a_dry_run_sends_nothing_and_keeps_nothing_back` | `engine/outbox_tests.blood` "in a dry run a message isn't tried again, and the user is told once" |
| `clawban-engine/src/notify/tests/mail.rs` `each_coordinator_gets_one_message_of_its_own` | `engine/notes_tests.blood` "no line is lost or there twice, and a seat never gets two messages at once, whatever happens in between" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_green_pull_request_is_told_to_the_user_and_the_captain` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too", `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut", `monitor/happened_tests.blood` "a pull request is ready once it stayed so for two minutes and its agent stopped, and only once" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_green_pull_request_waits_until_its_agent_stops` | `monitor/happened_tests.blood` "a pull request is ready once it stayed so for two minutes and its agent stopped, and only once" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_pull_request_has_to_stay_green_before_that_is_told` | `monitor/happened_tests.blood` "a pull request is ready once it stayed so for two minutes and its agent stopped, and only once" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_hands_off_cards_green_pull_request_is_told_only_to_the_user` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too" |
| `clawban-engine/src/notify/tests/pulls.rs` `failing_checks_are_told_only_to_the_captain` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut", `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_pull_request_on_no_card_is_ignored` | `monitor/happened_tests.blood` "what a read of a pull request says is new, and what its agent sees by itself" |
| `clawban-engine/src/notify/tests/pulls.rs` `an_approval_nobody_watches_for_goes_to_the_minion` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut", `rules/report_tests.blood` "a pull request that somebody watches already isn't told twice" |
| `clawban-engine/src/notify/tests/pulls.rs` `requested_changes_go_to_the_captain_without_a_minion` | `rules/report_tests.blood` "an agent's news goes to its mission's mate, else to the minion, else to the captain", `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_review_is_left_to_an_agent_that_watches` | `monitor/happened_tests.blood` "what a read of a pull request says is new, and what its agent sees by itself", `rules/report_tests.blood` "a pull request that somebody watches already isn't told twice" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_merge_is_told_once_whoever_says_it_first` | `rules/happened_tests.blood` "a merge that T3 and GitHub both report is told once, and a card that lost its pull request holds up no other" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_merge_is_logged_from_waiting_to_delivered` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/pulls.rs` `a_send_that_failed_is_logged_as_failed` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/pulls.rs` `a_hands_off_cards_reviews_reach_nobody` | `rules/report_tests.blood` "an agent's news goes to its mission's mate, else to the minion, else to the captain" |
| `clawban-engine/src/notify/tests/pulls.rs` `a_deleted_cards_event_is_dropped_and_logged_so` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/rules.rs` `what_a_look_at_github_makes_of_a_pull_request` | `monitor/happened_tests.blood` "what a read of a pull request says is new, and what its agent sees by itself", "a pull request is ready once it stayed so for two minutes and its agent stopped, and only once" |
| `clawban-engine/src/notify/tests/rules.rs` `a_new_finish_is_a_new_wait_and_old_waits_are_left` | `rules/nudge_tests.blood` "whoever hears of a card is reminded after ten minutes and every two hours, three times and never of an old one", `rules/nudge_tests.blood` "a reminder is for work that waits and that nobody brought to the user", `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-engine/src/notify/tests/rules.rs` `a_failed_agent_is_raised_too` | `rules/nudge_tests.blood` "a reminder is for work that waits and that nobody brought to the user" |
| `clawban-engine/src/notify/tests/rules.rs` `a_finish_says_the_agent_is_idle_and_to_read_it` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut" |
| `clawban-engine/src/notify/tests/rules.rs` `of_all_events_only_an_open_request_is_for_the_user` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too" |
| `clawban-engine/src/notify/tests/rules.rs` `an_agent_saved_before_failures_were_kept_still_loads` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/rules.rs` `a_notification_says_what_the_agent_waits_for` | `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too" |
| `clawban-engine/src/notify/tests/rules.rs` `a_finish_is_told_at_the_end_of_the_run_and_its_pull_request_after_the_watch` | `monitor/happened_tests.blood` "what happens to an agent is told once, a finish at the end of its run and its pull request after the watch" |
| `clawban-engine/src/notify/tests/rules.rs` `a_board_owes_what_never_reached_its_own_coordinators` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/rules.rs` `an_item_is_owed_ten_minutes_after_the_captain_got_it` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/rules.rs` `an_item_is_owed_at_once_when_the_captains_run_with_it_failed` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/rules.rs` `nothing_is_owed_for_settled_items_or_by_boards_that_triage_nothing` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/rules.rs` `a_missions_open_question_is_the_users_and_not_owed` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/rules.rs` `the_captains_chat_shows_only_when_the_boards_own_chat_does` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/said.rs` `what_the_user_types_in_t3_goes_to_the_minion_once` | `rules/happened_tests.blood` "what a look, a read of a pull request or the user's own words say reaches the crew once", `monitor/typed_tests.blood` "what the user types to an agent in T3 is said once, and an answer isn't, but what they write right after it is" |
| `clawban-engine/src/notify/tests/said.rs` `a_coordinators_own_thread_is_not_read` | `monitor/typed_tests.blood` "what the user types to an agent in T3 is said once, and an answer isn't, but what they write right after it is" |
| `clawban-engine/src/notify/tests/said.rs` `a_message_carries_what_the_inbox_asks_about_the_card` | `rules/report_tests.blood` "with the user's words comes what the Inbox still asks about the card, and those items wait" |
| `clawban-engine/src/notify/tests/said.rs` `a_message_about_a_card_the_inbox_asks_nothing_about_is_only_that` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut" |
| `clawban-engine/src/notify/tests/said.rs` `the_minion_hears_of_a_hands_off_card_only_when_the_inbox_asks_about_it` | `rules/report_tests.blood` "with the user's words comes what the Inbox still asks about the card, and those items wait" |
| `clawban-engine/src/notify/tests/said.rs` `a_message_sent_from_clawban_carries_the_items_too` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut", `rules/report_tests.blood` "with the user's words comes what the Inbox still asks about the card, and those items wait" |
| `clawban-engine/src/notify/tests/said.rs` `a_message_in_t3_frees_a_paused_card_and_settles_its_item` | `monitor/typed_tests.blood` "what the user types to an agent in T3 is said once, and an answer isn't, but what they write right after it is", `rules/noticed_tests.blood` "a message of the user's frees a paused card, and one sent to reset the loop does only that" |
| `clawban-engine/src/notify/tests/said.rs` `an_answer_in_t3_is_told_as_an_answer_and_not_again_as_a_message` | `monitor/typed_tests.blood` "what the user types to an agent in T3 is said once, and an answer isn't, but what they write right after it is", `monitor/happened_tests.blood` "how things stood when the watching began is no news, and a look that was thrown away loses none" |
| `clawban-engine/src/notify/tests/tidy.rs` `what_was_told_of_an_agent_goes_with_its_card` | `monitor/carried_tests.blood` "what is known of a card outlives its deletion for a while, as that may be undone, and then goes" |
| `clawban-engine/src/notify/tests/tidy.rs` `when_a_pull_request_changed_goes_with_its_card` | `monitor/happened_tests.blood` "a pull request is ready once it stayed so for two minutes and its agent stopped, and only once" |
| `clawban-engine/src/notify/tests/tidy.rs` `since_when_a_pull_request_is_ready_goes_with_its_card` | `monitor/happened_tests.blood` "a pull request is ready once it stayed so for two minutes and its agent stopped, and only once" |
| `clawban-engine/src/notify/tests/tidy.rs` `that_a_pull_request_was_announced_goes_with_its_card` | `monitor/happened_tests.blood` "a pull request is ready once it stayed so for two minutes and its agent stopped, and only once" |
| `clawban-engine/src/notify/tests/tidy.rs` `when_an_agent_was_answered_goes_with_its_card` | `monitor/carried_tests.blood` "what is known of a card outlives its deletion for a while, as that may be undone, and then goes" |
| `clawban-engine/src/notify/tests/tidy.rs` `what_the_user_said_last_goes_with_its_card` | `monitor/carried_tests.blood` "what is known of a card outlives its deletion for a while, as that may be undone, and then goes" |
| `clawban-engine/src/notify/tests/tidy.rs` `a_note_about_a_watch_goes_with_the_watch` | `monitor/watched_tests.blood` "a watcher is told of a merge at once, of anything else once it lasted, and at a lull if it talks with the user" |
| `clawban-engine/src/notify/tests/tidy.rs` `what_is_known_of_an_inbox_goes_with_its_board` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/tidy.rs` `that_a_notification_was_taken_back_is_known_while_it_is_asked_about` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/tidy.rs` `what_a_dry_run_kept_from_the_captain_goes_with_the_item` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/watches.rs` `a_captain_hears_when_its_pull_request_can_merge_and_when_it_did` | `monitor/watched_tests.blood` "a watcher is told of a merge at once, of anything else once it lasted, and at a lull if it talks with the user", `rules/watched_tests.blood` "each watcher hears of its own pull requests, and one that is over isn't watched any more once that was heard" |
| `clawban-engine/src/notify/tests/watches.rs` `checks_that_flap_are_not_told` | `monitor/watched_tests.blood` "a watcher is told of a merge at once, of anything else once it lasted, and at a lull if it talks with the user" |
| `clawban-engine/src/notify/tests/watches.rs` `watches_of_a_replaced_captain_and_old_ones_end` | `rules/watched_tests.blood` "each watcher hears of its own pull requests, and one that is over isn't watched any more once that was heard" |
| `clawban-engine/src/notify/tests/watches.rs` `a_captain_that_watches_a_cards_pull_request_hears_of_it_once` | `rules/report_tests.blood` "a pull request that somebody watches already isn't told twice" |
| `clawban-engine/src/notify/tests/watches.rs` `a_mission_mates_watch_is_kept_and_told_to_it` | `rules/watched_tests.blood` "each watcher hears of its own pull requests, and one that is over isn't watched any more once that was heard" |
| `clawban-engine/src/notify/tests/watches.rs` `a_hands_off_cards_watch_is_not_told_and_others_are` | `rules/watched_tests.blood` "a hands-off card's pull request is told to nobody until the card is given back" |
| `clawban-engine/src/notify/tests/watches.rs` `hands_off_ends_only_that_cards_watches` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/notify/tests/watches.rs` `a_watch_that_could_not_be_told_is_tried_again_after_a_while` | `monitor/watched_tests.blood` "a watcher is told of a merge at once, of anything else once it lasted, and at a lull if it talks with the user" |
| `clawban-engine/src/sync/suggest.rs` `projects_without_a_board_are_suggested_until_they_are_dismissed` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/suggest.rs` `a_failure_keeps_the_last_ones_and_no_key_clears_them` | `monitor/syncing_tests.blood` "projects to suggest are said when they are others, stay when Linear can't be read, and go with the sign-in". Why Linear couldn't be read isn't said beside them |
| `clawban-engine/src/sync/suggest.rs` `a_new_board_takes_the_workspace_of_the_newest_board_on_the_projects_team` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/suggest.rs` `a_repo_for_rex_is_taken_over_only_while_rex_is_turned_on` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `it_syncs_at_once_then_a_minute_later_and_soon_after_an_edit` | `monitor/linear_tests.blood` "a board syncs at once, then a minute after each pass, and soon after an edit" |
| `clawban-engine/src/sync/tests.rs` `a_pass_that_panics_is_over_and_the_next_one_runs` | `monitor/linear_tests.blood` "a pass that fails is over, says why, and the next one runs when Linear lets it", `monitor/linear_tests.blood` "a pass is over with the last answer, or when none comes for ten minutes". Blood can't catch a trap, so what is tested is a failure, which ends the pass, and changes nobody answers, which end it after ten minutes |
| `clawban-engine/src/sync/tests.rs` `whoever_shows_the_sync_hears_when_it_starts_and_ends` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `a_dry_run_follows_linear_and_writes_down_once_what_it_would_send` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `what_linear_refuses_is_shown_until_the_next_clean_pass` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `a_board_that_cant_be_read_says_why_and_keeps_its_cards` | `monitor/linear_tests.blood` "a pass that fails is over, says why, and the next one runs when Linear lets it", `monitor/linear_tests.blood` "a board is read whole or not at all": without a whole list nothing is said of the issues |
| `clawban-engine/src/sync/tests.rs` `it_leaves_linear_alone_for_as_long_as_linear_asked` | `monitor/linear_tests.blood` "a pass that fails is over, says why, and the next one runs when Linear lets it" |
| `clawban-engine/src/sync/tests.rs` `a_teams_key_is_remembered` | `monitor/syncing_tests.blood` "what a night brings: no timer without a sign-in, a sync that is refused, and the keys of the teams" |
| `clawban-engine/src/sync/tests.rs` `nothing_is_synced_while_linear_isnt_connected` | `monitor/syncing_tests.blood` "what a night brings: no timer without a sign-in, a sync that is refused, and the keys of the teams" |
| `clawban-engine/src/sync/tests.rs` `a_mission_gets_a_milestone_once_and_both_follow_each_others_edits` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync", `monitor/milestones_tests.blood` "a goal or title goes to the side that didn't change it, and nothing is written over a goal changed in Linear" |
| `clawban-engine/src/sync/tests.rs` `a_milestone_deleted_in_linear_turns_its_missions_sync_off_and_says_so` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync" |
| `clawban-engine/src/sync/tests.rs` `a_card_moved_in_linear_goes_to_the_top_and_keeps_moving_by_itself` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `an_issue_follows_the_card_that_refers_to_it` | `rules/issues_tests.blood` "an issue a card refers to follows it to any other column, and nothing else sends anything", `engine/owner_tests.blood` "a card that refers to an issue moves, and its issue follows outside" |
| `clawban-engine/src/sync/tests.rs` `a_move_that_panics_takes_no_other_with_it` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `a_dry_run_moves_no_issue` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `the_days_board_is_made_only_if_wanted_and_then_topped_up` | `monitor/syncing_tests.blood` "the board of the day is asked for if the user wants it or it is there, first after 20 seconds and then every ten minutes", `rules/due_today_tests.blood` "today's board is made once, the most urgent first, and then filled up" |
| `clawban-engine/src/sync/tests.rs` `a_new_days_board_with_instructions_gets_a_captain_through_the_gate` | `rules/due_today_tests.blood` "a captain starts only for a new board with instructions and a place to work": the start is a command of its own, which goes through the engine's gate |
| `clawban-engine/src/sync/tests.rs` `a_new_days_board_takes_over_a_rex_workspace_and_its_models` | `rules/due_today_tests.blood` "a captain starts only for a new board with instructions and a place to work" for the workspace, `rules/due_today_tests.blood` "a board for another day takes what was asked for over the last such board" for the models |
| `clawban-engine/src/sync/tests.rs` `deleted_tickets_are_offered_again_and_no_linear_is_said` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `a_session_linked_to_a_ticket_never_makes_a_second_one` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `a_days_board_that_panics_can_be_asked_for_again` | later: step 6: the pace of Linear, due today and suggestions |
| `clawban-engine/src/sync/tests.rs` `a_days_board_that_panics_by_itself_is_tried_again_at_its_next_time` | `monitor/syncing_tests.blood` "the board of the day is asked for if the user wants it or it is there, first after 20 seconds and then every ten minutes": Blood can't catch a trap, so what is tested is a refusal |
| `clawban-engine/src/crew/errands/tests.rs` `planning_starts_the_missions_mate_and_tells_it_and_the_captain` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `a_captain_keeps_a_mission_whose_mate_cant_start` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `a_captain_keeps_a_mission_whose_mates_start_panics` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `opening_a_tab_hands_an_older_mission_over_once` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `a_failed_handover_is_told_once_and_tried_again_after_a_while` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `how_starting_a_mate_went_goes_with_its_mission` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `that_a_missing_mate_was_told_goes_with_its_mission` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `a_message_a_dry_run_holds_goes_with_its_mission` | `engine/notes_tests.blood` "in a dry run what is owed is held back once, until there is something new in it" |
| `clawban-engine/src/crew/errands/tests.rs` `a_mate_that_comes_too_late_for_its_mission_is_let_go` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `build_notes_go_to_the_missions_mate_and_are_repeated_until_they_got_through` | `engine/missions_tests.blood` "what a mission is owed goes once, also over a restart, and counts as told only once it arrived" |
| `clawban-engine/src/crew/errands/tests.rs` `a_minion_runs_the_checks_where_there_is_one_and_the_captain_without_a_mate` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `a_finished_boards_missions_are_not_polled` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `a_message_for_a_mate_that_cant_be_told_goes_to_the_captain` | `engine/notes_tests.blood` "a message for a mission's mate who can't be told goes to the captain, and what the mission is owed doesn't" |
| `clawban-engine/src/crew/errands/tests.rs` `what_nobody_can_take_now_waits_in_the_outbox` | `engine/outbox_tests.blood` "messages for one seat go in their order, and those that wait go together" |
| `clawban-engine/src/crew/errands/tests.rs` `a_board_without_anybody_to_tell_says_so` | `engine/outbox_tests.blood` "a message goes to whoever has the seat then, and is given up when nobody has it" |
| `clawban-engine/src/crew/errands/tests.rs` `a_request_for_a_review_is_repeated_while_the_plan_waits_for_one` | `engine/notes_tests.blood` "a review is asked for only while the plan waits for that one" |
| `clawban-engine/src/crew/errands/tests.rs` `a_message_that_panics_is_due_again_and_the_next_one_goes_out` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `an_agent_whose_start_panics_is_said_to_have_failed` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `the_user_hears_of_a_question_with_a_way_to_the_mission` | later: step 6: telling coordinators and the user |
| `clawban-engine/src/crew/errands/tests.rs` `taking_a_card_from_its_coordinators_takes_back_what_waits_about_it` | `engine/outbox_tests.blood` "a card that goes hands-off takes back only its own lines, and not what is just being sent" |
| `clawban-engine/src/crew/errands/tests.rs` `an_agent_that_cant_start_is_reported` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `quitting_leaves_what_nobody_was_told_in_the_outbox` | `engine/outbox_tests.blood` "an engine that ends before, during or after a send loses no message and sends none twice" |
| `clawban-engine/src/crew/errands/tests.rs` `a_dry_run_writes_each_act_down_once_and_changes_nothing` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `a_finished_missions_mate_goes_after_a_while_once_it_has_its_mail` | `crew/upkeep_tests.blood` "the mate of a finished mission goes after ten minutes, once it is done, and no other" |
| `clawban-engine/src/crew/errands/tests.rs` `an_open_missions_mate_stays` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/errands/tests.rs` `a_dry_run_lets_a_mate_go_on_paper_once` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `every_prompt_is_filled_in_completely` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `each_role_knows_its_part_of_the_inbox` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `whoever_runs_the_agents_knows_of_subtasks` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_captain_knows_how_missions_run` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `whoever_talks_to_the_user_keeps_it_to_two_sentences` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `version_10_tells_every_role_about_descriptions_and_favorites` | `crew/upkeep_tests.blood` "one version below, a coordinator hears all of its instructions, and at the version or above nothing", `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `each_role_is_told_what_it_is` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `captains_ask_with_a_picker_and_the_minion_never_does` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `captains_brief_the_user_before_a_question` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `captains_put_an_agents_question_to_the_user_and_the_minion_leaves_it_to_them` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `whoever_talks_to_the_user_draws_long_answers` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `both_know_who_an_agents_answer_goes_to` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `only_who_gets_the_boards_events_is_told_of_them` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_captain_asks_when_unsure` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_captain_doesnt_open_with_a_question` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_captain_speaks_through_its_canvases_and_tidies_them` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `linked_canvases_are_named` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_linear_board_is_told_what_syncs_and_which_labels_it_gets` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `the_chosen_number_of_stages_at_once_is_said_everywhere` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `the_users_instructions_come_last` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_new_captain_takes_the_seat_and_knows_the_instructions` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_board_without_a_project_gets_no_captain` | `crew/seats_tests.blood` "no coordinator starts without a place, in the other app, or for a mission that is over" |
| `clawban-engine/src/crew/tests.rs` `a_dry_run_seats_nobody` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `the_minion_starts_first_so_the_captain_knows_of_it` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_minion_that_cant_start_doesnt_keep_the_captain_from_it` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_captain_that_runs_is_told_of_its_new_minion` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_rex_captain_is_let_go_of_only_once_its_successor_runs` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_captain_can_start_in_another_cli_than_the_boards` | `crew/seats_tests.blood` "in Rex a coordinator gets a pane for its seat, in the command line for it" |
| `clawban-engine/src/crew/tests.rs` `an_emptied_seat_lets_go_of_its_rex_pane_and_leaves_a_t3_thread` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_mission_handed_over_is_announced` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `each_coordinator_gets_the_model_the_board_has_for_it` | `crew/seats_tests.blood` "a coordinator starts in the project's folder, under its mark and with the model for its seat" |
| `clawban-engine/src/crew/tests.rs` `a_board_keeps_the_minion_it_has` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_minion_stays_when_the_captain_cant_start` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_mission_mate_is_told_of_its_own_mission_and_no_other` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_mate_that_takes_over_is_told_where_the_mission_stands` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/tests.rs` `a_mission_that_is_gone_gets_no_mate` | `crew/seats_tests.blood` "no coordinator starts without a place, in the other app, or for a mission that is over" |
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
| `clawban-engine/src/crew/upkeep/tests.rs` `a_file_of_restarts_that_breaks_meanwhile_isnt_replaced` | later: step 6: starting and keeping coordinators |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_dry_run_changes_nobody_and_writes_each_thing_down_once` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again", `crew/upkeep_tests.blood` "the mate of a finished mission goes after ten minutes, once it is done, and no other" |
| `clawban-engine/src/crew/upkeep/tests.rs` `what_was_tried_with_a_coordinator_goes_with_its_board` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again" |
| `clawban-engine/src/crew/upkeep/tests.rs` `an_old_captain_is_told_what_changed_once` | `crew/upkeep_tests.blood` "the coordinators of the board that the user opens get a new session once, then hear what changed" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_captain_that_knows_everything_is_told_nothing` | `crew/upkeep_tests.blood` "a captain's thread gets its mark and keeps its name, and nobody fights over it" |
| `clawban-engine/src/crew/upkeep/tests.rs` `the_minion_and_the_captain_are_each_told_what_is_for_them` | `crew/upkeep_tests.blood` "the coordinators of the board that the user opens get a new session once, then hear what changed" |
| `clawban-engine/src/crew/upkeep/tests.rs` `an_update_that_couldnt_be_sent_is_sent_later` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_completed_board_is_told_once_it_is_reopened` | `crew/upkeep_tests.blood` "a message that may have arrived counts as told, and only a sure failure is tried again" |
| `clawban-engine/src/crew/upkeep/tests.rs` `only_the_mates_of_open_missions_hear_of_new_instructions` | `crew/upkeep_tests.blood` "a mission's own mate hears of new instructions, and coordinators in Rex are only measured" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_captains_thread_gets_its_mark_and_isnt_fought_over` | `crew/upkeep_tests.blood` "a captain's thread gets its mark and keeps its name, and nobody fights over it" |
| `clawban-engine/src/crew/upkeep/tests.rs` `a_marked_or_unknown_title_stays_and_so_does_any_without_leave` | `crew/upkeep_tests.blood` "a captain's thread gets its mark and keeps its name, and nobody fights over it" |
| `clawban-engine/src/crew/upkeep/tests.rs` `coordinators_in_rex_are_left_to_rex` | `crew/upkeep_tests.blood` "a mission's own mate hears of new instructions, and coordinators in Rex are only measured" |
| `clawban-engine/src/recycle/gauge.rs` `coordinators_at_work_are_measured_and_news_is_told_once` | `crew/upkeep_tests.blood` "a session is measured while the user sees its board, and only after news of it" |
| `clawban-engine/src/recycle/gauge.rs` `nothing_is_measured_while_nobody_can_see_it_and_once_when_somebody_can` | `crew/upkeep_tests.blood` "a session is measured while the user sees its board, and only after news of it" |
| `clawban-engine/src/recycle/gauge.rs` `a_claude_pane_is_counted_from_the_transcript_its_hook_names` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `a_t3_thread_counts_from_its_last_compaction_that_worked` | `t3/watched_tests.blood` "a chat counts from its last compaction that worked, and an item that grows is counted again" |
| `clawban-engine/src/recycle/tests.rs` `a_t3_message_that_grows_in_place_is_counted_again` | `t3/watched_tests.blood` "a chat counts from its last compaction that worked, and an item that grows is counted again" |
| `clawban-engine/src/recycle/tests.rs` `a_rex_transcript_is_read_again_after_20_kb_or_a_turn` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `a_rex_transcript_of_another_project_is_not_read` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `a_rex_transcript_behind_a_link_is_not_read` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `a_pane_without_a_transcript_is_estimated_from_its_lines` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `sections_go_by_many_names` | `prompts/handoff_tests.blood` "a handoff's sections go by many names, and one with nothing under it is missing" |
| `clawban-engine/src/recycle/tests.rs` `the_session_is_named_near_the_top` | `crew/handoff_tests.blood` "the session that wrote a handoff is named near its top" |
| `clawban-engine/src/recycle/tests.rs` `a_canvas_is_read_as_lines` | `prompts/handoff_tests.blood` "a handoff's sections go by many names, and one with nothing under it is missing" |
| `clawban-engine/src/recycle/tests.rs` `only_a_whole_new_digest_by_the_live_session_will_do` | `crew/handoff_tests.blood` "only a whole new handoff by the session that sits there will do, and else it is asked for one" |
| `clawban-engine/src/recycle/tests.rs` `a_noted_path_outside_the_folder_is_not_read` | `crew/handoff_tests.blood` "a noted handoff counts by where it is: a canvas, the notes of a mission or the board's file, and nowhere else" |
| `clawban-engine/src/recycle/tests.rs` `a_new_session_takes_over_everything_at_once` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `whoever_got_the_seat_meanwhile_keeps_it` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `a_rex_captain_is_retired_only_after_its_successor_has_the_seat` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `a_captain_whose_thread_broke_is_replaced_without_a_handoff_and_leaves_its_watches` | later: step 6: handing a full chat over |
| `clawban-engine/src/recycle/tests.rs` `a_dry_run_keeps_the_old_session` | later: step 6: handing a full chat over |
| `clawban-integrations/src/poller/tests.rs` `works_at_once_then_at_its_interval` | later: step 6: the wait after a failure comes with Linear |
| `clawban-integrations/src/poller/tests.rs` `failures_in_a_row_wait_longer_until_one_works` | later: step 6: the wait after a failure comes with Linear |
| `clawban-integrations/src/poller/tests.rs` `cancelling_wakes_it` | later: step 6: the wait after a failure comes with Linear |
