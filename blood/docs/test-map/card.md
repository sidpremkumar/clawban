# The card's page

The words for a day are in `board.md`, and what a sync or a rule does to a card in `rules-cards.md`.

## The page

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/card/tests.rs` `an_answer_given_in_the_panel_reaches_the_agent_once_and_shows_in_the_bridge` | `screens/card/agent_tests.blood` "a request is answered on the page, once" |
| `mac/src/screens/card/tests.rs` `a_dry_run_says_what_it_would_have_sent` | `engine/doing_tests.blood` "whatever the user asks for that ends as a dry run is refused, unless the board has changed", `kit/parts/toast_tests.blood` "a dry run says what would have happened, once". One rule for every screen |
| `mac/src/screens/card/tests.rs` `a_dry_run_says_which_pane_it_would_have_let_go_of` | `engine/doing_tests.blood` "whatever the user asks for that ends as a dry run is refused, unless the board has changed", `kit/parts/toast_tests.blood` "a dry run says what would have happened, once". One rule for every screen |
| `mac/src/screens/card/tests.rs` `what_is_typed_and_picked_under_start_options_starts_the_agent` | `screens/card/start_tests.blood` "what is typed and picked under the start options starts the agent" |
| `mac/src/screens/card/tests.rs` `a_pane_whose_worktree_has_forks_is_settled_when_the_forks_may_stay` | `engine/doing_tests.blood` "forks stay only at the user's own word, and nobody else's removal goes past them"; the buttons in `screens/card/agent_tests.blood` |
| `mac/src/screens/card/tests.rs` `an_agent_is_settled_or_detached_once` | `screens/card/card_tests.blood` "an agent is let go of once" |
| `mac/src/screens/card/tests.rs` `the_menu_has_swifts_entries_in_its_order` | `screens/card/card_tests.blood` "the menu offers what fits the card" |
| `mac/src/screens/card/tests.rs` `a_panes_menu_speaks_of_panes` | `screens/card/card_tests.blood` "the menu offers what fits the card" |
| `mac/src/screens/card/tests.rs` `the_title_and_notes_are_saved_once_the_typing_rests` | `screens/card/card_tests.blood` "the title and the notes are saved once the typing rests" |
| `mac/src/screens/card/tests.rs` `ten_keys_in_the_notes_are_one_edit` | `screens/card/card_tests.blood` "the title and the notes are saved once the typing rests" |
| `mac/src/screens/card/tests.rs` `what_was_just_typed_is_saved_when_the_notes_are_left` | `screens/card/card_tests.blood` "what was just typed is saved before anything could take it away". The window calls `Screen.save` before its own commands and before it quits |
| `mac/src/screens/card/tests.rs` `what_was_just_typed_is_saved_when_the_card_is_put_away` | `screens/card/card_tests.blood` "what was just typed is saved before anything could take it away" |
| `mac/src/screens/card/tests.rs` `notes_an_agent_wrote_meanwhile_are_kept_when_nothing_was_typed_since` | `screens/card/card_tests.blood` "notes an agent wrote come in, but not over what the user types" |
| `mac/src/screens/card/tests.rs` `what_was_typed_for_a_card_that_is_deleted_is_dropped` | `screens/card/card_tests.blood` "what was just typed is saved before anything could take it away" |
| `mac/src/screens/card/tests.rs` `a_due_date_is_set_picked_and_removed` | `screens/card/card_tests.blood` "a due date is set, picked and removed", `kit/parts/calendar_tests.blood` "the keys go from day to day, and the month goes along" |
| `mac/src/screens/card/tests.rs` `the_column_and_priority_change_from_their_menus` | `screens/card/card_tests.blood` "the column and the priority change from their menus" |
| `mac/src/screens/card/tests.rs` `many_pull_requests_are_filtered_and_built_a_piece_at_a_time` | `screens/card/agent_tests.blood` "five hundred pull requests are searched and filtered, and only those in sight are built" |
| `mac/src/screens/card/tests.rs` `the_cards_pull_requests_are_these_in_this_order` | `screens/card/agent_tests.blood` "the pull requests are listed by urgency, opened and copied" |
| `mac/src/screens/card/tests.rs` `a_redraw_lists_no_pull_requests_again` | `screens/card/agent_tests.blood` "five hundred pull requests are searched and filtered, and only those in sight are built" |
| `mac/src/screens/card/tests.rs` `five_hundred_pull_requests_are_no_taller_than_ten` | `screens/card/agent_tests.blood` "five hundred pull requests are searched and filtered, and only those in sight are built" |
| `mac/src/screens/card/tests.rs` `auto_move_is_offered_when_the_cards_own_project_has_it` | `screens/card/card_tests.blood` "the menu offers what fits the card" |
| `mac/src/screens/card/tests.rs` `a_pane_waits_without_saying_for_what_and_a_thread_does_not` | `screens/card/agent_tests.blood` "one button is the main one", "the main button has the keyboard, and Return presses it" |
| `mac/src/screens/card/tests.rs` `a_stuck_loop_is_reset_by_its_button_and_from_the_keyboard` | `screens/card/agent_tests.blood` "a stuck loop is reset by its button and from the keyboard, before the request under it" |
| `mac/src/screens/card/tests.rs` `the_filled_button_has_the_keyboard_and_escape_closes_the_card` | `screens/card/agent_tests.blood` "the main button has the keyboard, and Return presses it", `screens/card/card_tests.blood` "a due date is set, picked and removed" |
| `mac/src/screens/card/tests.rs` `a_card_for_rex_gets_a_repo_before_it_starts` | `screens/card/start_tests.blood` "a card goes to Rex or T3 as the user picks, and a folder becomes a repository first" |
| `mac/src/screens/card/tests.rs` `everything_in_the_panel_is_reached_with_tab_and_has_a_name` | `screens/card/card_tests.blood` "everything on the page is reached with Tab and has a name". What later parts of the page add comes with them |

## Its main button and starting an agent

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/card/cta.rs` `one_button_is_the_main_one` | `screens/card/agent_tests.blood` "one button is the main one" |
| `mac/src/screens/card/cta.rs` `a_pane_that_is_gone_has_nothing_to_open` | `screens/card/agent_tests.blood` "one button is the main one", "a pane that failed is started again, and one that is gone is let go of" |
| `mac/src/screens/card/cta.rs` `a_refusal_over_forks_is_told_from_others` | `engine/doing_tests.blood` "forks stay only at the user's own word, and nobody else's removal goes past them"; the buttons in `screens/card/agent_tests.blood` |
| `mac/src/screens/card/start_tests.rs` `the_agent_starts_with_the_model_and_reasoning_that_are_picked` | `screens/card/start_tests.blood` "an agent starts with the model and the thinking that are picked", `screens/pick/start_tests.blood` |
| `mac/src/screens/card/start_tests.rs` `the_ticket_is_the_prompt_unless_the_user_says_otherwise` | `screens/card/start_tests.blood` "the ticket is the prompt unless the user says otherwise, and one that can't be read starts nothing". The engine reads the ticket: `engine/agents_tests.blood` |
| `mac/src/screens/card/start_tests.rs` `a_ticket_that_cannot_be_fetched_starts_nothing` | `screens/card/start_tests.blood` "the ticket is the prompt unless the user says otherwise, and one that can't be read starts nothing" |
| `mac/src/screens/card/start_tests.rs` `a_ticket_is_no_prompt_without_linear` | `screens/card/start_tests.blood` "the ticket is the prompt unless the user says otherwise, and one that can't be read starts nothing" |
| `mac/src/screens/card/start_tests.rs` `a_card_gets_a_t3_project_before_it_starts` | `screens/card/start_tests.blood` "a card gets a project of T3's before its agent starts" |
| `mac/src/screens/card/start_tests.rs` `a_card_goes_to_rex_or_t3_as_the_user_picks` | `screens/card/start_tests.blood` "a card goes to Rex or T3 as the user picks, and a folder becomes a repository first" |
| `mac/src/screens/card/start_tests.rs` `a_mac_without_t3_says_so` | `screens/card/start_tests.blood` "a Mac without T3 says so, and one with only Rex starts in Rex" |
| `mac/src/screens/card/start_tests.rs` `every_choice_is_reached_with_tab_and_has_a_name` | `screens/card/start_tests.blood` "every choice for a start is reached with Tab and has a name" |
| `mac/src/screens/card/start_tests.rs` `a_start_from_a_ticket_says_that_the_keys_cannot_be_read` | `screens/card/start_tests.blood` "the ticket is the prompt unless the user says otherwise, and one that can't be read starts nothing" |
| `mac/src/screens/card/start_tests.rs` `a_folder_dialog_that_fails_says_so_only_on_the_card_that_asked` | `screens/card/start_tests.blood` "a folder that comes to nothing says so only on the card that asked" |
| `mac/src/screens/card/start_tests.rs` `a_cards_words_are_a_draft_until_they_are_saved_or_its_agent_starts` | `screens/card/start_tests.blood` "words for an agent are a draft until it starts", `screens/card/card_tests.blood` "the title and the notes are saved once the typing rests" |

