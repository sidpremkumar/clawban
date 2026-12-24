# Canvases

The screen is `screens.canvases`: tabs, menus and sheets, and the page of the canvas on show.

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/canvases/cards.rs` `a_page_is_cut_until_it_is_shown_whole_and_never_endless` | `screens/page/cards_tests.blood` "a page is cut until it is shown whole, and is never endless", `screens/page/cards_tests.blood` "a page is as high as it says up to a limit, until the user wants all of it" |
| `mac/src/screens/canvases/cards.rs` `a_page_is_read_from_its_folder_and_nowhere_else` | `engine/reads_tests.blood` "a page that was drawn in a chat is read from its folder and nowhere else, whole or not at all" |
| `mac/src/screens/canvases/render.rs` `a_dark_picture_keeps_the_apps_dark_theme_and_a_light_one_is_light` | later: step 8: pictures of a canvas, for its tools and its export |
| `mac/src/screens/canvases/render.rs` `a_picture_has_the_apps_colours_from_the_start_and_after_each_change` | later: step 8: pictures of a canvas, for its tools and its export |
| `mac/src/screens/canvases/query.rs` `only_a_declared_query_runs_and_the_page_hears_why_it_failed` | `screens/page/page_tests.blood` "a page gets an answer to each query it was published with, or why there is none" |
| `mac/src/screens/canvases/state.rs` `an_answer_is_good_for_twenty_seconds` | `screens/page/page_tests.blood` "an answer is good for twenty seconds, and a page can't ask without end", `screens/page/page_tests.blood` "the button has the page ask Grafana again, and says so while it waits" |
| `mac/src/screens/canvases/state.rs` `a_chats_pages_go_with_it_and_an_items_with_the_item` | `screens/bridge/bridge_tests.blood` "an item's page goes with it, loads anew when it was drawn anew, and in a narrow window all in sight have theirs", `screens/page/cards_tests.blood` "only the pages on show are in the window, and one that comes back is as high as it was", `chat/drawn_tests.blood` "only what is in view is named, and nothing once another chat comes or nobody sees the window" |
| `mac/src/screens/canvases/state.rs` `a_pick_lasts_until_another_canvas_is_the_main_one` | `screens/canvases/canvases_tests.blood` "the yard keeps its pick until another canvas is the main one, and a mission shows its own alone" |
| `mac/src/screens/canvases/tests.rs` `tab_reaches_every_control` | `screens/canvases/canvases_tests.blood` "without a canvas it says who draws one, and every control is reached with Tab". The buttons for a page come with it, in step 8 |
| `mac/src/screens/canvases/tests.rs` `a_tab_shows_its_canvas_and_favorites_come_first` | `screens/canvases/canvases_tests.blood` "a tab shows its canvas and the app keeps the pick", `screens/canvases/canvases_tests.blood` "a tab is named in the chat with ⌘ held, and its menu opens by right click and by ⇧F10"; the order is `rules/tidy_tests.blood` "a board's page has the favorites first, then the latest" |
| `mac/src/screens/canvases/tests.rs` `a_tab_is_named_in_the_chat_with_command_held` | `screens/canvases/canvases_tests.blood` "a tab is named in the chat with ⌘ held, and its menu opens by right click and by ⇧F10". The app puts the line into the box, in step 8 |
| `mac/src/screens/canvases/tests.rs` `a_canvas_goes_only_after_the_user_said_so` | `screens/canvases/canvases_tests.blood` "a canvas goes only after the user said so" |
| `mac/src/screens/canvases/tests.rs` `a_studio_page_is_linked_renamed_and_unlinked` | `screens/canvases/canvases_tests.blood` "a page elsewhere is linked, renamed and unlinked" |
| `mac/src/screens/canvases/tests.rs` `a_page_gets_an_answer_to_each_query_or_why_there_is_none` | `screens/page/page_tests.blood` "a page gets an answer to each query it was published with, or why there is none" |
| `mac/src/screens/canvases/tests.rs` `a_page_opens_links_and_nothing_else` | `screens/page/page_tests.blood` "a page's link and the part the user picked go to the app, and nothing else it says or tries", `shell/page_tests.blood` "a real click opens one link, whatever the page does with the event, and nothing from a frame" |
| `mac/src/screens/canvases/tests.rs` `a_part_of_a_page_is_quoted_in_the_chat_it_is_in` | `screens/page/page_tests.blood` "a page's link and the part the user picked go to the app, and nothing else it says or tries". The app puts the line into the box, in step 8; a page in a chat comes later in step 8 |
| `mac/src/screens/canvases/tests.rs` `a_canvas_in_the_chat_gets_taller_and_opens_in_its_tab` | `screens/page/cards_tests.blood` "a canvas in a chat is told of its board, gets taller, and is opened by whoever knows where it lives", `chat/drawn_tests.blood` "what a call drew stands under it, in the room it is said to need, and folds with no other work". The window that opens the tab comes with a board's chat, in step 8 |
| `mac/src/screens/canvases/tests.rs` `a_page_under_a_popover_gets_no_clicks` | `shell/covers_tests.blood` "what the kit draws over a native view in a dialog is cut out of it, a toast too, whose card doesn't call itself an overlay" |
| `mac/src/screens/canvases/tests.rs` `a_popover_closes_with_what_it_hangs_from` | later: step 8: `screens.captain`: its popovers |
| `mac/src/screens/canvases/tests.rs` `tab_reaches_the_retry_wherever_a_page_cannot_be_read` | `screens/canvases/page_tests.blood` "a page that can't be shown says why, and Tab reaches Try Again" |
| `mac/src/screens/canvases/tests.rs` `pages_hear_that_command_is_held` | `shell/page_tests.blood` "a real click with ⌘ held picks the part it is on, and a script's never does" |
| `mac/src/screens/canvases/tests.rs` `a_page_hears_of_its_board_only_when_that_changed` | `screens/page/page_tests.blood` "a page hears of its board once it is there, and again only when that changed" |
| `mac/src/screens/canvases/tests.rs` `an_inbox_items_page_stands_in_the_item` | `screens/bridge/bridge_tests.blood` "the page that was drawn for an item stands in it, whole when the user wants it, and its links go to the window". The Inbox gets the same frame later in step 8, which has a line of its own in `features.md` |
| `mac/src/screens/canvases/tests.rs` `the_yard_shows_the_boards_canvas_and_the_missions_its_own` | `screens/canvases/canvases_tests.blood` "the yard keeps its pick until another canvas is the main one, and a mission shows its own alone" |
| `mac/src/screens/canvases/tests.rs` `a_query_that_was_answered_is_not_asked_again_at_once` | `screens/page/page_tests.blood` "an answer is good for twenty seconds, and a page can't ask without end" |
| `mac/src/screens/canvases/goldens.rs` `a_canvas_among_others` | later: step 8: `screens.canvases`: its pictures |
| `mac/src/screens/canvases/goldens.rs` `the_only_canvas` | later: step 8: `screens.canvases`: its pictures |
| `mac/src/screens/canvases/goldens.rs` `no_canvas` | later: step 8: `screens.canvases`: its pictures |
| `mac/src/screens/canvases/goldens.rs` `a_canvas_without_its_page` | later: step 8: `screens.canvases`: its pictures |
| `mac/src/screens/canvases/goldens.rs` `before_a_canvas_is_deleted` | later: step 8: `screens.canvases`: its pictures |
| `mac/src/screens/canvases/goldens.rs` `a_canvas_and_a_page_in_the_chat` | later: step 8: `screens.canvases`: its pictures |
| `mac/src/screens/canvases/goldens.rs` `the_boards_canvas_beside_its_chat` | later: step 8: `screens.canvases`: its pictures |
| `mac/src/screens/canvases/goldens.rs` `a_missions_canvas_in_its_workbench` | later: step 8: `screens.canvases`: its pictures |
