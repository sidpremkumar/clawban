# The missions over a chat

The tabs, the proposal, the plan, the build and the closing checks are `screens.missions`. What a press does to a mission is done by the rules of `missions`.

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/missions/asks.rs` `what_goes_on_is_named_and_left_to_the_user` | `screens/missions/missions_tests.blood` "the sentences count what they speak of" |
| `mac/src/screens/missions/tabs.rs` `a_tab_says_that_it_asks_before_how_far_it_is` | `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it" |
| `mac/src/screens/missions/header.rs` `it_says_how_many_decisions_wait` | `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it" |
| `mac/src/screens/missions/header.rs` `a_folded_mission_goes_on_to_its_wave_or_its_stage` | `screens/missions/missions_tests.blood` "a folded mission keeps what it waits for in reach, and says what goes on" |
| `mac/src/screens/missions/tray.rs` `the_board_asks_the_first_decision_of_each_mission_under_way` | `screens/missions/missions_tests.blood` "a question is answered once, by a click, its number or own words, and a refusal is beside it" |
| `mac/src/screens/missions/tray.rs` `the_tray_leaves_the_chat_most_of_the_panel` | `screens/missions/missions_tests.blood` "it takes no more of the panel than it needs, and half of it at most" |
| `mac/src/screens/missions/build.rs` `a_wave_says_what_starts_and_what_waits` | `screens/missions/missions_tests.blood` "a Continue says what starts at once, what waits, and what goes on once it is pressed" |
| `mac/src/screens/missions/plan_facts.rs` `replaced_criteria_dont_count_and_those_met_on_an_older_commit_count_apart` | `screens/missions/missions_tests.blood` "the sentences count what they speak of" |
| `mac/src/screens/missions/state.rs` `a_new_review_opens_on_its_own_worst_lens` | `screens/missions/missions_tests.blood` "a review opens on its worst lens, and a new one on its own" |
| `mac/src/screens/missions/overview.rs` `the_details_say_how_much_they_hold` | `screens/missions/missions_tests.blood` "the sentences count what they speak of" |
| `mac/src/screens/missions/stages.rs` `a_long_scope_keeps_its_ends` | `screens/missions/missions_tests.blood` "the sentences count what they speak of" |
| `mac/src/screens/missions/crew.rs` `a_long_board_shows_its_newest_messages_and_earlier_ones_on_request` | `screens/inbox/crew_tests.blood` "a long message board shows its newest, earlier ones on request, and stays where the user reads" |
| `mac/src/screens/missions/crew_tests.rs` `a_message_stays_on_the_board_and_goes_to_the_captain` | `screens/inbox/crew_tests.blood` "a message goes once to the captain or to a mission's mate, and only to one who is there" |
| `mac/src/screens/missions/crew_tests.rs` `a_message_to_a_missions_mate_is_tagged_with_the_mission` | `screens/inbox/crew_tests.blood` "a message goes once to the captain or to a mission's mate, and only to one who is there" |
| `mac/src/screens/missions/crew_tests.rs` `a_blank_message_is_neither_kept_nor_sent` | `screens/inbox/crew_tests.blood` "a message goes once to the captain or to a mission's mate, and only to one who is there" |
| `mac/src/screens/missions/crew_tests.rs` `a_message_that_couldnt_be_sent_comes_back_to_the_box` | `screens/inbox/crew_tests.blood` "a message that couldn't be sent stays in the box, and so does what is typed after it or on another board" |
| `mac/src/screens/missions/crew_tests.rs` `the_tab_opens_the_message_board_and_another_tab_closes_it` | `screens/inbox/crew_tests.blood` "the message board shows who told whom, about which mission, and says when there is nothing" |
| `mac/src/screens/missions/tests.rs` `a_mission_goes_from_its_proposal_to_an_approved_plan` | `screens/missions/missions_tests.blood` "only the plan that stood before the user is approved or sent back" |
| `mac/src/screens/missions/tests.rs` `a_proposal_runs_as_picked_or_is_declined` | `screens/missions/missions_tests.blood` "a proposal runs as picked or is declined, and nothing begins by itself" |
| `mac/src/screens/missions/tests.rs` `a_plan_goes_back_with_what_is_missing` | `screens/missions/missions_tests.blood` "what the user typed stays until the engine has it" |
| `mac/src/screens/missions/tests.rs` `a_plan_is_only_approved_without_its_review_after_asking` | `screens/missions/missions_tests.blood` "a plan is only approved without its review after asking" |
| `mac/src/screens/missions/tests.rs` `an_amendment_is_approved_or_rejected_by_the_user` | `screens/missions/missions_tests.blood` "a change to an approved plan is the user's, one by one, and nothing presses it twice" |
| `mac/src/screens/missions/tests.rs` `a_paused_build_goes_on_when_the_user_says_so` | `screens/missions/missions_tests.blood` "a folded mission keeps what it waits for in reach, and says what goes on" |
| `mac/src/screens/missions/tests.rs` `a_mate_is_asked_for_the_plans_canvas_once` | `screens/missions/missions_tests.blood` "a mission's coordinator is asked for its canvas once, and one that is there opens" |
| `mac/src/screens/missions/tests.rs` `the_closing_checks_run_again_or_are_waived` | `screens/missions/missions_tests.blood` "the closing checks run again, or the user finishes without them after a question" |
| `mac/src/screens/missions/tests.rs` `a_mission_is_cancelled_from_any_open_phase` | `screens/missions/missions_tests.blood` "a mission is cancelled from its menu, after it said what that touches" |
| `mac/src/screens/missions/tests.rs` `a_tab_shows_its_mission_and_the_filter_goes_with_it` | `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it" |
| `mac/src/screens/missions/tests.rs` `a_question_says_whose_it_is_except_on_its_missions_own_tab` | `screens/missions/missions_tests.blood` "a question is answered once, by a click, its number or own words, and a refusal is beside it" |
| `mac/src/screens/missions/tests.rs` `a_command_click_on_a_tab_mentions_the_mission` | `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it" |
| `mac/src/screens/missions/tests.rs` `a_link_and_the_yard_make_a_mission_the_live_one` | `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `mac/src/screens/missions/tests.rs` `a_link_to_a_proposal_does_not_make_it_the_live_one` | `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it" |
| `mac/src/screens/missions/tests.rs` `the_yard_shows_the_boards_chat_once_a_mission_is_over` | `mac/yard_tests.blood` "from the workbench a mission leads back to the board and to the next one, and one that is done comes back" |
| `mac/src/screens/missions/tests.rs` `the_bridge_moves_a_mission_on_as_its_own_tab_does` | `screens/bridge/forms_tests.blood` "a Continue lets go the stages on screen, once, and Return alone doesn't press it" |
| `mac/src/screens/missions/tests.rs` `a_folded_mission_keeps_what_it_waits_for` | `screens/missions/missions_tests.blood` "a folded mission keeps what it waits for in reach, and says what goes on" |
| `mac/src/screens/missions/tests.rs` `each_question_of_a_mission_keeps_its_own_answer` | `screens/missions/missions_tests.blood` "a number that is held answers no second question, one out of view has none, and each keeps its own words" |
| `mac/src/screens/missions/tests.rs` `tab_reaches_the_boards_own_tab` | `screens/missions/missions_tests.blood` "Tab reaches all that a build, the checks, a folded mission and the board's own tab ask" |
| `mac/src/screens/missions/tests.rs` `tab_reaches_what_a_mission_asks` | `screens/missions/missions_tests.blood` "a question is answered once, by a click, its number or own words, and a refusal is beside it" |
| `mac/src/screens/missions/tests.rs` `tab_reaches_a_folded_mission` | `screens/missions/missions_tests.blood` "Tab reaches all that a build, the checks, a folded mission and the board's own tab ask" |
| `mac/src/screens/missions/tests.rs` `tab_reaches_a_plan_to_approve` | `screens/missions/missions_tests.blood` "every control is reached with Tab, has a name, and gets the focus back" |
| `mac/src/screens/missions/tests.rs` `tab_reaches_an_amendment` | `screens/missions/missions_tests.blood` "Tab reaches all that a build, the checks, a folded mission and the board's own tab ask" |
| `mac/src/screens/missions/tests.rs` `tab_reaches_the_closing_checks` | `screens/missions/missions_tests.blood` "Tab reaches all that a build, the checks, a folded mission and the board's own tab ask" |
| `mac/src/screens/missions/tests.rs` `tab_reaches_the_message_board` | `screens/inbox/crew_tests.blood` "Tab reaches the message board, and its box and menu can be left by the keyboard" |
| `mac/src/screens/missions/tests.rs` `tab_reaches_what_is_asked_first` | `screens/missions/missions_tests.blood` "a question is answered once, by a click, its number or own words, and a refusal is beside it" |
| `mac/src/screens/missions/tests.rs` `a_popover_opens_and_closes_with_the_keyboard` | `screens/missions/missions_tests.blood` "every control is reached with Tab, has a name, and gets the focus back" |
| `mac/src/screens/missions/workbench/bay.rs` `the_bay_says_what_the_mate_does_before_what_it_waits_for` | `screens/missions/bench_tests.blood` "how far a mission is and what its mate does are in a few words" |
| `mac/src/screens/missions/workbench/blueprint.rs` `criteria_met_on_an_older_commit_are_counted_apart` | `screens/missions/bench_tests.blood` "how far a mission is and what its mate does are in a few words" |
| `mac/src/screens/missions/workbench/claw.rs` `a_crate_says_the_answer_in_a_few_words` | `mac/claw_tests.blood` "a crate says the answer in a few words" |
| `mac/src/screens/missions/workbench/claw.rs` `it_leans_the_same_both_ways_and_never_far` | `board/claw_tests.blood` "what is no card is carried from its middle to a point, and leans the same both ways" |
| `mac/src/screens/missions/workbench/claw.rs` `with_less_motion_or_nowhere_to_go_the_answer_is_there_at_once` | `mac/claw_tests.blood` "only what the engine took is carried, and with less motion or nowhere to go it is there at once" |
| `mac/src/screens/missions/workbench/claw.rs` `a_crate_is_carried_to_the_bay_and_the_note_goes_away` | `mac/claw_tests.blood` "a crate is carried to the mate, whose badge says so for a while, and a second one takes the claw over" |
| `mac/src/screens/missions/workbench/claw.rs` `a_second_answer_takes_the_claw_over` | `mac/claw_tests.blood` "a crate is carried to the mate, whose badge says so for a while, and a second one takes the claw over" |
| `mac/src/screens/missions/workbench/rail.rs` `the_open_chat_leaves_room_for_what_is_asked` | `screens/missions/bench_tests.blood` "the chat is folded while there is something to decide, until the user shows it or writes in it" |
| `mac/src/screens/missions/workbench/tests.rs` `tab_reaches_every_control` | `screens/missions/bench_tests.blood` "Tab reaches all of the workbench" |
| `mac/src/screens/missions/workbench/tests.rs` `an_agent_that_is_gone_leaves_the_workbench_as_it_was` | `mac/workbench_tests.blood` "the canvas goes with the chat it stands beside, and is back with it" |
| `mac/src/screens/missions/workbench/tests.rs` `it_lays_out_with_its_blueprint_and_what_it_asks` | `screens/missions/bench_tests.blood` "the workbench has the plan at the left and the one thing it asks at the right", `mac/workbench_tests.blood` "a mission without a canvas has the workbench too, with its plan, and a canvas that comes takes its place" |
| `mac/src/screens/missions/workbench/tests.rs` `a_number_key_answers_and_the_next_question_is_asked` | `screens/missions/bench_tests.blood` "a number answers the question that goes first, once, and the next one is asked" |
| `mac/src/screens/missions/workbench/tests.rs` `a_question_further_back_can_go_first` | `screens/missions/bench_tests.blood` "a number answers the question that goes first, once, and the next one is asked" |
| `mac/src/screens/missions/workbench/tests.rs` `numbers_typed_in_the_chat_answer_nothing` | `screens/missions/bench_tests.blood` "no number answers while the user types, holds a key, is asked over it or looks at another window" |
| `mac/src/screens/missions/workbench/tests.rs` `the_chat_is_folded_while_something_is_asked` | `screens/missions/bench_tests.blood` "the chat is folded while there is something to decide, until the user shows it or writes in it" |
| `mac/src/screens/missions/workbench/tests.rs` `the_claw_takes_an_answer_to_the_mate` | `mac/workbench_tests.blood` "the claw takes an answer and an approved plan to the mate, once the engine has them, and another mission ends that" |
| `mac/src/screens/missions/workbench/tests.rs` `an_approved_plan_is_carried_too` | `mac/workbench_tests.blood` "the claw takes an answer and an approved plan to the mate, once the engine has them, and another mission ends that" |
| `mac/src/screens/missions/workbench/tests.rs` `another_mission_starts_afresh` | `screens/missions/bench_tests.blood` "a number answers the question that goes first, once, and the next one is asked" |
| `mac/src/screens/missions/workbench/tests.rs` `both_ways_back_to_the_board` | `mac/workbench_tests.blood` "Workbench opens the yard with the mission's canvas beside what it asks, and both ways lead back to the board" |
| `mac/src/screens/missions/workbench/tests.rs` `the_right_side_stays_between_its_widths` | `mac/workbench_tests.blood` "the mission's column stays between its widths" |
| `mac/src/screens/missions/goldens.rs` `the_boards_own_tab` | `screens/missions/missions_tests.blood` "a build shows its stages, what was proven, and all that a Continue starts", "Tab reaches all that a build, the checks, a folded mission and the board's own tab ask" |
| `mac/src/screens/missions/goldens.rs` `a_mission_without_a_plan_yet` | `screens/missions/missions_tests.blood` "a question is answered once, by a click, its number or own words, and a refusal is beside it" |
| `mac/src/screens/missions/goldens.rs` `what_was_decided_and_assumed` | `screens/missions/missions_tests.blood` "a plan shows all that the user approves" |
| `mac/src/screens/missions/goldens.rs` `a_folded_mission` | `screens/missions/missions_tests.blood` "a folded mission keeps what it waits for in reach, and says what goes on" |
| `mac/src/screens/missions/goldens.rs` `a_plan_to_approve` | `screens/missions/missions_tests.blood` "a plan shows all that the user approves", "only the plan that stood before the user is approved or sent back" |
| `mac/src/screens/missions/goldens.rs` `a_plan_that_awaits_its_review` | `screens/missions/missions_tests.blood` "a plan shows all that the user approves" |
| `mac/src/screens/missions/goldens.rs` `a_mission_being_built` | `screens/missions/missions_tests.blood` "a build shows its stages, what was proven, and all that a Continue starts" |
| `mac/src/screens/missions/goldens.rs` `an_amendment_and_stale_proof` | `screens/missions/missions_tests.blood` "a change to an approved plan is the user's, one by one, and nothing presses it twice", "a build shows its stages, what was proven, and all that a Continue starts" |
| `mac/src/screens/missions/goldens.rs` `the_closing_checks` | `screens/missions/missions_tests.blood` "the closing checks run again, or the user finishes without them after a question" |
| `mac/src/screens/missions/goldens.rs` `cancelling_a_mission` | `screens/missions/missions_tests.blood` "a mission is cancelled from its menu, after it said what that touches" |
| `mac/src/screens/missions/goldens.rs` `the_message_board` | `screens/inbox/crew_tests.blood` "the message board shows who told whom, about which mission, and says when there is nothing" |
| `mac/src/screens/missions/goldens.rs` `an_empty_message_board` | `screens/inbox/crew_tests.blood` "the message board shows who told whom, about which mission, and says when there is nothing" |
| `mac/src/screens/missions/goldens.rs` `approving_without_the_review` | `screens/missions/missions_tests.blood` "a plan is only approved without its review after asking" |
| `mac/src/screens/missions/goldens.rs` `the_workbench_with_a_canvas` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/missions/bench_tests.blood` and `mac/workbench_tests.blood` |
| `mac/src/screens/missions/goldens.rs` `the_workbench_with_decisions_in_a_queue` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/missions/bench_tests.blood` and `mac/workbench_tests.blood` |
| `mac/src/screens/missions/goldens.rs` `the_workbench_with_a_plan_to_approve` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/missions/bench_tests.blood` and `mac/workbench_tests.blood` |
| `mac/src/screens/missions/goldens.rs` `the_workbench_of_a_build` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/missions/bench_tests.blood` and `mac/workbench_tests.blood` |
| `mac/src/screens/missions/goldens.rs` `the_workbench_with_the_closing_checks` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/missions/bench_tests.blood` and `mac/workbench_tests.blood` |
| `mac/src/screens/missions/goldens.rs` `the_workbench_with_nothing_to_decide` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/missions/bench_tests.blood` and `mac/workbench_tests.blood` |
