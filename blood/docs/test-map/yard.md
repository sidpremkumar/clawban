# The Shipping Yard

Its list is `screens.yard`. The window puts it beside a chat and a canvas.

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/yard/tests.rs` `it_lays_out_with_its_missions` | `screens/yard/yard_tests.blood` "missions that wait on the user come first, in the board's order" |
| `mac/src/screens/yard/tests.rs` `what_is_next_opens_where_it_is_answered` | `screens/yard/yard_tests.blood` "up next opens where it is answered, and says when nothing waits" |
| `mac/src/screens/yard/tests.rs` `the_rows_switch_the_chat` | `screens/yard/yard_tests.blood` "a row asks for its chat, and with ⌘ to be named in the chat" |
| `mac/src/screens/yard/tests.rs` `the_message_board_shows_after_the_panel_was_left_on_the_minion` | `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `mac/src/screens/yard/tests.rs` `a_mate_that_could_not_start_is_left_alone_for_a_while` | later: step 8: a mission's mate that couldn't be started |
| `mac/src/screens/yard/tests.rs` `a_command_press_names_it_in_the_chat` | `screens/yard/yard_tests.blood` "a row asks for its chat, and with ⌘ to be named in the chat" |
| `mac/src/screens/yard/tests.rs` `a_section_folds` | `screens/yard/yard_tests.blood` "what waits is open, what is in motion or finished is folded, and a press turns it" |
| `mac/src/screens/yard/tests.rs` `escape_goes_back_to_the_board` | `mac/yard_tests.blood` "the yard has the window with a chat in the middle, and Escape goes back to the board" |
| `mac/src/screens/yard/tests.rs` `the_canvas_hides` | later: step 8: the board's canvas beside the yard's chats |
| `mac/src/screens/yard/tests.rs` `asking_for_a_canvas_is_a_dry_run` | later: step 8: the board's canvas beside the yard's chats |
| `mac/src/screens/yard/tests.rs` `the_captain_is_asked_for_a_canvas_once` | later: step 8: the board's canvas beside the yard's chats |
| `mac/src/screens/yard/tests.rs` `the_chat_leaves_the_canvas_half_the_room` | later: step 8: the board's canvas beside the yard's chats |
| `mac/src/screens/yard/tests.rs` `tab_reaches_every_control` | `screens/yard/yard_tests.blood` "tab reaches every row, and Return presses it" |
| `mac/src/screens/yard/tests.rs` `the_toolbar_and_the_shortcut_open_it_and_close_it` | `mac/yard_tests.blood` "the board's toolbar opens the yard and closes it, and counts what waits there" |
| `mac/src/screens/yard/listing_tests.rs` `a_redraw_lists_nothing_again` | not covered: the list is made when a page, the chat on show or the time changes, and `draw` only reads it |
| `mac/src/screens/yard/listing_tests.rs` `an_agent_is_listed_while_it_has_something_to_say` | `screens/yard/yard_tests.blood` "the list follows its page: a card that got an agent, another title, another board" |
| `mac/src/screens/yard/listing_tests.rs` `another_board_has_its_own_rows` | `screens/yard/yard_tests.blood` "the list follows its page: a card that got an agent, another title, another board" |
| `mac/src/screens/yard/goldens.rs` `the_boards_chat_and_canvas` | later: step 8: a picture of the yard in the window |
| `mac/src/screens/yard/goldens.rs` `no_canvas_yet` | later: step 8: a picture of the yard in the window |
| `mac/src/screens/yard/goldens.rs` `a_mission` | later: step 8: a picture of the yard in the window |
| `mac/src/screens/yard/goldens.rs` `the_crew` | later: step 8: a picture of the yard in the window |
| `mac/src/screens/yard/goldens.rs` `an_empty_yard` | `screens/yard/yard_tests.blood` "up next opens where it is answered, and says when nothing waits" |
