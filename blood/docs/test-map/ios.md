# The iPhone app

What the tests of `rust/apps/ios` became. `ios/app/PhoneTests.swift` has what only a finger on a screen shows: that no tap is lost, also
right after the app comes back, that a card is dragged and columns scroll, that typing reaches the box, and what a fault does.

## `ios/src/tests.rs`

| Rust test | Blood |
| --- | --- |
| `ios/src/tests.rs` `the_app_opens_at_the_captain` | `ios/phone_tests.blood` "it opens at the captain, and the places are a tap away" |
| `ios/src/tests.rs` `a_wide_window_has_the_canvas_beside_the_captain` | later: step 9: the canvas |
| `ios/src/tests.rs` `a_mission_chip_opens_its_chat_and_the_plan_unfolds` | `ios/phone_tests.blood` "Captain shows the chat of who it says, and what is written there is in it", `screens/missions/missions_tests.blood` "on a phone nothing of a mission sticks out at the side, at the usual size and the largest" |
| `ios/src/tests.rs` `a_message_is_headed_by_who_it_is_from` | `ios/phone_tests.blood` "Captain shows the chat of who it says, and what is written there is in it" |
| `ios/src/tests.rs` `text_follows_dynamic_type` | `ios/phone_tests.blood` "all that can be pressed is wide enough for a finger, says what it is, and stays on the screen at every text size" |
| `ios/src/tests.rs` `nothing_is_cut_off_at_the_largest_text` | later: step 9: the sheet with the boards; the card's part is in the test of all that can be pressed |
| `ios/src/tests.rs` `two_buttons_go_one_under_the_other_where_they_dont_fit` | later: step 9: Captain's screen, what waits in the chat |
| `ios/src/tests.rs` `an_unfolded_plan_stays_inside_its_pane_at_every_text_size` | `screens/missions/missions_tests.blood` "on a phone nothing of a mission sticks out at the side, at the usual size and the largest", `ios/phone_tests.blood` "all that can be pressed is wide enough for a finger, says what it is, and stays on the screen at every text size" |
| `ios/src/tests.rs` `an_unfolded_plan_in_landscape_leaves_the_chat_and_the_message_box` | `ios/phone_tests.blood` "the missions leave room for the chat and the box, in landscape and over the keyboard too" |
| `ios/src/tests.rs` `a_message_is_typed_over_the_keyboard_and_sent` | `ios/phone_tests.blood` "Captain shows the chat of who it says, and what is written there is in it", `ios/phone_tests.blood` "the missions leave room for the chat and the box, in landscape and over the keyboard too" |
| `ios/src/tests.rs` `in_landscape_the_keyboard_covers_nothing_of_what_you_type` | `ios/phone_tests.blood` "the missions leave room for the chat and the box, in landscape and over the keyboard too" |
| `ios/src/tests.rs` `a_board_nobody_has_written_on_says_so_until_you_write` | `ios/phone_tests.blood` "Captain shows the chat of who it says, and what is written there is in it" |
| `ios/src/tests.rs` `a_question_is_answered_from_the_inbox` | `ios/phone_tests.blood` "an answer typed in the Inbox goes out once, also words that an input method finishes later" |
| `ios/src/tests.rs` `a_card_opens_over_the_board_and_back_closes_it` | `ios/phone_tests.blood` "only a card in review can be approved, and Back leads to where it was opened" |
| `ios/src/tests.rs` `a_tap_opens_a_card_of_the_board_and_a_swipe_does_not` | `ios/phone_tests.blood` "fingers scroll the column they are on, or the columns, and open nothing", `ios/phone_tests.blood` "only a card in review can be approved, and Back leads to where it was opened" |
| `ios/src/tests.rs` `a_board_is_found_by_name_and_picked` | later: step 9: the sheet with the boards |
| `ios/src/tests.rs` `a_search_that_finds_no_board_says_so` | later: step 9: the sheet with the boards |
| `ios/src/tests.rs` `a_failed_canvas_says_so_and_can_be_tried_again` | later: step 9: the canvas |
| `ios/src/tests.rs` `every_control_has_a_label` | `ios/phone_tests.blood` "all that can be pressed is wide enough for a finger, says what it is, and stays on the screen at every text size" |
| `ios/src/tests.rs` `the_captain_matches_its_goldens` | later: step 9: Captain's pictures |
| `ios/src/tests.rs` `the_inbox_matches_its_goldens` | later: step 9: the inbox's pictures |
| `ios/src/tests.rs` `the_board_matches_its_goldens` | later: step 9: the pictures, at the end of the step |
| `ios/src/tests.rs` `a_card_matches_its_goldens` | later: step 9: the pictures, at the end of the step |
| `ios/src/tests.rs` `the_canvas_matches_its_goldens` | later: step 9: the canvas's pictures |
| `ios/src/tests.rs` `the_sheets_match_their_goldens` | later: step 9: the sheets' pictures |
| `ios/src/tests.rs` `the_rail_matches_its_goldens` | later: step 9: the pictures, at the end of the step |

## `ios/src/state/tests.rs`

| Rust test | Blood |
| --- | --- |
| `ios/src/state/tests.rs` `the_inbox_has_decisions_and_then_the_cards_that_wait` | `screens/bridge/bridge_tests.blood` "what waits is listed as the engine orders it, with its sort and how long it has waited", `ios/phone_tests.blood` "it opens at the captain, and the places are a tap away" |
| `ios/src/state/tests.rs` `an_answer_puts_the_agent_back_to_work_and_is_sent_to_it` | `ios/phone_tests.blood` "an answer goes to the agent, which works again and replies a second later" |
| `ios/src/state/tests.rs` `a_decision_is_recorded_as_yours` | `ios/phone_tests.blood` "a mission's question is answered once, and the answer is its next decision" |
| `ios/src/state/tests.rs` `only_a_card_in_review_can_be_approved` | `ios/phone_tests.blood` "only a card in review can be approved, and Back leads to where it was opened" |
| `ios/src/state/tests.rs` `a_reply_comes_after_a_moment_and_an_empty_message_is_not_sent` | `ios/phone_tests.blood` "what is typed is kept for each chat, and sent without the spaces around it", `ios/phone_tests.blood` "an answer goes to the agent, which works again and replies a second later" |
| `ios/src/state/tests.rs` `a_dropped_card_is_in_its_new_place` | `ios/phone_tests.blood` "a card that is held moves with the finger, and lies where it is let go" |
| `ios/src/state/tests.rs` `boards_have_their_own_missions_and_inbox` | `ios/phone_tests.blood` "boards without cards or missions say so, and the made-up engine refuses what it can't do" |
| `ios/src/state/tests.rs` `a_thread_opens_on_captain_and_closes_the_card` | `ios/phone_tests.blood` "a mission opens from its card, and the rail has what the bars have" |
| `ios/src/state/tests.rs` `going_back_from_a_card_leaves_you_where_you_were` | `ios/phone_tests.blood` "only a card in review can be approved, and Back leads to where it was opened" |
| `ios/src/state/tests.rs` `a_canvas_loads_once_and_can_be_tried_again` | later: step 9: the canvas |
