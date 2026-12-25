# The board

The tests of `clawban-kit/src/board/` and of the Mac's board screen. The board of `blood/board` takes made-up cards and says what the
user did; what it needs from the engine or from other screens waits for their steps.

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/board/card_tests.rs` `a_cards_height_is_what_card_height_says` | not covered: no height is computed twice: the list takes each card's from the layout. See `board/board_tests.blood` "long titles and larger text stay inside their card, and nothing runs over the column" |
| `clawban-kit/src/board/card_tests.rs` `a_card_stays_compact_with_five_hundred_pull_requests` | `board/board_tests.blood` "five hundred pull requests are one line of a card" |
| `clawban-kit/src/board/card_tests.rs` `its_buttons_are_pressed_by_pointer_and_keyboard` | later: step 8: the badge that opens the parent and the pencil that opens the title. The other buttons are in `board/board_tests.blood` "a card's buttons are pressed by pointer and by keyboard" |
| `clawban-kit/src/board/card_tests.rs` `a_screen_reader_finds_every_control` | later: step 8: the buttons for the status, the title and the issue. The others are in `board/board_tests.blood` "what a screen reader hears of columns, cards and their buttons" |
| `clawban-kit/src/board/claw.rs` `arms_open_outward_and_stay_in_the_box` | `board/claw_tests.blood` "the arms open outward and stay in their box, and the fingers are inside the claw" |
| `clawban-kit/src/board/claw.rs` `the_card_swings_from_the_top_of_the_cable` | `board/claw_tests.blood` "it leans with the pointer up to a limit, and a pause forgets the speed". The claw leans and the card stays level, as Blood can't turn text |
| `clawban-kit/src/board/claw.rs` `it_carries_what_an_app_puts_in_it` | later: step 8: the mission's screen, which has a claw of its own |
| `clawban-kit/src/board/claw.rs` `a_card_keeps_its_place_whatever_the_claw_over_it_does` | `board/claw_tests.blood` "a card is taken, carried over the others and put down, in two or three seconds" |
| `clawban-kit/src/board/column_tests.rs` `a_click_opens_a_card_and_return_opens_the_focused_one` | `board/board_tests.blood` "a click opens a card and moves nothing, and a pointer that barely moves is a click", `board/board_tests.blood` "a card moves with the keyboard alone, and says where it is" |
| `clawban-kit/src/board/column_tests.rs` `a_title_is_edited_where_it_stands` | `board/board_tests.blood` "a title is edited where it stands: Return and leaving save it, Escape doesn't" |
| `clawban-kit/src/board/column_tests.rs` `escape_leaves_a_columns_name_as_it_was` | `board/board_tests.blood` "a title is edited where it stands: Return and leaving save it, Escape doesn't", `board/board_tests.blood` "a double click on its header renames a column" |
| `clawban-kit/src/board/column_tests.rs` `new_cards_are_typed_one_after_another` | `board/board_tests.blood` "new cards are typed one after another" |
| `clawban-kit/src/board/column_tests.rs` `a_column_collapses_to_a_strip_and_opens_again` | `board/board_tests.blood` "a card lands at the top of a collapsed column, which opens again", `board/board_tests.blood` "a card's menu and a column's do what they say, and only what they can" |
| `clawban-kit/src/board/column_tests.rs` `columns_and_their_cards_grow_with_the_zoom` | `board/board_tests.blood` "long titles and larger text stay inside their card, and nothing runs over the column" |
| `clawban-kit/src/board/column_tests.rs` `the_claw_carries_a_card_the_data_moved` | `board/board_tests.blood` "the claw carries a card that somebody else moved, and at rest nothing asks for a frame" |
| `clawban-kit/src/board/column_tests.rs` `a_new_card_just_appears_and_a_traveller_is_carried` | later: step 6: cards from other boards. That a new card just appears is in `board/board_tests.blood` "a new card just appears, and one in hand that somebody moves is let go of without a claw" |
| `clawban-kit/src/board/column_tests.rs` `a_drop_in_another_column_is_an_arrival` | later: step 8: the spark of a Done column, which counts arrivals |
| `clawban-kit/src/board/column_tests.rs` `only_the_column_that_changed_is_scanned_again` | `board/board_tests.blood` "new cards cost only what changed: every other height stays as it was laid out" |
| `clawban-kit/src/board/column_tests.rs` `a_height_that_changes_out_of_sight_moves_the_cards_below_it` | not covered: heights out of sight aren't kept in step; a card is measured when it comes into sight, and `board/board_tests.blood` "new cards over those on screen don't move them" checks that what is on screen stays |
| `clawban-kit/src/board/column_tests.rs` `a_first_card_moves_nothing_but_the_foot` | not covered: it counts Rune's warnings about keys, which Blood doesn't have |
| `clawban-kit/src/board/column_tests.rs` `a_column_says_how_many_cards_it_has` | `board/board_tests.blood` "what a screen reader hears of columns, cards and their buttons" |
| `clawban-kit/src/board/dent.rs` `dents_sit_under_the_fingers` | `board/claw_tests.blood` "only the upper edge gives way, under the fingers and nowhere else" |
| `clawban-kit/src/board/dent.rs` `only_the_top_edge_gives_way` | `board/claw_tests.blood` "only the upper edge gives way, under the fingers and nowhere else" |
| `clawban-kit/src/board/drag.rs` `a_press_lifts_the_card_only_once_it_travels` | `board/drag_tests.blood` "a press lifts only once it travels, and one that doesn't moves nothing" |
| `clawban-kit/src/board/drag.rs` `moves_across_columns_and_only_a_new_slot_retargets` | `board/drag_tests.blood` "a drop commits, lands and says so; a cancel or a drop over nothing puts it back" |
| `clawban-kit/src/board/drag.rs` `a_drop_commits_then_settles` | `board/drag_tests.blood` "a drop commits, lands and says so; a cancel or a drop over nothing puts it back" |
| `clawban-kit/src/board/drag.rs` `cancelling_or_dropping_outside_puts_the_card_back` | `board/drag_tests.blood` "a drop commits, lands and says so; a cancel or a drop over nothing puts it back", `board/board_tests.blood` "Escape, a drop outside the board and a lost pointer put the card back" |
| `clawban-kit/src/board/drag.rs` `settling_ends_with_its_own_attempt_or_a_new_press` | `board/drag_tests.blood` "a landing ends with its own attempt, and events out of place change nothing", `board/board_tests.blood` "a landing card can be caught again" |
| `clawban-kit/src/board/drag.rs` `the_keyboard_lifts_steps_drops_and_cancels_aloud` | `board/drag_tests.blood` "the keyboard lifts, steps, drops and cancels aloud" |
| `clawban-kit/src/board/drag.rs` `events_out_of_place_change_nothing` | `board/drag_tests.blood` "a landing ends with its own attempt, and events out of place change nothing" |
| `clawban-kit/src/board/face.rs` `what_puts_a_line_over_the_title` | later: step 6: "settled" and the mark of a card that is only on this Mac. The rest is in `board/board_tests.blood` "a line over the title when there is something for it, and the due date by the Start button when there is one" |
| `clawban-kit/src/board/face.rs` `a_stuck_loop_says_its_headline_once` | `board/board_tests.blood` "a stuck loop says its headline once" |
| `clawban-kit/src/board/face.rs` `subtasks_in_words` | later: step 6: cancelled subtasks, which the board isn't given yet. The rest is in `board/words_tests.blood` "subtasks in words" |
| `clawban-kit/src/board/face.rs` `initials_are_the_first_two_words` | `board/words_tests.blood` "initials are the first letters of two words", `board/board_tests.blood` "who an issue is assigned to" |
| `clawban-kit/src/board/flight.rs` `it_lands_on_the_cards_row_when_that_is_in_sight` | `board/board_tests.blood` "the claw carries a card that somebody else moved, and at rest nothing asks for a frame" |
| `clawban-kit/src/board/flight.rs` `a_row_out_of_sight_lands_at_the_near_end_of_its_column` | `board/claw_tests.blood` "one from out of sight comes from above, one whose row is out of sight fades, one without a column flies away" |
| `clawban-kit/src/board/flight.rs` `a_column_off_the_board_has_no_landing` | `board/claw_tests.blood` "one from out of sight comes from above, one whose row is out of sight fades, one without a column flies away" |
| `clawban-kit/src/board/flight.rs` `a_card_is_taken_carried_and_put_down` | `board/claw_tests.blood` "a card is taken, carried over the others and put down, in two or three seconds" |
| `clawban-kit/src/board/flight.rs` `a_card_from_elsewhere_comes_down_from_above` | `board/claw_tests.blood` "one from out of sight comes from above, one whose row is out of sight fades, one without a column flies away" |
| `clawban-kit/src/board/flight.rs` `a_card_whose_place_is_not_on_the_board_flies_away` | `board/claw_tests.blood` "one from out of sight comes from above, one whose row is out of sight fades, one without a column flies away" |
| `clawban-kit/src/board/flight.rs` `a_landing_that_keeps_moving_is_followed_three_times_and_no_more` | `board/claw_tests.blood` "a landing that moves while the card is in the air is where it lands". It is followed all the way, so there is nothing to try again |
| `clawban-kit/src/board/flight.rs` `it_leans_back_from_the_way_it_goes` | `board/claw_tests.blood` "a card is taken, carried over the others and put down, in two or three seconds" |
| `clawban-kit/src/board/flight.rs` `a_card_is_carried_clear_of_both_ends_and_never_off_the_top` | `board/claw_tests.blood` "it is carried clear of both ends and never off the top, and long ways take no longer than short ones by much" |
| `clawban-kit/src/board/flights.rs` `arrivals_count_per_column_and_skip_cards_that_left_the_board` | later: step 8: the spark of a Done column, which counts arrivals |
| `clawban-kit/src/board/flights.rs` `a_flight_ends_with_its_card_in_the_column` | `board/board_tests.blood` "the claw carries a card that somebody else moved, and at rest nothing asks for a frame" |
| `clawban-kit/src/board/flights.rs` `more_than_a_few_at_once_just_slide` | `board/board_tests.blood` "more than a few at once are simply there, one moved again goes on from the air, and less motion sends no claw" |
| `clawban-kit/src/board/flights.rs` `a_card_moved_again_in_the_air_goes_on_to_its_new_column` | `board/board_tests.blood` "a card moved again halfway across, or as it is set down, goes on from there and stays in the claw", `board/board_tests.blood` "one moved again before the claw has lifted it waits where it is, and one that has landed is fetched by a new claw" |
| `clawban-kit/src/board/flights.rs` `the_old_column_keeps_a_cards_room_until_the_claw_lifts_it` | `board/board_tests.blood` "the claw carries a card that somebody else moved, and at rest nothing asks for a frame" |
| `clawban-kit/src/board/frames.rs` `a_frame_follows_the_scroll_without_registering_again` | not covered: no frames are kept beside the layout: a drop goes by the rows it had last |
| `clawban-kit/src/board/frames.rs` `unknown_and_undrawn_columns_have_no_frame` | not covered: no frames are kept beside the layout: a drop goes by the rows it had last |
| `clawban-kit/src/board/frames.rs` `a_removed_column_is_never_a_target` | `board/board_tests.blood` "the column under a card in hand may go: the card is over nothing, or back over its place" |
| `clawban-kit/src/board/model.rs` `moves_within_a_column_and_into_an_empty_one` | `board/words_tests.blood` "a move within a column and into an empty one, a column's move, and stale ones that change nothing" |
| `clawban-kit/src/board/model.rs` `a_stale_move_changes_nothing` | `board/words_tests.blood` "a move within a column and into an empty one, a column's move, and stale ones that change nothing" |
| `clawban-kit/src/board/moving_tests.rs` `the_columns_it_passes_step_aside_and_the_gap_opens_where_it_lands` | `board/board_tests.blood` "a column is dragged past those whose middle it passed, and the gap is where it lands" |
| `clawban-kit/src/board/moving_tests.rs` `it_follows_the_hand_at_once_and_springs_into_the_gap` | `board/board_tests.blood` "a column is dragged past those whose middle it passed, and the gap is where it lands". That it springs is to be seen in `scripts/drive/cases/board/drag.txt` |
| `clawban-kit/src/board/moving_tests.rs` `its_frames_stay_where_the_columns_rest` | not covered: no frames are kept beside the layout: a drop goes by the rows it had last |
| `clawban-kit/src/board/moving_tests.rs` `a_column_held_near_a_side_scrolls_the_board` | `board/board_tests.blood` "the board scrolls sideways to columns out of sight, for a card and for a column" |
| `clawban-kit/src/board/moving_tests.rs` `a_column_that_is_gone_moves_nothing` | `board/board_tests.blood` "a column in hand: others may go or come before it, and it may go itself" |
| `clawban-kit/src/board/next_bar.rs` `it_drops_what_matters_least_as_it_narrows` | `board/bars_tests.blood` "the line drops what matters least as it narrows, and says a failed sync at every width without its ends meeting" |
| `clawban-kit/src/board/next_bar.rs` `a_failed_sync_is_said_at_every_width_and_nothing_runs_over_the_edge` | `board/bars_tests.blood` "the line drops what matters least as it narrows, and says a failed sync at every width without its ends meeting" |
| `clawban-kit/src/board/next_bar.rs` `the_first_card_and_the_others_are_a_press_away` | `board/bars_tests.blood` "the first card, the others and the counts are a press away" |
| `clawban-kit/src/board/next_bar.rs` `what_comes_and_goes_moves_nothing_else` | not covered: each part of the line has a name of its own, by which Blood finds it again |
| `clawban-kit/src/board/pr.rs` `one_pull_request` | `board/words_tests.blood` "one pull request in words" |
| `clawban-kit/src/board/pr.rs` `several_pull_requests_and_the_compact_form` | `board/words_tests.blood` "several pull requests, the short form, and the icon of the most pressing one" |
| `clawban-kit/src/board/pr.rs` `the_icon_is_the_most_pressing_state` | `board/words_tests.blood` "several pull requests, the short form, and the icon of the most pressing one" |
| `clawban-kit/src/board/sortable_probe.rs` `a_card_reorders_within_its_own_list` | not covered: they try out a part of Rune that neither app uses |
| `clawban-kit/src/board/sortable_probe.rs` `a_card_dropped_on_another_list_never_reaches_it` | not covered: they try out a part of Rune that neither app uses |
| `clawban-kit/src/board/sortable_probe.rs` `groups_move_cards_between_them_but_are_stacked_not_side_by_side` | not covered: they try out a part of Rune that neither app uses |
| `clawban-kit/src/board/sortable_probe.rs` `only_the_pointers_height_picks_the_group` | not covered: they try out a part of Rune that neither app uses |
| `clawban-kit/src/board/stack.rs` `a_slot_opens_under_every_card_whose_middle_is_above` | `board/board_tests.blood` "the others make room, and the card lands exactly where the gap was" |
| `clawban-kit/src/board/stack.rs` `the_held_card_takes_no_room_in_its_own_column` | `board/board_tests.blood` "the others make room, and the card lands exactly where the gap was" |
| `clawban-kit/src/board/stack.rs` `the_slot_agrees_with_a_card_by_card_scan` | not covered: there is only the scan: of the rows in sight |
| `clawban-kit/src/board/stack.rs` `cards_slide_to_where_the_drop_will_put_them` | `board/board_tests.blood` "the others make room, and the card lands exactly where the gap was" |
| `clawban-kit/src/board/swing.rs` `leans_with_the_pointer_up_to_a_limit` | `board/claw_tests.blood` "it leans with the pointer up to a limit, and a pause forgets the speed" |
| `clawban-kit/src/board/swing.rs` `a_pause_forgets_the_speed` | `board/claw_tests.blood` "it leans with the pointer up to a limit, and a pause forgets the speed" |
| `clawban-kit/src/board/touch_tests.rs` `a_swipe_that_starts_on_a_card_scrolls_its_column` | later: step 9: the board on an iPhone |
| `clawban-kit/src/board/touch_tests.rs` `a_held_card_comes_up_and_moves_with_the_finger` | later: step 9: the board on an iPhone |
| `clawban-kit/src/board/touch_tests.rs` `a_tap_opens_a_card` | later: step 9: the board on an iPhone |
| `clawban-kit/src/board/touch_tests.rs` `a_column_is_as_wide_as_asked_and_says_so_when_it_is_empty` | later: step 9: the board on an iPhone |
| `clawban-kit/src/board/touch_tests.rs` `a_column_without_controls_has_no_buttons` | later: step 9: the board on an iPhone |
| `clawban-kit/src/board/touch_tests.rs` `the_iphones_board_rests_on_a_column_and_the_macs_wherever_it_stops` | later: step 9: the board on an iPhone |
| `clawban-kit/src/board/view_tests.rs` `a_card_goes_to_any_other_column` | `board/board_tests.blood` "a card goes to another column, into an empty one, and past the end of one" |
| `clawban-kit/src/board/view_tests.rs` `a_card_lands_in_an_empty_column_and_past_the_end_of_one` | `board/board_tests.blood` "a card goes to another column, into an empty one, and past the end of one" |
| `clawban-kit/src/board/view_tests.rs` `the_cards_below_make_room_and_the_card_lands_in_the_gap` | `board/board_tests.blood` "the others make room, and the card lands exactly where the gap was" |
| `clawban-kit/src/board/view_tests.rs` `escape_puts_the_card_back` | `board/board_tests.blood` "Escape, a drop outside the board and a lost pointer put the card back" |
| `clawban-kit/src/board/view_tests.rs` `a_click_moves_nothing` | `board/board_tests.blood` "a click opens a card and moves nothing, and a pointer that barely moves is a click" |
| `clawban-kit/src/board/view_tests.rs` `a_card_moves_by_keyboard_and_says_where_it_is` | `board/board_tests.blood` "a card moves with the keyboard alone, and says where it is" |
| `clawban-kit/src/board/view_tests.rs` `a_huge_column_builds_only_what_shows` | `board/board_tests.blood` "two thousand cards draw no more than two hundred, at the top and far down" |
| `clawban-kit/src/board/view_tests.rs` `a_lifted_card_keeps_the_keyboard_far_from_home` | `board/board_tests.blood` "a lifted card keeps the keyboard far from home, and its gap in sight" |
| `clawban-kit/src/board/view_tests.rs` `a_still_pointer_at_an_edge_scrolls_and_the_drag_survives` | `board/board_tests.blood` "a still pointer at an edge scrolls, faster the nearer, and the card lands where the gap is" |
| `clawban-kit/src/board/view_tests.rs` `a_moving_pointer_at_an_edge_scrolls_as_fast_as_a_still_one` | not covered: both go by the same clock, `board/board_tests.blood` "a still pointer at an edge scrolls, faster the nearer, and the card lands where the gap is"; moving isn't timed on its own |
| `clawban-kit/src/board/view_tests.rs` `the_board_scrolls_sideways_to_columns_out_of_view` | `board/board_tests.blood` "the board scrolls sideways to columns out of sight, for a card and for a column" |
| `clawban-kit/src/board/view_tests.rs` `new_data_mid_drag_keeps_or_ends_the_drag` | `board/board_tests.blood` "the column under a card in hand may lose cards: it lands at the end of what is left", `board/board_tests.blood` "the column under a card in hand may go: the card is over nothing, or back over its place", `board/board_tests.blood` "columns may change places under a card in hand: it lands in the one it was over", `board/board_tests.blood` "what is in hand stays there when others come over it, and Escape leaves it where it is now", `board/board_tests.blood` "a card that somebody else moves or deletes while it is in hand is let go of, and nothing is saved", `board/board_tests.blood` "whatever comes in whatever order, what is in hand and what is typed into exists", `board/board_tests.blood` "and in two more orders" |
| `clawban-kit/src/board/view_tests.rs` `a_lifted_card_goes_home_when_focus_leaves_the_board` | `board/board_tests.blood` "a lifted card goes home when the focus leaves the board" |
| `clawban-kit/src/board/view_tests.rs` `a_dragged_card_leans_the_way_it_goes_and_straightens_when_it_stops` | `board/board_tests.blood` "the claw over a card in hand hangs straight again when the pointer rests, and then nothing asks for a frame". The claw leans and the card stays level, as Blood can't turn text |
| `clawban-kit/src/board/view_tests.rs` `a_moved_card_can_be_dragged_again` | `board/board_tests.blood` "the others make room, and the card lands exactly where the gap was" |
| `clawban-kit/src/board/view_tests.rs` `a_long_column_takes_a_card_anywhere_in_what_shows` | `board/board_tests.blood` "a still pointer at an edge scrolls, faster the nearer, and the card lands where the gap is", `board/board_tests.blood` "the wheel scrolls the column under the card in hand, and it still lands in the gap" |
| `clawban-kit/src/board/view_tests.rs` `a_press_before_the_board_is_drawn_starts_nothing` | not covered: only a view that was laid out hears a press |
| `clawban-kit/src/board/view_tests.rs` `another_board_with_the_same_cards_shows_its_own_heights` | not covered: each board has its own lists, and nothing outside keeps heights |
| `clawban-kit/src/board/view_tests.rs` `a_landing_card_can_be_caught_again` | `board/board_tests.blood` "a landing card can be caught again" |
| `clawban-kit/src/board/view_tests.rs` `a_clicked_card_is_the_one_the_keyboard_picks_up` | `board/board_tests.blood` "a click opens a card and moves nothing, and a pointer that barely moves is a click" |
| `clawban-kit/src/board/view_tests.rs` `a_press_near_an_edge_scrolls_nothing_until_the_card_lifts` | `board/board_tests.blood` "a press near an edge scrolls nothing until the card lifts" |
| `clawban-kit/src/board/view_tests.rs` `rune_lets_one_element_hear_a_click_and_a_drag` | not covered: about Rune. Here one handler tells them apart, `board/board_tests.blood` "a click opens a card and moves nothing, and a pointer that barely moves is a click" |
| `clawban-kit/src/board/view_tests.rs` `escape_works_after_an_edge_scroll_took_the_cards_row_away` | `board/board_tests.blood` "Escape works after scrolling took the card's old place out of sight" |
| `mac/src/screens/board/speed_tests.rs` `large_boards_keep_their_frames_short` | not covered: card 3c times both apps; `board/board_tests.blood` "two thousand cards draw no more than two hundred, at the top and far down" checks why it can be short |
| `mac/src/screens/board/ref_tests.rs` `the_cards_are_these_in_this_order` | `board/lists_tests.blood` "the cards behind a count are by column, those at work in one list, and a mission has only its own" |
| `mac/src/screens/board/ref_tests.rs` `a_redraw_lists_no_cards_again` | not covered: drawing lists nothing: the rows are made in `List.show` and when a tab is picked |
| `mac/src/screens/board/ref_tests.rs` `the_popover_shows_what_changed_behind_it` | `board/lists_tests.blood` "the keys go through the rows, copy and open one, and Escape gives the keyboard back" |
| `mac/src/screens/board/ref_tests.rs` `time_alone_makes_a_row_again` | not covered: a row says what its card says, which whoever keeps the cards works out again when the time changes it |
| `mac/src/screens/board/header_drag.rs` `a_column_lands_past_those_whose_middle_it_passed` | `board/board_tests.blood` "a column is dragged past those whose middle it passed, and the gap is where it lands" |
| `mac/src/screens/board/header_drag.rs` `a_column_that_ends_where_it_was_moves_nothing` | `board/board_tests.blood` "a column that ends where it was, or hardly moved, moves nothing" |
| `mac/src/screens/board/header_drag.rs` `a_column_let_go_of_outside_the_board_goes_home` | `board/board_tests.blood` "a column is dragged past those whose middle it passed, and the gap is where it lands" |
| `mac/src/screens/board/header_drag.rs` `a_click_beside_the_columns_is_a_click_on_the_board` | `board/board_tests.blood` "a click beside the columns says so while something is open that it closes, and one on a column or a card never does" |
| `mac/src/screens/board/desk_tests.rs` `an_agent_starts_through_the_monitor_which_refuses_a_second_one` | `crew/launch_tests.blood` "a start is refused while the agent works or is starting, and where there is nowhere to work", `engine/agents_tests.blood` "one agent starts at a time on a card, and the rules see the others that are starting, also in one save" |
| `mac/src/screens/board/desk_tests.rs` `a_thread_is_settled_through_the_monitor` | `t3/act_tests.blood` "nothing gets past a dry run", `rules/noticed_tests.blood` "a thread is settled for one stay in Done, and leaving Done unsettles nothing" |
| `mac/src/screens/board/desk_tests.rs` `pull_requests_have_the_titles_the_monitor_read` | `rules/search_tests.blood` "a board lists its cards' pull requests once, and a review board what was found, by repo" |
| `mac/src/screens/board/desk_tests.rs` `triage_hears_what_the_user_looks_at` | later: step 6: agents, GitHub and triage |
| `mac/src/screens/board/desk_tests.rs` `a_runtime_that_does_not_answer_is_named_over_the_board` | later: step 6: agents, GitHub and triage |
| `mac/src/screens/board/desk_tests.rs` `the_pull_requests_say_why_github_is_silent` | later: step 6: agents, GitHub and triage |
| `mac/src/screens/board/desk_tests.rs` `the_pull_request_screens_read_github_with_the_monitors_client` | later: step 6: agents, GitHub and triage |
| `mac/src/screens/board/desk_tests.rs` `a_pasted_pull_request_names_its_card_once_github_answers` | `mac/named_tests.blood` "a card made of a pasted pull request gets its title once, from the board and from the menu bar" and "a pasted pull request's card stays as it is when the user named it since, or GitHub doesn't answer" |
| `mac/src/screens/board/desk_tests.rs` `a_pull_request_pasted_in_the_menu_bar_names_its_card_too` | `mac/named_tests.blood` "a card made of a pasted pull request gets its title once, from the board and from the menu bar" |
| `mac/src/screens/board/desk_tests.rs` `a_rex_that_is_not_running_can_be_started_from_the_banner` | later: step 6: agents, GitHub and triage |
| `mac/src/screens/board/pull_tests.rs` `the_boards_pull_requests_are_these_in_this_order` | `board/lists_tests.blood` "pull requests are by card, the most urgent first, and one of two cards is there for each" |
| `mac/src/screens/board/pull_tests.rs` `a_redraw_lists_no_pull_requests_again` | not covered: drawing lists nothing: the rows are made in `List.show` and when a tab is picked |
| `mac/src/screens/board/pull_tests.rs` `the_popover_shows_what_changed_behind_it` | `board/lists_tests.blood` "the keys go through the rows, copy and open one, and Escape gives the keyboard back" |
| `mac/src/screens/board/pull_tests.rs` `a_pull_request_of_two_cards_is_kept_for_each` | `board/lists_tests.blood` "pull requests are by card, the most urgent first, and one of two cards is there for each" |
| `mac/src/screens/board/goldens.rs` `a_board_with_agents` | `scripts/drive/cases/board/drag.txt` |
| `mac/src/screens/board/goldens.rs` `a_card_held_over_another_column` | `scripts/drive/cases/board/drag.txt` |
| `mac/src/screens/board/goldens.rs` `a_column_held_past_the_next` | `scripts/drive/cases/board/drag.txt` |
| `mac/src/screens/board/goldens.rs` `an_empty_column` | `scripts/drive/cases/board/drag.txt` |
| `mac/src/screens/board/goldens.rs` `a_board_still_loading` | later: step 8: the states of a board that is being read |
| `mac/src/screens/board/goldens.rs` `a_board_linear_isnt_connected_for` | `mac/banners_tests.blood` "a banner says what keeps a board from Linear, and which of its apps for agents doesn't answer" |
| `mac/src/screens/board/goldens.rs` `a_board_that_failed_to_sync` | `mac/banners_tests.blood` "a banner says what keeps a board from Linear, and which of its apps for agents doesn't answer" |
| `mac/src/screens/board/goldens.rs` `a_card_whose_thread_is_missing` | not covered: it is the failed state of an agent, which `scripts/drive/cases/board/drag.txt` shows |
| `mac/src/screens/board/goldens.rs` `an_agent_being_started` | `scripts/drive/cases/board/drag.txt` |
| `mac/src/screens/board/goldens.rs` `a_columns_color` | not covered: the colours are entries of the column's menu, `board/board_tests.blood` "a card's menu and a column's do what they say, and only what they can" |
| `mac/src/screens/board/goldens.rs` `the_pull_requests` | later: step 8: the bar over the board, with its counts and popovers |
| `mac/src/screens/board/goldens.rs` `the_pull_requests_without_gh` | later: step 8: the bar over the board, with its counts and popovers |
| `mac/src/screens/board/goldens.rs` `the_pull_requests_with_gh_signed_out` | later: step 8: the bar over the board, with its counts and popovers |
| `mac/src/screens/board/goldens.rs` `no_pull_requests` | later: step 8: the bar over the board, with its counts and popovers |
| `mac/src/screens/board/goldens.rs` `the_open_cards` | later: step 8: the bar over the board, with its counts and popovers |
| `mac/src/screens/board/goldens.rs` `no_working_cards` | later: step 8: the bar over the board, with its counts and popovers |
| `mac/src/screens/board/hold.rs` `watching_a_pull_request_explains_the_hold` | `rules/stays_tests.blood` "a card at work says what holds it in its column and where it goes next" |
| `mac/src/screens/board/hold.rs` `a_running_agent_with_an_open_pull_request_is_held_too` | `rules/stays_tests.blood` "a card at work says what holds it in its column and where it goes next". A column that is gone is "this column" |
| `mac/src/screens/board/hold.rs` `a_waiting_run_without_a_question_is_held` | `rules/stays_tests.blood` "a card at work says what holds it in its column and where it goes next" |
| `mac/src/screens/board/hold.rs` `nothing_holds_a_card_that_is_done_or_wants_the_user` | `rules/stays_tests.blood` "nothing holds a card whose agent is done or wants the user" |
| `mac/src/screens/board/hold.rs` `the_next_column_follows_the_pull_requests_and_auto_move` | `rules/stays_tests.blood` "a card goes where it says, and when it says nowhere it stays". The words come from the rule that moves the card |
| `mac/src/screens/board/hold.rs` `t3s_own_wording` | `rules/stays_tests.blood` "a card at work says what holds it in its column and where it goes next" |
| `mac/src/screens/board/menu_tests.rs` `the_board_options_open` | `screens/board/screen_tests.blood` "the board's menu and the menu for new things do what they say" |
| `mac/src/screens/board/menu_tests.rs` `the_other_ways_to_add_a_card_open` | `screens/board/screen_tests.blood` "the board's menu and the menu for new things do what they say" |
| `mac/src/screens/board/menu_tests.rs` `the_new_menu_over_the_sidebar_opens` | later: step 8: the menus of the window, the sidebar and the popovers |
| `mac/src/screens/board/menu_tests.rs` `a_columns_plus_opens` | later: step 8: the plus's menu, with a new session and the imports. For now it opens the field for a new card. The import button after "Add card" is in `board/board_tests.blood` "Linear is asked for by the button after Add card" |
| `mac/src/screens/board/menu_tests.rs` `a_columns_menu_opens_on_its_header` | `board/board_tests.blood` "a right click, or a click with Control, asks for the menu of what is under it" |
| `mac/src/screens/board/menu_tests.rs` `a_cards_menu_opens_on_the_card` | `board/board_tests.blood` "a right click, or a click with Control, asks for the menu of what is under it" |
| `mac/src/screens/board/menu_tests.rs` `a_cards_menu_opens_on_its_row_behind_a_count` | `board/lists_tests.blood` "a row says its card and its agent, its buttons do what they say, and an empty list says why" |
| `mac/src/screens/board/menu_tests.rs` `a_pull_requests_menu_opens_on_its_row` | later: step 8: the menus of the window, the sidebar and the popovers |
| `mac/src/screens/board/menu_tests.rs` `every_menu_offers_to_sync_only_where_linear_is_connected` | later: step 8: the menus of the window, the sidebar and the popovers |
| `mac/src/screens/board/menu_tests.rs` `a_cards_status_button_opens_a_menu_and_moves_the_card` | `board/board_tests.blood` "a card's corner has its column and its name, which open the menu of the columns and the field, and no press there opens the card"; `screens/board/screen_tests.blood` "the button in a card's corner opens the menu of the columns, which moves the card" |
| `mac/src/screens/board/next.rs` `failed_cards_come_before_questions` | `screens/board/page_tests.blood` "failed cards come before questions, and those before what is the user's turn" |
| `mac/src/screens/board/next.rs` `a_quiet_board_has_only_its_count` | `screens/board/page_tests.blood` "a quiet board has only its count" |
| `mac/src/screens/board/next.rs` `an_agent_being_started_counts_as_working_once` | `screens/board/page_tests.blood` "an agent being started counts as working once" |
| `mac/src/screens/board/next.rs` `a_picked_mission_says_how_far_it_is` | `screens/board/page_tests.blood` "a picked mission shows its cards alone and says how far it is" |
| `mac/src/screens/board/next.rs` `linear_says_its_project_then_when_it_synced_then_what_failed` | `screens/board/page_tests.blood` "Linear says its project, then when it synced, then what failed" |
| `mac/src/screens/board/tests.rs` `a_card_dragged_across_columns_lands_in_the_gap_and_stays_there_after_a_restart` | `board/board_tests.blood` "the others make room, and the card lands exactly where the gap was", `rules/moves_tests.blood` "a drop goes where it was dropped, and anyone else's move to the top", `engine/owner_tests.blood` "a change is on the disk before it is answered, and the same one again changes nothing" |
| `mac/src/screens/board/tests.rs` `escape_puts_a_held_card_back` | `board/board_tests.blood` "Escape, a drop outside the board and a lost pointer put the card back"; played in `scripts/drive/cases/board/drag.txt` |
| `mac/src/screens/board/tests.rs` `a_card_moves_with_the_keyboard_alone` | `board/board_tests.blood` "a card moves with the keyboard alone, and says where it is" |
| `mac/src/screens/board/tests.rs` `a_header_dragged_past_the_next_column_changes_their_order` | `board/board_tests.blood` "a column is dragged past those whose middle it passed, and the gap is where it lands"; played in `scripts/drive/cases/board/drag.txt` |
| `mac/src/screens/board/tests.rs` `a_click_opens_a_card_and_a_click_beside_the_columns_closes_it` | `mac/card_tests.blood` "a click opens a card in the panel's place, another takes it over, and a click beside the columns brings the panel back" |
| `mac/src/screens/board/tests.rs` `a_new_card_is_typed_into_the_to_do_column` | `screens/board/screen_tests.blood` "New Card is typed into To Do, or into the first column on show" |
| `mac/src/screens/board/tests.rs` `a_pasted_pull_request_names_the_card_after_itself` | `screens/board/page_tests.blood` "a new card takes what was typed, and a pasted pull request names it" |
| `mac/src/screens/board/tests.rs` `the_search_narrows_the_board_and_showing_a_card_clears_it` | `scripts/scenes/both_tests.blood` "the line over the board names the card that failed first, and a press shows it", and `board/bars_tests.blood` "the filter finds cards by title, issue and label, and Escape clears it" |
| `mac/src/screens/board/tests.rs` `every_entry_of_a_cards_menu_does_something` | later: step 8: the entries for other boards, hands-off, moving by itself and settling. Those there are, are in `board/board_tests.blood` "a card's menu and a column's do what they say, and only what they can" |
| `mac/src/screens/board/tests.rs` `a_cards_menu_changes_the_card_through_the_engine` | `screens/board/screen_tests.blood` "names, priorities, colours and places are commands" |
| `mac/src/screens/board/tests.rs` `a_right_click_opens_the_menu_of_what_is_under_it` | `board/board_tests.blood` "a right click, or a click with Control, asks for the menu of what is under it", `board/board_tests.blood` "a menu's entry is about the card or column it was opened on, wherever that is by then"; played in `scripts/drive/cases/board/drag.txt` |
| `mac/src/screens/board/tests.rs` `starting_and_settling_an_agent_in_the_demo_say_nothing_was_sent` | later: step 8: the search, the new-card sheet, the counts and the demo |
| `mac/src/screens/board/tests.rs` `a_columns_menu_moves_colours_and_folds_it` | `board/board_tests.blood` "a card's menu and a column's do what they say, and only what they can" |
| `mac/src/screens/board/tests.rs` `the_counts_open_their_cards_and_return_shows_one` | `scripts/scenes/both_tests.blood` "the line over the board names the card that failed first, and a press shows it", `board/lists_tests.blood` "the keys go through the rows, copy and open one, and Escape gives the keyboard back" |
| `mac/src/screens/board/tests.rs` `the_pull_requests_open_from_their_button` | `board/lists_tests.blood` "the keys go through the rows, copy and open one, and Escape gives the keyboard back" |
| `mac/src/screens/board/tests.rs` `everything_on_the_board_is_reached_with_tab_and_has_a_name` | `board/board_tests.blood` "Tab reaches every card in sight, the headers and their buttons", `board/board_tests.blood` "what a screen reader hears of columns, cards and their buttons" |
| `mac/src/screens/board/tests.rs` `a_card_that_moves_on_its_own_is_carried_and_the_flight_ends` | `board/board_tests.blood` "the claw carries a card that somebody else moved, and at rest nothing asks for a frame" |
| `mac/src/screens/board/tests.rs` `nothing_is_on_show_once_another_app_is_in_front` | `screens/board/screen_tests.blood` "another board starts without the filter and with its lists closed, and no list stays once another app is in front" |
| `mac/src/screens/board/tests.rs` `the_minutes_rest_in_a_hidden_window_and_are_made_up_for_once` | later: step 6: times are words the engine makes. That a hidden window draws nothing is played in `scripts/drive/cases/board/many.txt` |
| `mac/src/screens/board/tests.rs` `a_screen_that_times_nothing_costs_nothing` | later: step 8: the other screens. The board at rest is in `board/board_tests.blood` "a card at work has a claw and a light on its edge, and a board without one draws no frame by itself" |
| `mac/src/screens/board/tests.rs` `showing_a_card_deep_in_a_long_column_scrolls_to_it` | `board/board_tests.blood` "a card that a strip names is opened, shown and focused, also from a column out of the way" |
| `mac/src/screens/board/tests.rs` `a_drag_in_a_column_of_two_thousand_cards_keeps_its_frames_short` | not covered: card 3c times both apps. The drag is played in `scripts/drive/cases/board/many.txt` |
| `mac/src/screens/board/tests.rs` `a_card_that_is_jumped_to_has_a_ring` | later: step 8: the search, which jumps to a card |
| `mac/src/screens/board/tests.rs` `a_card_the_bar_shows_has_a_ring` | `scripts/scenes/both_tests.blood` "the line over the board names the card that failed first, and a press shows it" |
| `mac/src/screens/board/tests.rs` `a_card_a_notification_is_about_has_a_ring` | later: step 8: a card that a link or a notification opens |
| `mac/src/screens/board/tests.rs` `another_board_starts_without_the_search` | `screens/board/screen_tests.blood` "another board starts without the filter and with its lists closed, and no list stays once another app is in front" |
| `mac/src/screens/board/tests.rs` `no_kind_of_column_is_amber_or_red_by_itself` | `screens/theme/theme_tests.blood` "no kind of column is amber or red by itself" |
| `mac/src/screens/board/tool_tests.rs` `the_boards_tools_are_in_the_windows_toolbar_while_the_board_is_on_show` | `board/bars_tests.blood` "the tools fit the smallest window, in their order, and a menu opens under its button" |
| `mac/src/screens/board/tool_tests.rs` `the_tools_fit_the_smallest_window` | `board/bars_tests.blood` "the tools fit the smallest window, in their order, and a menu opens under its button" |
| `mac/src/screens/board/tool_tests.rs` `what_a_columns_plus_makes_goes_into_that_column` | later: step 8: what is picked from the plus's menu |
| `mac/src/screens/board/tool_tests.rs` `a_synced_board_is_synced_by_hand_and_a_dry_run_sends_nothing` | later: step 8: the board's tools in the title bar |
| `mac/src/screens/board/tool_tests.rs` `the_captain_needs_the_user_while_its_request_waits_whatever_its_run_says` | `screens/board/page_tests.blood` "the captain needs the user while its request waits, whatever its run says" |
| `mac/src/screens/board/tool_tests.rs` `a_linked_canvas_opens_in_the_browser_from_the_bar` | `screens/board/screen_tests.blood` "the board's menu and the menu for new things do what they say" |
| `mac/src/screens/board/tool_tests.rs` `a_popover_is_closed_with_its_board_and_with_what_it_is_about` | `screens/board/screen_tests.blood` "another board starts without the filter and with its lists closed, and no list stays once another app is in front" |
| `mac/src/screens/board/words.rs` `a_due_date_is_named_after_the_users_day` | `base/time_tests.blood` "a date is named after the user's day, and is late from the day after" |
| `mac/src/screens/board/words.rs` `a_card_is_late_from_the_day_after` | `base/time_tests.blood` "a date is named after the user's day, and is late from the day after" |
| `mac/src/screens/board/words.rs` `how_long_ago_in_words` | `screens/board/page_tests.blood` "how long ago, in words" |
| `mac/src/screens/board/link/tests.rs` `a_canvas_is_linked_with_return_and_unlinked_again` | `screens/canvases/canvases_tests.blood` "a page elsewhere is linked, renamed and unlinked" |
| `mac/src/screens/board/link/tests.rs` `the_link_canvas_sheet_looks_like_its_pictures` | later: step 8: `screens.canvases`: its pictures |
| `mac/src/screens/board/link/tests.rs` `the_link_canvas_sheet_is_used_from_the_keyboard` | `screens/canvases/canvases_tests.blood` "without a canvas it says who draws one, and every control is reached with Tab", `screens/canvases/canvases_tests.blood` "a page elsewhere is linked, renamed and unlinked" |

## What looks different, or is still to come

`facts.py` doesn't read this table, as no Rust test names these. Whoever closes the step looks here too.

| What the Rust board does | Blood | Step |
| --- | --- | --- |
| A card in hand, or carried by the claw, tilts the way it goes | It stays level, as Blood can't turn text. Accepted for now | 12: for the QA list |
| A lifted card is drawn 4.5% larger | It keeps its size, as Blood can't enlarge text. Accepted for now | 12: for the QA list |
| The edge of a held card is as on a card at rest | On light it has a bright rim, one pixel wide, at its round corners and sometimes along its lower edge. macOS lays Blood's upper layer over the window and makes half-covered pixels too bright. Accepted for now | 12: for the QA list |
| So is the edge of a held column | Pixels it barely touches can be a little too bright, and with no spinner in the window a little too dark. Accepted for now | 12: for the QA list |
| A title that is too long ends in "…" | It ends after its third line without one, as Blood's text has none | 12: for the QA list |
| A card that a coordinator holds isn't handed in as waiting for the user until the moment in its `held_until` has passed | A test with that moment passed in, and one at a later moment | 6 |
| The dot of a Done column sparks when a card arrives | To come, with the count of arrivals it needs | 8 |
| A card's parent, issue and status are buttons, and a pencil opens its title | They are words; the title is opened from the menu | 8 |
| The menus also have other boards, hands-off, the repo, the agent's model and more | Only what the board can do with its own cards | 8 |
| A card that comes from another board, or goes to one, is carried in or out over the top edge | To come, once real boards say which cards those are | 6 |
