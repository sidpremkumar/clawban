# Rust tests of the pull requests' screens

Which Blood test covers them; [README](README.md) says how to read this. The rules of the list have their rows in
[rules-pages.md](rules-pages.md), and a description's in [github.md](github.md).

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/prs/goldens.rs` `the_open_ones` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `all_of_them` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `which_to_review` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `one_under_the_pointer` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `a_repo_without_open_ones` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `a_search_without_a_match` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `being_read` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `without_gh` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `signed_out_of_gh` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `out_of_requests` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `offline` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/goldens.rs` `refused` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/prs/tests.rs` `only_open_and_draft_prs_are_reviewable` | `screens/review/list_tests.blood` "review opens the only one, or lets the user choose among those that are open" |
| `mac/src/screens/prs/tests.rs` `github_state_wins_over_the_runtimes` | `rules/search_tests.blood` "a board lists its cards' pull requests once, and a review board what was found, by repo" |
| `mac/src/screens/prs/tests.rs` `the_most_urgent_comes_first` | `screens/review/list_tests.blood` "the most urgent of a repository comes first, those of the boards before the others, and one with nothing to show says so" |
| `mac/src/screens/prs/tests.rs` `without_prs_there_is_nothing_to_review` | `screens/review/list_tests.blood` "review opens the only one, or lets the user choose among those that are open" |
| `mac/src/screens/prs/tests.rs` `the_review_buttons_label_and_help` | `screens/review/list_tests.blood` "review opens the only one, or lets the user choose among those that are open". Its tooltip doesn't say where one opens: the screen leaves that to the window |
| `mac/src/screens/prs/tests.rs` `an_open_pr_shows_checks_and_review` | `screens/pulls/pulls_tests.blood` "all there is to say of one: its state, checks, review, how it merges, its size and when it was merged" |
| `mac/src/screens/prs/tests.rs` `a_merged_pr_drops_checks_and_review` | `screens/pulls/pulls_tests.blood` "all there is to say of one: its state, checks, review, how it merges, its size and when it was merged" |
| `mac/src/screens/prs/tests.rs` `conflicts_and_auto_merge_show` | `screens/pulls/pulls_tests.blood` "all there is to say of one: its state, checks, review, how it merges, its size and when it was merged" |
| `mac/src/screens/prs/tests.rs` `the_footer_shows_the_size_of_the_change` | `screens/pulls/pulls_tests.blood` "all there is to say of one: its state, checks, review, how it merges, its size and when it was merged" |
| `mac/src/screens/prs/tests.rs` `each_repo_is_read_once_and_then_the_cards_own` | `engine/reads_tests.blood` "the open pull requests are read by repository, then those of cards, and nothing more once that is no use" |
| `mac/src/screens/prs/tests.rs` `each_way_github_fails_has_its_own_name_and_ends_the_reading` | `screens/review/list_tests.blood` "it says that it reads, why it can't, and that there are none, and keeps what it knew". The words for each way come from `github` |
| `mac/src/screens/prs/tests.rs` `what_couldnt_be_read_again_is_kept` | `screens/review/list_tests.blood` "it says that it reads, why it can't, and that there are none, and keeps what it knew", `engine/reads_tests.blood` "the list of all pull requests is good for two minutes, keeps what can't be read again, and says when one changed" |
| `mac/src/screens/prs/tests.rs` `a_time_is_written_as_a_clock_has_it` | `screens/review/list_tests.blood` "a time is written as a clock has it" |
| `mac/src/screens/prs/tests.rs` `a_press_and_return_open_one_by_the_settings` | `screens/review/list_tests.blood` "the keyboard goes through the rows, opens one, and copies its link". The window opens it by the settings |
| `mac/src/screens/prs/tests.rs` `the_tabs_and_the_search_narrow_it` | `screens/review/list_tests.blood` "the most urgent of a repository comes first, those of the boards before the others, and one with nothing to show says so", `screens/review/list_tests.blood` "every word of the search has to be in the number, title, repository, branch or address" |
| `mac/src/screens/prs/tests.rs` `review_offers_a_choice_and_opens_all` | `screens/review/list_tests.blood` "review opens the only one, or lets the user choose among those that are open" |
| `mac/src/screens/prs/tests.rs` `a_card_shows_while_the_pointer_rests_on_a_row` | `screens/review/list_tests.blood` "one the pointer rests on says all there is to say", `screens/pulls/pulls_tests.blood` "all there is to say of one: its state, checks, review, how it merges, its size and when it was merged" |
| `mac/src/screens/prs/tests.rs` `a_rows_card_opens_on_its_board` | `screens/review/list_tests.blood` "the keyboard goes through the rows, opens one, and copies its link" |
| `mac/src/screens/prs/tests.rs` `a_right_click_offers_what_swifts_menu_does` | `screens/review/list_tests.blood` "a right click offers what can be done with one, and an address that isn't GitHub's or the web's less" |
| `mac/src/screens/prs/tests.rs` `hundreds_are_shown_a_few_at_a_time` | `screens/review/list_tests.blood` "of hundreds only those near the view are drawn, and what is read again keeps the place" |
| `mac/src/screens/prs/tests.rs` `the_rows_are_these_in_this_order` | `screens/review/list_tests.blood` "the most urgent of a repository comes first, those of the boards before the others, and one with nothing to show says so" |
| `mac/src/screens/prs/tests.rs` `a_redraw_lists_nothing_again` | `screens/review/list_tests.blood` "of hundreds only those near the view are drawn, and what is read again keeps the place" |
| `mac/src/screens/prs/tests.rs` `a_row_shows_what_changed_behind_it` | `screens/review/list_tests.blood` "of hundreds only those near the view are drawn, and what is read again keeps the place" |
| `mac/src/screens/prs/tests.rs` `a_pause_holds_reading_back_until_the_user_asks` | `screens/review/list_tests.blood` "Refresh asks GitHub once until it answered, also where the list couldn't be read", `engine/reads_tests.blood` "Refresh has the lists read anew at the next look, asks nothing more while one is being read, and is the app's alone" |
| `mac/src/screens/prs/tests.rs` `all_of_it_is_reached_and_named` | `screens/review/list_tests.blood` "the most urgent of a repository comes first, those of the boards before the others, and one with nothing to show says so", `screens/review/list_tests.blood` "the keyboard goes through the rows, opens one, and copies its link" |
| `mac/src/screens/prs/tests.rs` `the_menu_has_the_repos_labels_with_a_check_on_its_own` | `screens/review/list_tests.blood` "a pull request's labels go on and off with one press each, and only once GitHub answered the last one", `mac/pulls_tests.blood` "the labels of one in the list are read while they are open, and a change goes to the engine as the user's" |
| `mac/src/screens/prs/tests.rs` `picking_a_label_is_a_dry_run_without_leave` | `screens/review/list_tests.blood` "a pull request's labels go on and off with one press each, and only once GitHub answered the last one", `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `mac/src/screens/prs/tests.rs` `with_leave_a_label_goes_on_and_off_once_each` | `screens/review/list_tests.blood` "a pull request's labels go on and off with one press each, and only once GitHub answered the last one" |
| `mac/src/screens/pr_review/goldens.rs` `one_on_show` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `its_checks` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `its_files` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `its_files_beside_the_chat` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `a_comment_on_lines` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `ending_a_review` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `own_buttons_in_a_menu` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `own_buttons_in_the_bar` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `the_chat` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `a_merge_to_confirm` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `adding_one` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `its_settings` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `being_read` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `an_empty_queue` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `offline` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `one_that_cant_be_read` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `files_that_cant_be_read` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `a_diff_too_large` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/goldens.rs` `an_action_that_failed` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/pr_review/tests.rs` `it_lays_out_with_its_queue_and_the_first_one` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `a_review_board_can_show_its_cards_instead` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `the_switch_goes_to_the_cards_and_back` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `each_state_says_what_is_wrong` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `trying_again_reads_what_failed` | `mac/pulls_tests.blood` "why the list or a page can't be read stands in its place, and Try Again reads it anew". A page brings its files along, so they have no button of their own |
| `mac/src/screens/pr_review/tests.rs` `a_long_diff_shows_more_when_asked` | `screens/review/files_tests.blood` "of a very long diff only what is near the view is drawn, and what is read again keeps the place". All its lines are there at once, so there is no button for more |
| `mac/src/screens/pr_review/tests.rs` `what_was_read_stays_when_the_next_read_fails` | `screens/review/page_tests.blood` "it says why it can't be read, and keeps what it knew" |
| `mac/src/screens/pr_review/tests.rs` `the_arrows_go_through_the_queue_and_mark_it_seen` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `the_files_go_above_a_diff_without_room_beside_it` | `screens/review/files_tests.blood` "without room beside it the tree goes above the diffs, and a page without files says so" |
| `mac/src/screens/pr_review/tests.rs` `the_plain_scene_shows_a_review_board` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `return_keeps_the_tab_on_show` | later: step 8: the queue of a review board, from which Return goes to the page |
| `mac/src/screens/pr_review/tests.rs` `the_bridge_takes_the_keyboard_from_a_field` | not needed: the Bridge isn't laid over a page here. It is a place of its own, which ends the page's fields with it |
| `mac/src/screens/pr_review/tests.rs` `the_search_narrows_the_queue` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `hiding_one_takes_it_out_and_adding_it_brings_it_back` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `a_repo_is_put_first_and_hidden` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `a_command_press_names_it_in_the_chat` | `screens/review/beside_tests.blood` "a press with Command names a file, lines, a comment and a check in the chat, and a place in an answer shows its line", `mac/pulls_tests.blood` "a place named in the chat leads to its line, and what is named with Command goes into its box" |
| `mac/src/screens/pr_review/tests.rs` `lines_are_picked_and_commented_with_the_keyboard` | `screens/review/lines_tests.blood` "a comment on lines is written, kept for the review and sent with the keyboard alone", and "the arrows go along the lines that can be written about, and Shift takes more of one part" |
| `mac/src/screens/pr_review/tests.rs` `a_file_is_marked_viewed_from_the_tree` | later: step 8: the queue of a review board, which keeps what was viewed |
| `mac/src/screens/pr_review/tests.rs` `a_place_in_an_answer_leads_to_its_line` | `screens/review/beside_tests.blood` "a press with Command names a file, lines, a comment and a check in the chat, and a place in an answer shows its line", `mac/pulls_tests.blood` "a place named in the chat leads to its line, and what is named with Command goes into its box" |
| `mac/src/screens/pr_review/tests.rs` `a_ticket_in_a_description_opens_where_the_user_has_them_open` | later: step 8: the window sends a link to Linear where the settings say |
| `mac/src/screens/pr_review/tests.rs` `another_pull_request_opens_at_its_top` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests.rs` `without_live_nothing_is_posted_and_nothing_runs` | `screens/review/acts_tests.blood` "a comment goes out once, by its button or ⌘Return, and its words stay until GitHub has them", `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `mac/src/screens/pr_review/tests.rs` `approving_shows_the_dry_run_notice` | `screens/review/lines_tests.blood` "an approval in a dry run says so and keeps its words, and its choices fit a narrow page" |
| `mac/src/screens/pr_review/tests.rs` `the_choices_of_a_review_fit_a_narrow_pane` | `screens/review/lines_tests.blood` "an approval in a dry run says so and keeps its words, and its choices fit a narrow page" |
| `mac/src/screens/pr_review/tests.rs` `a_button_of_the_users_shows_the_dry_run_notice` | `screens/review/people_tests.blood` "a button of the user's runs once for each press, and what it printed stays until it is dismissed", `engine/doing_tests.blood` "the user's own button runs the command that the settings have now, once, and whoever pressed hears what it printed" |
| `mac/src/screens/pr_review/tests.rs` `merging_takes_two_presses` | `screens/review/merge_tests.blood` "merging takes a press on Merge and one on what it then says, and goes out once at the commit that was on show", "a merge that GitHub refused, or of which nobody knows, says so and isn't sent again by itself" |
| `mac/src/screens/pr_review/tests.rs` `every_act_is_sent_once_with_leave` | `rules/guard_tests.blood` "whatever is done to a pull request is the user's alone, but for the labels that Clawban adds", `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `mac/src/screens/pr_review/tests.rs` `every_act_goes_through_the_gate` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `mac/src/screens/pr_review/tests.rs` `without_the_services_nothing_is_sent` | `screens/review/acts_tests.blood` "a comment goes out once, by its button or ⌘Return, and its words stay until GitHub has them" |
| `mac/src/screens/pr_review/tests.rs` `a_failed_review_keeps_the_comments_and_a_sent_one_clears_them` | `screens/review/lines_tests.blood` "comments wait under their lines and go out as one review, which stays until GitHub has it" |
| `mac/src/screens/pr_review/tests.rs` `how_a_command_ended_is_shown` | `screens/review/people_tests.blood` "a button of the user's runs once for each press, and what it printed stays until it is dismissed" |
| `mac/src/screens/pr_review/tests.rs` `a_command_gets_the_pull_requests_values_as_variables` | `github/acts_tests.blood` "a command of the user's gets the values as variables, and says how it went" |
| `mac/src/screens/pr_review/tests.rs` `this_screen_sends_and_runs_nothing_itself` | not needed: the package `screens.review` depends on nothing that reaches GitHub or runs a program, which `blood check` holds it to. What it wants done goes out as `Wish.Do` |
| `mac/src/screens/pr_review/tests.rs` `command_return_sends_the_review_from_its_choices_too` | `screens/review/lines_tests.blood` "an approval needs no words, anything else does, and nobody approves their own" |
| `mac/src/screens/pr_review/tests.rs` `command_return_sends_each_comment_from_its_buttons_too` | `screens/review/acts_tests.blood` "⌘Return sends from the form's buttons too, and from nowhere else on the page", for a comment and a reply. `screens/review/lines_tests.blood` "a comment on lines is written, kept for the review and sent with the keyboard alone" for one on lines |
| `mac/src/screens/pr_review/tests.rs` `a_buddy_is_named_and_started_as_a_dry_run` | `screens/review/beside_tests.blood` "a new buddy needs a face and a name, is told that it reviews nothing yet, and its sheet stays with its board", `engine/reviewing_tests.blood` "a dry run starts no chat, keeps none, and says so to whoever pressed" |
| `mac/src/screens/pr_review/tests.rs` `a_command_that_feeds_a_second_shell_is_pointed_out` | later: step 8: the settings of a review board |
| `mac/src/screens/pr_review/tests.rs` `a_bot_added_by_hand_can_be_taken_out` | later: step 8: the settings of a review board |
| `mac/src/screens/pr_review/tests.rs` `the_settings_save_the_searches_and_the_buttons` | later: step 8: the settings of a review board |
| `mac/src/screens/pr_review/tests.rs` `a_board_stops_being_for_reviews_after_a_second_question` | later: step 8: the settings of a review board |
| `mac/src/screens/pr_review/tests.rs` `escape_closes_a_sheet` | later: step 8: the settings of a review board |
| `mac/src/screens/pr_review/tests.rs` `tab_reaches_every_control` | later: step 8: with its pictures, at the end of the step |
| `mac/src/screens/pr_review/tests.rs` `someone_is_asked_for_a_review_by_keyboard` | `screens/review/people_tests.blood` "somebody is asked for a review with the keyboard alone, once, and only who can be asked is listed", `screens/review/people_tests.blood` "a login that isn't in the list is asked when it is typed, also while GitHub doesn't say who there is" |
| `mac/src/screens/pr_review/tests/chat.rs` `starting_a_chat_goes_through_the_gate` | `engine/reviewing_tests.blood` "a dry run starts no chat, keeps none, and says so to whoever pressed", `engine/reviewing_tests.blood` "a chat is only about the board's repositories, and has a captain's model, a title and nothing but the user's words" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_chat_that_starts_late_stays_on_the_board_it_was_asked_on` | `screens/review/beside_tests.blood` "what is typed beside a question that was pressed goes into the chat's box, and what is typed about another pull request stays with it", `engine/reviewing_tests.blood` "one press starts one chat, however often it comes, and the chat has its thread once it is there" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_start_is_only_under_way_on_its_own_board_and_pull_request` | `screens/review/beside_tests.blood` "nothing starts before the user presses, one press starts one chat, and a failure stands there with the question kept", `screens/review/beside_tests.blood` "what is typed beside a question that was pressed goes into the chat's box, and what is typed about another pull request stays with it" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_buddy_that_starts_late_stays_on_the_board_it_was_asked_on` | `screens/review/beside_tests.blood` "a new buddy needs a face and a name, is told that it reviews nothing yet, and its sheet stays with its board" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_review_sheet_stays_with_its_board` | `screens/review/beside_tests.blood` "a new buddy needs a face and a name, is told that it reviews nothing yet, and its sheet stays with its board". For the sheet of a new buddy; the settings of a review board have theirs with the queue |
| `mac/src/screens/pr_review/tests/chat.rs` `a_message_goes_to_the_chat_on_show` | `mac/pulls_tests.blood` "a message goes to the chat on show, and the page's own words are another matter", `screens/review/beside_tests.blood` "a buddy goes along to the next pull request, and brings one in only when the user says so" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_command_press_writes_in_the_chat_on_show` | `mac/pulls_tests.blood` "a place named in the chat leads to its line, and what is named with Command goes into its box". The list has no such press while the chat is beside it: a press on a row goes there |
| `mac/src/screens/pr_review/tests/chat.rs` `a_command_press_on_another_board_names_its_captain` | `mac/pulls_tests.blood` "a press with Command on another board names it in the chat, and not the board of the chat itself", `sidebar/sidebar_tests.blood` "a press with Command names a board only while a chat wants it, and else goes there". It names the board, whose captain the agent asks by it. A link pressed so is still to come: step 8 |
| `mac/src/screens/pr_review/tests/chat.rs` `a_command_press_opens_the_board_when_no_review_chat_is_on_show` | `sidebar/sidebar_tests.blood` "a press with Command names a board only while a chat wants it, and else goes there", `mac/pulls_tests.blood` "a press with Command on another board names it in the chat, and not the board of the chat itself" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_chat_that_is_lost_starts_again_through_the_gate` | `screens/review/beside_tests.blood` "a chat whose thread is gone starts again at the user's press, with the message that couldn't be sent", `mac/pulls_tests.blood` "a chat whose thread is gone starts again with what is in its box, and the rest goes along", `engine/reviewing_tests.blood` "a lost chat starts again only when T3 itself says that its thread is gone" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_chat_does_not_start_again_without_its_project_or_pull_request` | `screens/review/beside_tests.blood` "without a review board or its project no chat can begin, and it says what to do", `screens/review/beside_tests.blood` "a chat whose thread is gone starts again at the user's press, with the message that couldn't be sent" |
| `mac/src/screens/pr_review/tests/chat.rs` `two_chats_beside_each_other_are_both_kept_up` | not needed: the window shows one chat at a time, so the chat beside the page is there where no captain's panel is |
| `mac/src/screens/pr_review/tests/chat.rs` `two_chats_beside_each_other_keep_their_rows_of_the_same_id` | not needed: the window shows one chat at a time, so the chat beside the page is there where no captain's panel is |
| `mac/src/screens/pr_review/tests/chat.rs` `the_keyboard_goes_to_the_chat_that_is_written_in` | not needed: the window shows one chat at a time, so the chat beside the page is there where no captain's panel is |
| `mac/src/screens/pr_review/tests/chat.rs` `escape_in_a_review_chat_goes_to_the_list_and_leaves_the_captains_panel` | `mac/pulls_tests.blood` "Escape in the chat's box goes back to the page, and leaves the chat" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_place_named_in_a_review_chat_leads_to_its_line` | `mac/pulls_tests.blood` "a place named in the chat leads to its line, and what is named with Command goes into its box" |
| `mac/src/screens/pr_review/tests/chat.rs` `a_command_press_on_a_link_in_a_review_chat_names_it_there` | later: step 8: a press with Command on a link in the chat |
| `mac/src/screens/pr_review/tests/chat.rs` `the_demo_has_words_in_a_review_chat` | later: step 8: the made-up boards of `--demo` |
| `mac/src/screens/pr_review/tests/chat.rs` `the_model_menus_of_two_chats_open_at_their_own_buttons` | not needed: the window shows one chat at a time, so the chat beside the page is there where no captain's panel is |
| `mac/src/screens/pr_review/tests/chat.rs` `files_that_are_read_late_open_as_on_the_board_they_were_asked_on` | later: step 8: the queue of a review board, which keeps what was viewed |
| `mac/src/screens/pr_review/tests/diff_keys.rs` `the_arrow_keys_share_the_diff` | `screens/review/lines_tests.blood` "the arrows go along the lines that can be written about, and Shift takes more of one part", for where each key goes. Blood keeps a diff's lines in one place, which no key press copies |
| `mac/src/screens/pr_review/tests/drafts.rs` `what_is_written_about_a_pull_request_is_a_draft` | `mac/pulls_tests.blood` "a page with unsent words asks before the app quits, and they are there at the next start", `screens/review/people_tests.blood` "what was written comes back after a fault, with what nobody knows about, and nothing goes out by itself" |
| `mac/src/screens/pr_review/tests/drafts.rs` `a_question_is_a_draft_while_its_board_is_there` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/drafts.rs` `a_comment_goes_with_its_deleted_board` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/drafts.rs` `a_comment_goes_when_its_board_stops_being_for_reviews` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/drafts.rs` `a_comment_on_a_living_review_board_is_kept_and_holds_an_update_back` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/drafts.rs` `a_comment_on_a_pull_request_of_two_boards_lives_as_long_as_either` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/drafts.rs` `a_board_that_stops_being_for_reviews_forgets_its_sheet_and_questions` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/drafts.rs` `one_that_left_the_queue_is_let_go_of_with_its_diffs` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/drafts.rs` `what_the_user_wrote_is_never_let_go_of` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/drafts.rs` `a_deleted_board_takes_its_queue_and_pull_requests_with_it` | later: step 8: what the user has begun to write about a pull request |
| `mac/src/screens/pr_review/tests/hidden.rs` `an_hour_hidden_asks_nothing_and_showing_reads_the_queue_and_the_open_one_once` | later: step 8: a review board that is out of sight |
| `mac/src/screens/pr_review/tests/hidden.rs` `a_moment_hidden_reads_nothing_early_and_keeps_the_pace` | later: step 8: a review board that is out of sight |
| `mac/src/screens/pr_review/tests/hidden.rs` `what_changes_meanwhile_is_read_when_it_can_be_seen` | later: step 8: a review board that is out of sight |
| `mac/src/screens/pr_review/tests/lists.rs` `the_queue_is_this_in_this_order` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/lists.rs` `a_redraw_makes_no_queue_again` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/lists.rs` `a_redraw_looks_for_no_first_pull_request_again` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/lists.rs` `a_row_shows_what_changed_behind_it` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/lists.rs` `a_dragged_repo_marks_only_where_it_lands` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/lists.rs` `a_redraw_builds_no_tree_of_files_again` | `screens/review/files_tests.blood` "files stand in their folders, folders first, and a folder with nothing but one folder shares its row". The tree is built when the page, a fold or the filter changes, never by drawing |
| `mac/src/screens/pr_review/tests/lists.rs` `a_folder_counts_the_files_that_are_viewed` | later: step 8: the queue of a review board, which keeps what was viewed |
| `mac/src/screens/pr_review/tests/rules.rs` `a_board_without_a_review_reads_back` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `a_boards_cards_seed_the_queue` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `an_answer_points_at_lines` | `screens/review/beside_tests.blood` "what is named in the chat, and the place that an answer names" |
| `mac/src/screens/pr_review/tests/rules.rs` `what_is_named_in_the_chat` | `screens/review/beside_tests.blood` "what is named in the chat, and the place that an answer names" |
| `mac/src/screens/pr_review/tests/rules.rs` `a_buddy_reads_back_with_what_it_was_told` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `an_older_config_has_no_buddies` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `a_buddy_is_told_its_name_and_reviews_nothing` | `screens/review/beside_tests.blood` "the first message says what the pull request is, that nothing is to be changed, and ends with the question" |
| `mac/src/screens/pr_review/tests/rules.rs` `a_review_chat_is_told_how_to_ask_a_captain_or_a_mate` | `screens/review/beside_tests.blood` "the first message says what the pull request is, that nothing is to be changed, and ends with the question" |
| `mac/src/screens/pr_review/tests/rules.rs` `own_ones_stay_out_unless_pinned_or_asked_for` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `hidden_ones_leave_the_queue` | `rules/search_tests.blood` "a board lists its cards' pull requests once, and a review board what was found, by repo" |
| `mac/src/screens/pr_review/tests/rules.rs` `the_presets_searches` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `it_has_a_chat_of_its_own_or_a_buddys` | `screens/review/beside_tests.blood` "a buddy goes along to the next pull request, and brings one in only when the user says so", `mac/pulls_tests.blood` "the chat stands beside the page once the user wants it, and starts with one press" |
| `mac/src/screens/pr_review/tests/rules.rs` `merged_and_closed_ones_never_show` | `rules/search_tests.blood` "a board lists its cards' pull requests once, and a review board what was found, by repo" |
| `mac/src/screens/pr_review/tests/rules.rs` `the_users_repos_come_first_then_a_to_z` | `rules/search_tests.blood` "a board lists its cards' pull requests once, and a review board what was found, by repo" |
| `mac/src/screens/pr_review/tests/rules.rs` `a_dragged_repo_lands_above_the_target` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `what_changed_since_it_was_seen_is_flagged` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `a_retired_buddy_is_kept` | `screens/review/beside_tests.blood` "the menu says whose chats there are, and what forgets one here", `rules/crew_tests.blood` "a chat that came is refused when another took its place, and forgetting one deletes nothing else" |
| `mac/src/screens/pr_review/tests/rules.rs` `folds_and_order_read_back` | later: step 8: the queue of a review board |
| `mac/src/screens/pr_review/tests/rules.rs` `the_shared_buttons_win_over_the_boards` | `screens/review/people_tests.blood` "the user's list of buttons wins over a board's, also an empty one" |
| `mac/src/screens/pr_review/tests/rules.rs` `how_long_ago` | `screens/review/page_tests.blood` "branches, times and sums are said short" |
| `mac/src/screens/pr_review/tests/rules.rs` `one_button_leads` | `screens/review/merge_tests.blood` "one button stands out: a review that was begun, or else merging once nothing is missing" |
| `mac/src/screens/pr_review/tests/rules.rs` `reviewers_are_counted_and_states_are_named` | `screens/review/page_tests.blood` "branches, times and sums are said short", `screens/review/list_tests.blood` "the most urgent of a repository comes first, those of the boards before the others, and one with nothing to show says so" |
| `mac/src/screens/pr_review/tests/rules.rs` `a_labels_colour_can_be_read_on_every_theme` | `screens/pulls/pulls_tests.blood` "a label's colour can be read on every theme" |
| `mac/src/screens/pr_review/tests/rules.rs` `the_bar_shows_as_many_own_buttons_as_fit` | `screens/review/people_tests.blood` "as many of the user's buttons as fit stand beside each other, and the others under them" |
