# Import

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/import/tests.rs` `an_issues_name_and_return_add_it_to_the_board` | `screens/imports/imports_tests.blood` "an issue's name or link and Return add it to the board, and one that isn't there says so" |
| `mac/src/screens/import/tests.rs` `a_found_issue_is_imported_once_and_shown_after_that` | `screens/imports/imports_tests.blood` "Linear is searched once typing rests, a found issue is imported with a press or a key, and one on the board is shown" |
| `mac/src/screens/import/tests.rs` `a_found_issue_is_imported_from_the_keyboard` | `screens/imports/imports_tests.blood` "Linear is searched once typing rests, a found issue is imported with a press or a key, and one on the board is shown" |
| `mac/src/screens/import/tests.rs` `an_issue_that_isnt_there_says_so_and_leaves_the_sheet_open` | `screens/imports/imports_tests.blood` "an issue's name or link and Return add it to the board, and one that isn't there says so" |
| `mac/src/screens/import/tests.rs` `linear_is_read_without_live_but_not_without_a_key` | `screens/imports/imports_tests.blood` "without Linear the sheet leads to the settings, and says when the keys can't be read". That nothing is read without a key is `linear`'s own to test |
| `mac/src/screens/import/tests.rs` `threads_and_panes_come_from_t3_and_rex_when_they_are_there` | `engine/importable_tests.blood` "what a board can take in is read from one app alone, and a failure is said and never an empty list" |
| `mac/src/screens/import/tests.rs` `a_file_of_keys_that_cant_be_read_is_said_and_left_alone` | `screens/imports/imports_tests.blood` "without Linear the sheet leads to the settings, and says when the keys can't be read" |
| `mac/src/screens/import/tests.rs` `the_arrow_keys_and_return_import_a_thread_hands_off` | `screens/imports/imports_tests.blood` "the arrows and Return import a thread hands-off, and one that is on a card is shown" |
| `mac/src/screens/import/tests.rs` `a_link_to_another_board_leaves_the_import_on_the_board_it_was_opened_for` | `screens/imports/imports_tests.blood` "the arrows and Return import a thread hands-off, and one that is on a card is shown". The sheet has the board it was opened with, and asks nobody which one is on show |
| `mac/src/screens/import/tests.rs` `a_click_highlights_a_thread_and_the_arrows_stop_at_the_ends` | `screens/imports/imports_tests.blood` "a click picks a thread, a double click takes it, and the arrows stop at the ends" |
| `mac/src/screens/import/tests.rs` `the_board_remembers_whether_sessions_become_tickets` | `screens/imports/imports_tests.blood` "the board remembers whether sessions become tickets, but only once one was imported" |
| `mac/src/screens/import/tests.rs` `the_first_rex_import_turns_rex_on_and_makes_its_board` | `screens/imports/imports_tests.blood` "the first import from Rex turns it on and makes its board, and turning it on imports nothing" |
| `mac/src/screens/import/tests.rs` `rex_can_be_turned_on_without_importing` | `screens/imports/imports_tests.blood` "the first import from Rex turns it on and makes its board, and turning it on imports nothing" |
| `mac/src/screens/import/tests.rs` `a_pane_is_put_on_one_board_only` | `screens/imports/imports_tests.blood` "a pane is put on one board only, and who uses Rex can change between the two apps" |
| `mac/src/screens/import/tests.rs` `who_uses_rex_can_change_between_the_sheets` | `screens/imports/imports_tests.blood` "a pane is put on one board only, and who uses Rex can change between the two apps" |
| `mac/src/screens/import/tests.rs` `resync_offers_what_is_due_and_adds_what_is_ticked` | `screens/imports/imports_tests.blood` "resync offers what is due, adds what is ticked, and one that was deleted needs a yes" |
| `mac/src/screens/import/tests.rs` `a_board_that_isnt_for_a_day_says_so` | `screens/imports/imports_tests.blood` "a list that couldn't be read says why and is read again, and isn't shown as empty" |
| `mac/src/screens/import/tests.rs` `an_import_that_got_part_of_the_way_names_both_parts` | `screens/imports/imports_tests.blood` "resync offers what is due, adds what is ticked, and one that was deleted needs a yes". The engine adds all that is ticked or none, so there is no part to name |
| `mac/src/screens/import/tests.rs` `an_answer_for_a_sheet_that_is_gone_is_dropped` | `screens/imports/imports_tests.blood` "a pane is put on one board only, and who uses Rex can change between the two apps" and "Linear is searched once typing rests, a found issue is imported with a press or a key, and one on the board is shown" |
| `mac/src/screens/import/tests.rs` `every_control_has_a_name_and_is_reached_with_tab` | `screens/imports/imports_tests.blood` "every control has a name and is reached with Tab, and Escape closes the sheet" |
| `mac/src/screens/import/tests.rs` `how_each_state_looks` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/imports/imports_tests.blood` |
| `mac/src/screens/import/tests.rs` `a_thread_says_which_board_it_is_on_now` | `rules/importable_tests.blood` "a thread or a pane is offered when it can be imported, and one that is on a card says on which" |
| `mac/src/screens/import/tests.rs` `a_search_for_a_thread_goes_through_no_boards` | not covered: the sheet has no boards to go through. What is on a card comes with the engine's page, and typing asks for no other |
| `mac/src/screens/import/tests.rs` `a_search_for_a_pane_goes_through_no_boards` | not covered: the same |
| `mac/src/screens/import/tests.rs` `the_sheets_ask_the_engines_secrets` | not covered: the sheet has no way to the keys. The engine reads for it |
| `mac/src/screens/import/tests.rs` `the_fixtures_are_from_the_demos_day` | not covered: it checks the Rust demo's own made-up threads |
