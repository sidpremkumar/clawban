# The window: loop, menus, slots

| Rust test | Blood |
| --- | --- |
| `mac/src/shell/tests.rs` `the_menus_have_every_command_with_its_shortcut` | `mac/menus_tests.blood` "the menus have every command with its shortcut, and no shortcut twice". The menu "Screens" is the Rust demo's and isn't ported |
| `mac/src/shell/tests.rs` `the_text_grows_until_its_menu_item_is_off` | `mac/menus_tests.blood` "items are off when they can't do anything, and some come and go"; `kit/theme/theme_tests.blood` "text sizes are the Rust kit's, larger on an iPhone, and follow the zoom"; played in `scripts/drive/cases/mac/menus.txt` |
| `mac/src/shell/tests.rs` `a_theme_from_the_menu_colours_the_window` | `mac/menus_tests.blood` "items are off when they can't do anything, and some come and go"; the colour on screen in `scripts/drive/cases/mac/menus.txt` and `scripts/drive/cases/mac/frames.txt`. Themes other than Classic are step 8's |
| `mac/src/shell/tests.rs` `menu_items_open_their_screens` | `mac/tour_tests.blood` "the first launch opens the tour once, and no other launch and no test does", "Diagnostics takes the board's place, reads the log each time it is asked, and any board takes its place" and "the menu bar goes to the Bridge and back"; the other screens each in the tests of their own area |
| `mac/src/shell/tests.rs` `what_no_screen_answers_yet_says_so` | not covered: only the unfinished Rust app needed it; the placeholder window shows the command instead |
| `mac/src/shell/tests.rs` `each_form_of_link_opens_its_place` | later: step 8: the board opens and is tested in `mac/places_tests.blood` ; its captain, inbox, card and mission open there with their screens |
| `mac/src/shell/tests.rs` `a_link_to_what_is_gone_says_so_and_stays` | `mac/places_tests.blood` "a link goes to its board, brings the window back, and waits for the first page" |
| `mac/src/shell/tests.rs` `a_link_before_there_are_boards_waits_for_them` | `mac/places_tests.blood` "a link goes to its board, brings the window back, and waits for the first page" |
| `mac/src/shell/tests.rs` `a_clicked_notification_lands_with_a_bar_that_says_why` | `mac/landing_tests.blood` "after a click a bar says what it was and who asked, until it is closed or the board is left" |
| `mac/src/shell/tests.rs` `back_and_forward_go_through_where_the_user_was` | `mac/places_tests.blood` "Back and Forward go through where the user was, by a link too, and past a board that is gone" |
| `mac/src/shell/tests.rs` `going_back_to_a_chat_opens_it_and_leaves_an_open_one_as_it_is` | later: step 8: links, history and what they open come with the screens |
| `mac/src/shell/tests.rs` `a_mission_that_is_gone_comes_to_the_boards_own_chat` | later: step 8: links, history and what they open come with the screens |
| `mac/src/shell/tests.rs` `back_from_a_shipping_yard_closes_it_and_forward_opens_it_again` | `mac/yard_tests.blood` "Back leaves the yard and Forward opens it again" |
| `mac/src/shell/tests.rs` `an_open_session_sheet_keeps_its_draft_under_every_kind_of_link` | later: step 8: the session sheets come with the import screen |
| `mac/src/shell/tests.rs` `only_a_sheet_with_something_in_it_has_a_draft` | later: step 8: the session sheets come with the import screen |
| `mac/src/shell/tests.rs` `a_session_is_imported_from_where_the_board_runs_its_agents` | `mac/finds_tests.blood` "Rex is turned on only by the user's press, and the board its panes get doesn't take the user there", "a thread is imported once onto the board the import was opened for, and what went wrong is said there" and "without a board only Rex's panes can be brought in" |
| `mac/src/shell/tests.rs` `a_click_on_a_board_shows_it` | `sidebar/sidebar_tests.blood` "a click on a board shows it, and it is marked" |
| `mac/src/shell/tests.rs` `a_completed_board_has_a_check_in_its_row` | `sidebar/sidebar_tests.blood` "a completed board has a check in its row, under a title that folds" |
| `mac/src/shell/tests.rs` `return_opens_the_board_that_has_the_focus` | `sidebar/sidebar_tests.blood` "Return and VoiceOver open the board they are on" |
| `mac/src/shell/tests.rs` `a_board_is_renamed_in_its_row` | `sidebar/sidebar_tests.blood` "a board is renamed in its row" |
| `mac/src/shell/tests.rs` `a_section_is_named_in_a_dialog_and_a_board_deleted_after_one` | `sidebar/sidebar_tests.blood` "a section is named in a dialog", `sidebar/sidebar_tests.blood` "a board is deleted, completed and reopened after a question" |
| `mac/src/shell/tests.rs` `everything_in_the_sidebar_and_toolbar_is_reached_with_tab` | `sidebar/sidebar_tests.blood` "everything in the sidebar is reached with Tab, and has a name". The toolbar comes with step 8 |
| `mac/src/shell/tests.rs` `an_agent_to_review_opens_its_pull_request` | later: step 8: PR review is a screen of that step |
| `mac/src/shell/tests.rs` `a_card_is_added_from_the_menu_bar` | `mac/quick_tests.blood` "a card is added from the menu bar without the window" |
| `mac/src/shell/outside_tests.rs` `pull_request_and_linear_links_are_read` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `ordinary_text_is_no_link` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `the_one_session_with_it_opens` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `its_chat_opens_instead_when_the_user_wants_clawban` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `a_session_with_nowhere_to_open_shows_its_card` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `none_or_several_are_searched_for` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `a_custom_template_is_filled_in` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `a_link_from_outside_text_opens_only_when_it_is_a_web_address` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `a_page_of_t3_in_a_message_is_told_from_others` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `a_pull_request_has_a_review_page_in_linear` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `a_ticket_in_a_message_opens_where_the_user_has_them_open` | `linear/links_tests.blood` "a link opens where the user wants it, or in the next place that can"; which link is one comes with that function, later: step 8 |
| `mac/src/shell/outside_tests.rs` `an_agent_opens_in_the_app_it_runs_in` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `an_agents_thread_opens_only_at_a_web_address` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `an_empty_template_leaves_the_browser` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `donzo_code_gets_a_link_of_its_own_however_the_url_ends` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `linears_app_gets_its_review_link` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `linears_app_is_the_default_when_it_is_installed` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `open_in_linear_uses_the_app_unless_the_user_chose_the_browser` | `linear/links_tests.blood` "a link opens where the user wants it, or in the next place that can" |
| `mac/src/shell/outside_tests.rs` `t3s_own_app_gets_the_thread_when_it_is_installed` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `the_browser_gets_the_github_link` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `what_is_no_github_pull_request_stays_as_it_is` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `without_an_app_for_the_link_the_browser_gets_it` | later: step 8: opening links, pull requests and agents in the app the user chose is one function of its own |
| `mac/src/shell/outside_tests.rs` `a_search_for_a_linear_link_finds_its_card` | `rules/search_tests.blood` "a query also finds cards without an agent, at most 12 a board, each with its column" |
| `mac/src/shell/outside_tests.rs` `the_icon_says_what_the_bridge_lists_as_soon_as_it_changes` | `engine/notices_tests.blood` "the number on the Dock is what waits on the Bridge now, and none while the user has it off" |
| `mac/src/platform/tray.rs` `voiceover_says_how_many_cards_wait` | `mac/tray_tests.blood` "the menu bar's item lists the agents, the most urgent first, and counts the cards that wait" |
| `mac/src/shell/tests.rs` `the_first_launch_imports_a_copy_and_remembers_where_it_came_from` | later: step 8: the first launch and the import are screens of that step |
| `mac/src/shell/tests.rs` `an_import_that_fails_leaves_the_first_launch_with_the_reason` | later: step 8: the first launch and the import are screens of that step |
| `mac/src/shell/tests.rs` `new_board_goes_on_without_an_import` | later: step 8: the first launch and the import are screens of that step |
| `mac/src/shell/tests.rs` `a_whole_run_writes_nothing_in_the_shipped_apps_folder` | `store/place_tests.blood` "the installed app's folder is refused however it is written", `store/place_tests.blood` "a development build has its own folder unless told otherwise, and only the installed app gets the installed one" |
| `mac/src/shell/tests.rs` `a_second_copy_finds_the_first_one` | `store/store_tests.blood` "one engine and one app at a time, and the refused one learns who it is" |
| `mac/src/shell/tests.rs` `boards_from_a_newer_clawban_are_left_alone_until_they_can_be_read` | `store/store_tests.blood` "what can't be read is refused, never quoted and never written over" |
| `mac/src/shell/tests.rs` `imported_boards_are_never_live_beside_the_installed_app` | `engine/main/main_tests.blood` "only a program of the installed app acts for real, and one that can't tell doesn't begin", `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes" |
| `mac/src/shell/tests.rs` `a_live_copy_stops_acting_once_the_installed_app_opens` | `engine/main/main_tests.blood` "only a program of the installed app acts for real, and one that can't tell doesn't begin", `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes" |
| `mac/src/shell/tests.rs` `a_broken_secrets_file_is_said_and_left_as_it_is` | later: step 5: secrets are one of its shared layers |
| `mac/src/shell/visible_tests.rs` `a_covered_window_is_hidden_until_it_shows_or_is_in_front` | `scripts/drive/cases/mac/menus.txt` and `scripts/drive/cases/mac/frames.txt`: `cover on` and `cover off`. The rule for the window in front is AppKit's, read in `shell/native/app.m`, and not played |
| `mac/src/shell/visible_tests.rs` `an_hour_hidden_asks_no_service_and_showing_asks_them_once` | later: step 6: the loop says `Event.Seen`; what asks the services is the engine |
| `mac/src/shell/visible_tests.rs` `a_hidden_window_still_has_its_agents_watched_and_the_user_notified` | later: step 6: the loop runs timers either way; the watching is the engine's |
| `clawban-kit/src/effects/mod.rs` `what_moves_for_hours_is_drawn_calmly` | not covered: Blood draws none of it. Core Animation does, at the 30 frames a second set in `shell/native/moving.m` |

