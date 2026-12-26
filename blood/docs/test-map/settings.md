# Settings

The window is `screens.settings`, a page at a time; what it asks for is done by the engine.

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/settings/catalog.rs` `every_section_is_in_one_category` | `screens/settings/settings_tests.blood` "a page has its sections, and each setting a row or a reason" |
| `mac/src/screens/settings/catalog.rs` `every_service_has_a_section` | `screens/settings/pages_tests.blood` "how a service stands is said, and a file of keys that can't be read can only be tried again"; T3 Code and Rex come with their pages |
| `mac/src/screens/settings/followed.rs` `a_theme_the_user_made_keeps_the_side_it_has` | later: step 8: `screens.theme`: following and choosing a theme |
| `mac/src/screens/settings/followed.rs` `a_theme_picked_for_one_side_comes_before_the_whole` | later: step 8: `screens.theme`: following and choosing a theme |
| `mac/src/screens/settings/followed.rs` `a_theme_that_is_gone_is_t3s_own` | later: step 8: `screens.theme`: following and choosing a theme |
| `mac/src/screens/settings/mcp.rs` `the_snippets_are_what_the_clients_read` | later: step 8: `screens.settings`: the page MCP |
| `mac/src/screens/settings/notifications.rs` `each_permission_has_its_words` | `screens/settings/settings_tests.blood` "notifications say what macOS allows, and ask it only at the button" |
| `mac/src/screens/settings/readiness.rs` `all_five_things_are_looked_at_and_codex_hooks_want_trust` | `rex/lacks_tests.blood` "the first thing that keeps Clawban from Rex is said, with what mends it"; `work/needs_tests.blood`, `screens/settings/agents_tests.blood` "each thing Rex needs says how it is, and the look at Rex alone gives way to them" |
| `mac/src/screens/settings/readiness.rs` `without_rex_nothing_is_started` | `rex/lacks_tests.blood` "the first thing that keeps Clawban from Rex is said, with what mends it"; `work/needs_tests.blood` "what isn't there is optional, and a path under the home folder is short" |
| `mac/src/screens/settings/rex.rs` `a_dialog_that_fails_says_so_only_in_the_window_that_asked` | later: step 8: `screens.settings`: adding a repository |
| `mac/src/screens/settings/tests.rs` `every_preference_is_changed_here_or_known_to_be_changed_elsewhere` | `screens/settings/settings_tests.blood` "a page has its sections, and each setting a row or a reason" |
| `mac/src/screens/settings/tests.rs` `search_goes_to_the_section_and_a_theme_recolours_the_app` | `screens/settings/pages_tests.blood` "a theme is picked by its tile or in the menu, and light or dark only where the theme has both" |
| `mac/src/screens/settings/tests.rs` `the_rail_still_changes_the_page_while_a_search_finds_nothing` | `screens/settings/settings_tests.blood` "a search goes to its section, and the rail works while it finds nothing" |
| `mac/src/screens/settings/tests.rs` `what_is_searched_for_finds_what_the_swift_app_found` | `screens/settings/settings_tests.blood` "a search wants every word and puts titles first" |
| `mac/src/screens/settings/tests.rs` `nothing_found_says_so_and_claude_isnt_asked_without_live` | later: step 8: `screens.settings`: asking Claude where a setting is |
| `mac/src/screens/settings/tests.rs` `a_service_opens_its_own_section` | `screens/settings/settings_tests.blood` "a search goes to its section, and the rail works while it finds nothing". Whoever opens Settings for a service sends the same `Jump` |
| `mac/src/screens/settings/tests.rs` `what_is_typed_is_saved_after_a_pause_and_when_the_window_closes` | `screens/settings/settings_tests.blood` "what is typed is saved after a pause, with another page and on closing" |
| `mac/src/screens/settings/tests.rs` `what_was_just_typed_is_saved_by_quitting` | `screens/settings/settings_tests.blood` "what is typed is saved after a pause, with another page and on closing". Quitting calls the same `close` |
| `mac/src/screens/settings/tests.rs` `switches_and_steps_change_the_settings_at_once` | `screens/settings/settings_tests.blood` "switches, steps and menus change a setting at once, and go back when it is refused" |
| `mac/src/screens/settings/tests.rs` `a_review_button_is_saved_once_it_has_a_name_and_a_command` | `screens/settings/pages_tests.blood` "a review button is saved once it has a label and a command, and what a newer version wrote there stays" |
| `mac/src/screens/settings/tests.rs` `a_command_that_hands_a_value_to_a_second_shell_is_pointed_out` | `screens/settings/pages_tests.blood` "a command that hands a value to a second shell is pointed out" |
| `mac/src/screens/settings/tests.rs` `a_theme_the_user_made_in_t3_colours_the_window_when_it_is_picked_by_hand` | later: step 8: `screens.theme`: following and choosing a theme |
| `mac/src/screens/settings/tests.rs` `connecting_t3_and_rexs_hooks_go_through_the_gate_and_are_written_down_there` | `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes", `engine/main/accounts_tests.blood` "a sign-in ends when the user gives it up, and a dry run neither signs in nor connects" |
| `mac/src/screens/settings/tests.rs` `what_settings_write_outside_waits_for_the_gate_even_if_the_window_thinks_it_is_live` | `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes", `engine/main/accounts_tests.blood` "a sign-in ends when the user gives it up, and a dry run neither signs in nor connects" |
| `mac/src/screens/settings/tests.rs` `a_theme_picked_in_t3_recolours_clawban_while_it_follows` | later: step 8: `screens.theme`: following and choosing a theme |
| `mac/src/screens/settings/tests.rs` `what_macos_draws_goes_with_the_theme` | later: step 8: `screens.theme`: following and choosing a theme |
| `mac/src/screens/settings/tests.rs` `neither_opening_nor_a_new_theme_blocks_the_window` | later: step 8: `screens.theme`: following and choosing a theme |
| `mac/src/screens/settings/tests.rs` `all_role_colours_go_back_to_the_themes` | `screens/settings/pages_tests.blood` "a kind of column gets a colour of its own, and all go back to the theme's" |
| `mac/src/screens/settings/tests.rs` `nothing_outside_happens_without_live` | `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes", `engine/main/accounts_tests.blood` "a sign-in ends when the user gives it up, and a dry run neither signs in nor connects" |
| `mac/src/screens/settings/tests.rs` `a_waiting_update_says_whether_it_installs_by_itself` | `screens/settings/settings_tests.blood` "a new version waits for the user, and no switch says that it goes in by itself": automatic installs are off until their trial has passed |
| `mac/src/screens/settings/tests.rs` `the_demos_mcp_button_says_what_it_would_do` | later: step 8: `screens.settings`: the page MCP |
| `mac/src/screens/settings/tests.rs` `a_key_is_saved_when_it_works_and_forgotten_when_asked` | `engine/checking_tests.blood` "a key is tried before it is kept, and the answer says whose it is", `engine/checking_tests.blood` "a key is taken away, and its service says how it stands without it", `engine/main/accounts_tests.blood` "a key that was just typed goes to its own service alone, with no redirect, and is hidden from then on" |
| `mac/src/screens/settings/tests.rs` `a_file_of_keys_that_cant_be_read_can_only_be_tried_again` | `screens/settings/pages_tests.blood` "how a service stands is said, and a file of keys that can't be read can only be tried again" |
| `mac/src/screens/settings/tests.rs` `t3_is_folded_and_its_models_arent_missed_only_with_rex_alone` | `screens/settings/models_tests.blood` "a missing list of models is said, but not to who has Rex alone" |
| `mac/src/screens/settings/tests.rs` `rex_is_looked_at_only_while_it_is_on` | later: step 8: `screens.settings`: the page Rex Runtime |
| `mac/src/screens/settings/tests.rs` `a_repo_is_added_once_and_a_folder_without_one_says_so` | later: step 8: `screens.settings`: adding a repository |
| `mac/src/screens/settings/tests.rs` `an_argument_is_one_token_and_none_that_a_launch_leaves_out` | later: step 8: `screens.settings`: arguments for the command lines |
| `mac/src/screens/settings/tests.rs` `disconnecting_forgets_t3s_token_and_offers_to_connect_again` | `keys/secrets_tests.blood` "a connection to T3 Code made in an older Clawban is kept, is never shown, and ends in both places when the user disconnects" |
| `mac/src/screens/settings/tests.rs` `on_this_mac_hooks_and_tokens_are_only_touched_by_a_live_app` | `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes", `engine/main/accounts_tests.blood` "a sign-in ends when the user gives it up, and a dry run neither signs in nor connects" |
| `mac/src/screens/settings/tests.rs` `an_open_t3_page_looks_again_when_the_connection_changes` | later: step 8: `screens.settings`: the page T3 Code & Models |
| `mac/src/screens/settings/tests.rs` `escape_closes_the_window` | `screens/settings/settings_tests.blood` "Escape closes the window, and a menu before it" |
| `mac/src/screens/settings/tests.rs` `every_control_has_a_name_and_is_reached_with_tab` | `screens/settings/settings_tests.blood` "every control has a name and is reached with Tab" |
| `mac/src/screens/settings/tests.rs` `how_each_state_looks` | later: step 8: `screens.settings`: its pictures |
| `mac/src/screens/settings/tests.rs` `a_repo_that_is_remembered_again_by_a_link_is_there_once` | later: step 8: `screens.settings`: adding a repository |
