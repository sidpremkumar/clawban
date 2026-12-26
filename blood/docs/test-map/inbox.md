# The Inbox

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/inbox/counts.rs` `the_bar_counts_what_needs_the_user_and_what_only_tells` | `screens/inbox/inbox_tests.blood` "the tab has the agents that wait, then the minion's items, the newest first and those with the captain last" |
| `mac/src/screens/inbox/counts.rs` `the_newest_comes_first_and_what_the_captain_holds_last` | `screens/inbox/inbox_tests.blood` "the tab has the agents that wait, then the minion's items, the newest first and those with the captain last" |
| `mac/src/screens/inbox/counts.rs` `the_newest_resolved_comes_first` | `rules/pages_tests.blood` "the inbox has open items by age, then the settled ones, the latest first" |
| `mac/src/screens/inbox/counts.rs` `what_the_captain_has_not_looked_at_is_not_counted` | `screens/inbox/inbox_tests.blood` "the tab has the agents that wait, then the minion's items, the newest first and those with the captain last" |
| `mac/src/screens/inbox/counts.rs` `only_a_decision_an_action_or_an_agent_blocks` | `screens/inbox/inbox_tests.blood` "the tab has the agents that wait, then the minion's items, the newest first and those with the captain last" |
| `mac/src/screens/inbox/tests.rs` `an_answer_in_the_tray_is_an_answer_on_the_bridge_too` | `screens/inbox/inbox_tests.blood` "an item is answered with an option or in own words, once, and the words stay when they weren't sent" |
| `mac/src/screens/inbox/tests.rs` `an_item_is_resolved_in_the_tab_and_listed_under_resolved` | `screens/inbox/inbox_tests.blood` "the tab has the agents that wait, then the minion's items, the newest first and those with the captain last" |
| `mac/src/screens/inbox/tests.rs` `an_answer_a_minion_waits_for_is_a_dry_run` | `engine/doing_tests.blood` "whatever the user asks for that ends as a dry run is refused, unless the board has changed", `mac/inbox_tests.blood` "an item is answered once from the window, and the inbox alone says why that couldn't be done" |
| `mac/src/screens/inbox/tests.rs` `discussing_an_item_is_a_dry_run` | `engine/doing_tests.blood` "whatever the user asks for that ends as a dry run is refused, unless the board has changed", `mac/inbox_tests.blood` "an item is answered once from the window, and the inbox alone says why that couldn't be done" |
| `mac/src/screens/inbox/tests.rs` `what_is_typed_stays_while_something_else_changes` | `screens/inbox/inbox_tests.blood` "an item is answered with an option or in own words, once, and the words stay when they weren't sent" |
| `mac/src/screens/inbox/tests.rs` `the_inbox_has_the_message_board_as_its_second_page` | `screens/inbox/crew_tests.blood` "the message board shows who told whom, about which mission, and says when there is nothing" |
| `mac/src/screens/inbox/tests.rs` `tab_reaches_every_control` | `screens/inbox/inbox_tests.blood` "Tab reaches every control, and what is typed stays while its form is out of sight" |
| `mac/src/screens/inbox/tests.rs` `the_tray_opens_with_the_keyboard_and_only_over_the_captains_chat` | `mac/inbox_tests.blood` "the inbox shows in the board's place, and as the tray between the captain's chat and its box, but over no other chat" |
| `mac/src/screens/inbox/tests.rs` `a_board_with_nothing_in_its_inbox_has_no_tray` | `screens/inbox/inbox_tests.blood` "the tab has the agents that wait, then the minion's items, the newest first and those with the captain last" |
| `mac/src/screens/inbox/tests.rs` `the_bar_grows_with_the_text` | `screens/inbox/inbox_tests.blood` "the tray opens over the chat, has the last few settled ones, and is no taller than it may be" |
| `mac/src/screens/inbox/goldens.rs` `an_agent_and_an_item` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/inbox/inbox_tests.blood` and `screens/inbox/crew_tests.blood` |
| `mac/src/screens/inbox/goldens.rs` `an_empty_inbox` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/inbox/inbox_tests.blood` and `screens/inbox/crew_tests.blood` |
| `mac/src/screens/inbox/goldens.rs` `an_item_in_each_state` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/inbox/inbox_tests.blood` and `screens/inbox/crew_tests.blood` |
| `mac/src/screens/inbox/goldens.rs` `resolved_items` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/inbox/inbox_tests.blood` and `screens/inbox/crew_tests.blood` |
| `mac/src/screens/inbox/goldens.rs` `the_message_board` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/inbox/inbox_tests.blood` and `screens/inbox/crew_tests.blood` |
| `mac/src/screens/inbox/goldens.rs` `the_tray` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/inbox/inbox_tests.blood` and `screens/inbox/crew_tests.blood` |
| `mac/src/screens/inbox/goldens.rs` `the_open_tray` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/inbox/inbox_tests.blood` and `screens/inbox/crew_tests.blood` |
