# The Bridge

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/bridge/tests.rs` `the_demos_items_are_listed_by_how_pressing_they_are` | `screens/bridge/bridge_tests.blood` "what waits is listed as the engine orders it, with its sort and how long it has waited" |
| `mac/src/screens/bridge/tests.rs` `it_has_two_panes_from_720_points` | `screens/bridge/bridge_tests.blood` "every kind of item is reached with Tab and has a name, beside the list and in it" |
| `mac/src/screens/bridge/tests.rs` `it_lays_out_wide_and_narrow` | `screens/bridge/bridge_tests.blood` "every kind of item is reached with Tab and has a name, beside the list and in it" |
| `mac/src/screens/bridge/tests.rs` `it_is_ordered_by_priority_or_by_board` | `screens/bridge/bridge_tests.blood` "by board, each board's items stand together, and the window keeps the order" |
| `mac/src/screens/bridge/tests.rs` `the_selection_starts_at_the_first_and_goes_on_when_that_is_answered` | `screens/bridge/bridge_tests.blood` "when the picked item is gone the next is picked, or the one before the last" |
| `mac/src/screens/bridge/tests.rs` `the_arrows_move_and_return_goes_to_the_form` | `screens/bridge/bridge_tests.blood` "the arrows stop at the ends, Return goes to what answers, and Escape back to the list" |
| `mac/src/screens/bridge/tests.rs` `a_decision_is_answered_with_the_keyboard` | `screens/bridge/forms_tests.blood` "a decision is answered with an option or in own words, once, and a typed answer stays when it wasn't sent" |
| `mac/src/screens/bridge/tests.rs` `a_decision_in_a_live_app_warns_of_nothing` | later: step 8: the window: a message that goes outside says when nothing was sent |
| `mac/src/screens/bridge/tests.rs` `an_option_answers_a_decision` | `screens/bridge/forms_tests.blood` "a decision is answered with an option or in own words, once, and a typed answer stays when it wasn't sent" |
| `mac/src/screens/bridge/tests.rs` `an_answer_for_the_minion_is_a_dry_run` | later: step 8: the window: a message that goes outside says when nothing was sent |
| `mac/src/screens/bridge/tests.rs` `an_answer_for_the_minion_goes_through_the_gate` | `screens/inbox/inbox_tests.blood` "an item is answered with an option or in own words, once, and the words stay when they weren't sent" |
| `mac/src/screens/bridge/tests.rs` `discussing_goes_through_the_gate` | `screens/inbox/inbox_tests.blood` "an item can be talked over with the captain, its message unfolds, and its card and its agent's chat open" |
| `mac/src/screens/bridge/tests.rs` `without_a_minion_an_answer_settles_the_item` | `rules/inbox_tests.blood` "an item is settled in the words of whoever did it, and the minion hears what it waits for" |
| `mac/src/screens/bridge/tests.rs` `nothing_about_an_inbox_item_is_sent_twice` | `screens/inbox/inbox_tests.blood` "an item is answered with an option or in own words, once, and the words stay when they weren't sent" |
| `mac/src/screens/bridge/tests.rs` `an_answer_sent_with_the_keyboard_goes_once` | `screens/inbox/inbox_tests.blood` "an item is answered with an option or in own words, once, and the words stay when they weren't sent" |
| `mac/src/screens/bridge/tests.rs` `what_is_typed_stays_when_it_wasnt_sent` | `screens/inbox/inbox_tests.blood` "an item is answered with an option or in own words, once, and the words stay when they weren't sent" |
| `mac/src/screens/bridge/tests.rs` `an_agents_answer_is_a_dry_run` | later: step 8: the window: a message that goes outside says when nothing was sent |
| `mac/src/screens/bridge/tests.rs` `going_to_a_board_or_a_card_leaves_the_bridge` | `screens/bridge/bridge_tests.blood` "a finished card shows what its agent said, and is dismissed once" |
| `mac/src/screens/bridge/tests.rs` `back_returns_to_the_bridge` | `mac/places_tests.blood` "Back and Forward go through where the user was, by a link too, and past a board that is gone" |
| `mac/src/screens/bridge/tests.rs` `tab_reaches_every_control_of_every_kind_of_item` | `screens/bridge/bridge_tests.blood` "every kind of item is reached with Tab and has a name, beside the list and in it" |
| `mac/src/screens/bridge/tests.rs` `an_option_is_taken_apart` | `kit/forms/form_tests.blood` "an option is taken apart, and only a bare number is for one" |
| `mac/src/screens/bridge/tests.rs` `a_key_event_is_taken_once` | `screens/bridge/bridge_tests.blood` "the arrows stop at the ends, Return goes to what answers, and Escape back to the list" |
| `mac/src/screens/bridge/tests.rs` `a_typed_reply_is_kept_while_its_item_is_open_and_forgotten_once_it_is_not` | `screens/inbox/inbox_tests.blood` "an item is answered with an option or in own words, once, and the words stay when they weren't sent" |
| `mac/src/screens/bridge/tests.rs` `an_agents_open_form_goes_once_it_asks_nothing_any_more` | `screens/bridge/forms_tests.blood` "an answer is for the request that was on screen, and for no other one" |
| `mac/src/screens/bridge/tests.rs` `a_stopped_app_says_that_nothing_was_sent` | later: step 8: the window: a message that goes outside says when nothing was sent |
| `mac/src/screens/bridge/tests.rs` `the_demo_has_no_one_to_stop` | later: step 8: the window: a message that goes outside says when nothing was sent |
| `mac/src/screens/bridge/tests.rs` `a_redraw_or_an_arrow_key_orders_nothing_again` | `screens/bridge/bridge_tests.blood` "a redraw or an arrow lists nothing again, and a card is the user's once its coordinator had it long enough" |
| `mac/src/screens/bridge/goldens.rs` `an_agents_request` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `a_missions_question` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `a_paused_mission` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `an_inbox_item` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `a_finished_card` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `a_failed_card` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `by_board` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `a_narrow_window` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `nothing_waits` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `an_agents_question_to_answer` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `an_agents_request_while_it_is_read` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `an_agents_request_that_is_gone` | later: step 8: its picture, at the end of the step |
| `mac/src/screens/bridge/goldens.rs` `an_agents_request_that_cant_be_read` | later: step 8: its picture, at the end of the step |
