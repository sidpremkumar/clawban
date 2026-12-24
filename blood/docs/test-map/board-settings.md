# Board settings

The sheet is `screens.board_settings`; what it asks for is done by `rules` and `engine`.

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/board_settings/tests.rs` `nothing_changes_until_save_and_then_it_is_one_step` | `screens/board_settings/sheet_tests.blood` "nothing changes until Save, and then it is one command with only what changed", `rules/boards_tests.blood` "a board's settings are saved in one step, with the colours of new columns too" |
| `mac/src/screens/board_settings/tests.rs` `saving_an_untouched_sheet_leaves_the_board_as_it_was` | `screens/board_settings/sheet_tests.blood` "a sheet nobody touched, Cancel and Escape send nothing" |
| `mac/src/screens/board_settings/tests.rs` `cancel_and_escape_change_nothing` | `screens/board_settings/sheet_tests.blood` "a sheet nobody touched, Cancel and Escape send nothing" |
| `mac/src/screens/board_settings/tests.rs` `columns_are_added_moved_and_removed` | `screens/board_settings/sheet_tests.blood` "columns are added, moved, colored and removed" |
| `mac/src/screens/board_settings/tests.rs` `a_column_or_a_board_without_a_name_cant_be_saved` | `screens/board_settings/sheet_tests.blood` "what can't be saved says why" |
| `mac/src/screens/board_settings/tests.rs` `delete_asks_first` | `screens/board_settings/sheet_tests.blood` "the captain is told of agents only when there is one, and deleting is asked by the app" |
| `mac/src/screens/board_settings/tests.rs` `the_last_emoji_typed_is_the_one` | `screens/board_settings/sheet_tests.blood` "the icon is a symbol, the emoji typed last, or a picture that is read when it is saved" |
| `mac/src/screens/board_settings/tests.rs` `every_control_has_a_name_and_is_reached_with_tab` | `screens/board_settings/sheet_tests.blood` "every control has a name and is reached with Tab" |
| `mac/src/screens/board_settings/tests.rs` `a_picked_picture_becomes_the_icon_and_other_files_are_refused` | `screens/board_settings/sheet_tests.blood` "the icon is a symbol, the emoji typed last, or a picture that is read when it is saved". The engine reads the file and refuses others |
| `mac/src/screens/board_settings/tests.rs` `an_answer_for_an_earlier_opening_is_dropped` | not covered: the sheet asks for nothing in the background; a new one is a new `Screen` |
| `mac/src/screens/board_settings/tests.rs` `a_dialog_that_fails_says_so_only_in_the_sheet_that_asked` | later: step 8: `mac`: choosing a picture for the sheet |
| `mac/src/screens/board_settings/tests.rs` `how_each_state_looks` | not covered: the scene `board-settings` shows it, and another toolkit draws it |
| `mac/src/screens/board_settings/tests.rs` `the_sheet_opens_within_its_budget` | later: step 11: the measuring at the end |
| `mac/src/screens/board_settings/tests.rs` `a_picture_is_downloaded_only_by_a_live_app` | `engine/first_tests.blood` "an icon from the web goes into a board's settings before any of them is saved, or none is" |
| `mac/src/screens/board_settings/tests.rs` `a_new_board_is_named_made_and_shown` | `screens/board_settings/sheet_tests.blood` "a new board is one command, and what was typed is still there when it is refused". The window for new boards shows it afterwards |
| `mac/src/screens/board_settings/tests.rs` `a_linear_board_gets_the_teams_columns` | `screens/board_settings/fresh_tests.blood` "a team's board needs Linear and a team, takes the team's name until the user writes one, and has its columns", `screens/board_settings/sheet_tests.blood` "a team's board asks Linear once it is connected, and shows what there is to choose" |
| `mac/src/screens/board_settings/tests.rs` `a_day_board_is_named_after_its_day_until_the_user_names_it` | `screens/board_settings/fresh_tests.blood` "a day's board is named after its day until the user names it, and what they leave is up to the settings" |
| `mac/src/screens/board_settings/tests.rs` `a_new_linear_board_gets_its_teams_when_the_look_around_ends_late` | `screens/board_settings/sheet_tests.blood` "a team's board asks Linear once it is connected, and shows what there is to choose" |
| `mac/src/screens/board_settings/tests.rs` `a_new_boards_captain_starts_only_in_a_live_app` | `screens/board_settings/agents_tests.blood` "a new board's captain starts only when the user says so, and never from here for a day's board" |
| `mac/src/screens/board_settings/tests.rs` `a_day_board_takes_over_rex_from_the_misc_board_and_keeps_what_was_picked` | `rules/due_today_tests.blood` "a board for another day takes what was asked for over the last such board" |
| `mac/src/screens/board_settings/tests.rs` `a_new_rex_board_keeps_its_models_and_labels_and_a_t3_board_has_nothing_of_rex` | `screens/board_settings/agents_tests.blood` "a board in Rex keeps what the sheet doesn't show, and a wrong model can't be saved", "another runtime is asked about while somebody works on the board"; its labels come with those of step 8 |
| `mac/src/screens/board_settings/tests.rs` `another_runtime_is_asked_about_while_agents_run` | `screens/board_settings/agents_tests.blood` "another runtime is asked about while somebody works on the board" |
| `mac/src/screens/board_settings/tests.rs` `a_board_on_t3_says_nothing_of_rex_while_rex_is_off` | `screens/board_settings/agents_tests.blood` "a board hands its cards to a project of T3's, on the branch that new work starts from there", "a board in Rex keeps what the sheet doesn't show, and a wrong model can't be saved" |
| `mac/src/screens/board_settings/tests.rs` `a_folder_that_is_no_repo_is_refused_in_the_sheet_and_a_repo_is_remembered` | `screens/board_settings/agents_tests.blood` "a folder the user chooses is a board's once its repository is in the settings, and one that is none says why" |
| `mac/src/screens/board_settings/tests.rs` `t3s_clove_file_is_only_written_by_a_live_app` | later: step 8: `screens.board_settings`: Clove in T3 Code |
| `mac/src/screens/board_settings/tests.rs` `labels_are_listed_from_the_repo_of_a_card_when_the_board_has_none` | later: step 8: `screens.board_settings`: labels |
| `mac/src/screens/board_settings/tests.rs` `existing_prs_are_labelled_only_by_a_live_app` | later: step 8: `screens.board_settings`: labels |
| `mac/src/screens/board_settings/tests.rs` `only_clean_trees_of_our_own_are_picked_at_first` | `screens/board_settings/sweep_tests.blood` "nothing is ticked at first, and without a tick nothing can be removed", "the yes to the files alone removes nothing", "a sweep's answer says what went, why the rest stayed and what nobody knows, and then it looks again" |
| `mac/src/screens/board_settings/tests.rs` `a_sweep_is_only_for_a_live_app` | `screens/board_settings/sweep_tests.blood` "a sweep that was refused, timed out or only pretended removes nothing on screen", `engine/sweeping_tests.blood` "a sweep stops at the first answer that doesn't come in time, and in a dry run nothing goes" |
| `mac/src/screens/board_settings/tests.rs` `sizes_read_as_the_finder_says_them` | `screens/board_settings/sweep_tests.blood` "sizes read as the Finder says them" |