## Its sheets

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/card/labels/tests.rs` `a_cards_own_labels_replace_the_boards_until_they_are_taken_back` | `screens/card/sheets_tests.blood` "a card's own labels replace the board's until they are taken back" |
| `mac/src/screens/card/labels/tests.rs` `saving_in_a_dry_run_says_which_labels_github_would_have_got` | `engine/doing_tests.blood` "whatever the user asks for that ends as a dry run is refused, unless the board has changed", `kit/parts/toast_tests.blood` "a dry run says what would have happened, once". One rule for every screen |
| `mac/src/screens/card/labels/tests.rs` `the_names_are_typed_when_gh_is_signed_out` | `screens/card/sheets_tests.blood` "a card can go without the board's labels, and one without a repository has their names typed", `screens/pick/labels_tests.blood` "names are typed where there is no list, and it is asked for again" |
| `mac/src/screens/card/labels/tests.rs` `labels_that_could_not_be_read_are_asked_for_again` | `screens/card/sheets_tests.blood` "a card can go without the board's labels, and one without a repository has their names typed", `screens/pick/labels_tests.blood` "names are typed where there is no list, and it is asked for again" |
| `mac/src/screens/card/labels/tests.rs` `every_state_works_from_the_keyboard` | `screens/card/sheets_tests.blood` "everything in the sheets is reached with Tab and has a name", `screens/pick/labels_tests.blood` "labels are ticked and found from the keyboard, and one that isn't in the repository can only be let go of" |
| `mac/src/screens/card/labels/tests.rs` `every_state_looks_as_it_did` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/labels/tests.rs` `a_project_in_the_users_own_folder_has_its_labels_read` | `engine/reads_tests.blood` "each list to choose from comes from the service that has it" |
| `mac/src/screens/card/ticket/tests.rs` `a_ticket_is_looked_up_and_linked_with_return` | `screens/card/ticket_tests.blood` "a ticket is looked up and linked with Return, and is confirmed first" |
| `mac/src/screens/card/ticket/tests.rs` `a_ticket_found_by_its_title_can_leave_the_cards_title_alone` | `screens/card/ticket_tests.blood` "a ticket is found by words of its title once the typing rests, and the card can keep its own title" |
| `mac/src/screens/card/ticket/tests.rs` `a_found_ticket_is_picked_and_linked_from_the_keyboard` | `screens/card/ticket_tests.blood` "a ticket is found by words of its title once the typing rests, and the card can keep its own title", "a ticket is looked up and linked with Return, and is confirmed first" |
| `mac/src/screens/card/ticket/tests.rs` `the_card_can_move_to_the_board_that_syncs_the_ticket` | `screens/card/ticket_tests.blood` "the card can move to the board that syncs the ticket, and need not" |
| `mac/src/screens/card/ticket/tests.rs` `a_ticket_that_syncs_on_another_card_is_only_a_reference` | `screens/card/ticket_tests.blood` "a ticket that syncs on another card is only a reference" |
| `mac/src/screens/card/ticket/tests.rs` `a_ticket_linear_does_not_have_says_so_and_another_can_be_tried` | `screens/card/ticket_tests.blood` "a ticket that can't be had says why, and another can be tried" |
| `mac/src/screens/card/ticket/tests.rs` `every_state_works_from_the_keyboard` | `screens/card/ticket_tests.blood` "everything in the ticket's sheet is reached with Tab and has a name" |
| `mac/src/screens/card/ticket/tests.rs` `every_state_looks_as_it_did` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/ticket/tests.rs` `keys_that_cannot_be_read_say_so_rather_than_that_linear_is_not_connected` | `screens/card/ticket_tests.blood` "a ticket that can't be had says why, and another can be tried". The sheet shows the engine's own sentence |
| `mac/src/screens/card/thread/tests.rs` `a_card_follows_the_thread_that_is_picked_from_the_keyboard` | `screens/card/sheets_tests.blood` "a card follows the thread that is picked from the keyboard" |
| `mac/src/screens/card/thread/tests.rs` `a_dry_run_says_which_thread_it_would_have_switched_to` | `engine/doing_tests.blood` "whatever the user asks for that ends as a dry run is refused, unless the board has changed", `kit/parts/toast_tests.blood` "a dry run says what would have happened, once". One rule for every screen |
| `mac/src/screens/card/thread/tests.rs` `a_click_lights_a_thread_and_a_double_click_switches` | `screens/card/sheets_tests.blood` "a click picks a thread and a double click switches, and words find one" |
| `mac/src/screens/card/thread/tests.rs` `a_switch_under_way_is_not_started_twice` | `screens/card/sheets_tests.blood` "a card follows the thread that is picked from the keyboard" |
| `mac/src/screens/card/thread/tests.rs` `every_state_works_from_the_keyboard` | `screens/card/sheets_tests.blood` "everything in the sheets is reached with Tab and has a name", "a card follows the thread that is picked from the keyboard" |
| `mac/src/screens/card/thread/tests.rs` `every_state_looks_as_it_did` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/thread/tests.rs` `a_redraw_or_an_arrow_key_looks_for_no_thread_again` | `screens/card/sheets_tests.blood` "a card follows the thread that is picked from the keyboard". The list is made anew only when a page, an answer or a word comes, and `t3` is asked once |

## Its pictures

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/card/goldens.rs` `an_agent_at_work` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `an_agent_that_waits_for_an_answer` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `an_agent_that_finished_without_a_pull_request` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `a_stuck_agent` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `an_agent_that_failed` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `a_pane_that_is_gone` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `a_thread_that_is_gone` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `a_pane_that_would_not_settle` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `a_card_to_start_an_agent_on` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `an_agent_being_started` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `a_card_without_a_repo` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `the_calendar` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `the_notes` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `many_pull_requests` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `no_pull_request_that_matches` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `the_pull_requests_without_gh` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |
| `mac/src/screens/card/goldens.rs` `the_pull_requests_with_gh_signed_out` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/card` |

New here, in `screens/card/card_tests.blood`, because the engine answers later and may refuse: "words that couldn't be saved stay, and go
out again". And because no Rust test has them: "the page says where the card is, whose it is and how its agent does" and "an agent's state
is one of a few words and colours". "words for a card that is gone hold up nothing" is about cards that somebody else deletes. In
`screens/card/agent_tests.blood` it is what an answer that comes late or was meant for another request does. The calendar is `kit`'s, with its tests in `kit/parts/calendar_tests.blood`.