The menus are one table in `mac/menus.blood`; Rust's are in `mac/src/platform/menu.rs`, which has no tests of its own. The rest of
`mac/src/platform/`, `mac/src/update/` and the takeover belong to the cards that port them.

New here, without a Rust test because Rune does it:

- `shell/loop_tests.blood`: how long the loop waits, played in `scripts/drive/cases/mac/frames.txt`; and a window that closes,
  and a menu bar that changes, while AppKit is in a loop of its own.
- `scripts/drive/cases/windows/close.txt`: two windows, of which either closes first, or both at once.
- `scripts/drive/cases/windows/dialog.txt`: what moves shows in a dialog, and not through it. The loop rests meanwhile.
- `scripts/drive/cases/windows/boxes.txt`: a box to write in inside a dialog, a popover and a toast; under a list, a menu and a
  second dialog; and the one behind, which gets no click, key or VoiceOver until the dialog closes.
- `shell/covers_tests.blood`: a toast, a menu and a second dialog from the kit are cut out of a native view in a dialog.
- `scripts/drive/cases/windows/covered.txt`: a window nobody can see isn't woken by the display.
- `shell/press_tests.blood`: a press outlives a repeated frame and a resize. Played in `scripts/drive/cases/mac/press.txt`.
- `shell/menu_tests.blood`: menus as text for AppKit.
- `scripts/drain_test.sh`: closed windows, menus, boxes to write in and views in slots don't outlive the turn. Without a window on
  the screen; the loop's own call is only looked for in its source.
- `scripts/frame_test.sh`: a frame shown at once with the native views isn't covered by the one right before it, also when the GPU
  takes too long. Core Animation draws into a picture, without a window; the loop's own call is only looked for in its source.
- `scripts/drop_test.sh`: what another app only promises lands in a private folder and is told as files; a link, a hidden file, a drag
  from this app and a box that is gone leave nothing. It stands in for macOS's side of the drag, without a window.
- `scripts/drive/cases/windows/canvas-scroll.txt`, filmed with `scripts/drive/film.swift`: native views move with what is drawn.
- `shell/slots_tests.blood`: a view gets into its slot before the slot was ever drawn, and stays there.
