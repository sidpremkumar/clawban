# Getting Started and Diagnostics

Both are `screens.tour`. The window opens them in `mac/tour.blood` and `mac/diagnostics.blood`. What writes the two logs is `mac/logs.blood` and `mac/timings.blood`, with `shell/watch.blood`.

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/tour/tests.rs` `every_step_has_a_title_and_short_plain_lines` | `screens/tour/tour_tests.blood` "every beat has short words, goes on and back, and loses nothing off a canvas" |
| `mac/src/screens/tour/tests.rs` `the_steps_of_a_mission_are_the_missions_own` | `screens/tour/tour_tests.blood` "every beat has short words, goes on and back, and loses nothing off a canvas". The new tour has no mission in it, so it can't drift from one |
| `mac/src/screens/tour/tests.rs` `every_service_is_covered_or_left_to_settings` | not covered: the last beat offers what a first run needs, and Settings has every service |
| `mac/src/screens/tour/tests.rs` `it_greets_once_on_the_first_launch` | `screens/tour/tour_tests.blood` "leaving says that it was seen, from any beat" |
| `mac/src/screens/tour/tests.rs` `the_first_launch_opens_it_and_no_other_launch_a_demo_or_a_test` | `mac/tour_tests.blood` "the first launch opens the tour once, and no other launch and no test does" |
| `mac/src/screens/tour/tests.rs` `return_goes_through_every_step_and_done_closes_it_for_good` | `screens/tour/tour_tests.blood` "every beat has short words, goes on and back, and loses nothing off a canvas", "leaving says that it was seen, from any beat" |
| `mac/src/screens/tour/tests.rs` `arrows_and_dots_change_the_step_but_not_while_a_key_is_typed` | `screens/tour/tour_tests.blood` "every beat has short words, goes on and back, and loses nothing off a canvas", "what is set up in Settings is done here, and the rest is set up with its controls" |
| `mac/src/screens/tour/tests.rs` `skip_and_escape_both_count_as_seen` | `screens/tour/tour_tests.blood` "leaving says that it was seen, from any beat" |
| `mac/src/screens/tour/tests.rs` `the_last_step_leads_to_settings_and_to_a_first_board` | `screens/tour/tour_tests.blood` "leaving says that it was seen, from any beat" |
| `mac/src/screens/tour/tests.rs` `before_there_are_boards_it_remembers_to_save_that_it_was_seen` | `mac/tour_tests.blood` "that the tour was seen is saved once an engine is there" |
| `mac/src/screens/tour/tests.rs` `it_comes_back_until_the_user_starts_and_never_after_that` | `mac/tour_tests.blood` "the first launch opens the tour once, and no other launch and no test does" |
| `mac/src/screens/tour/tests.rs` `every_control_has_a_name_and_is_reached_with_tab` | `screens/tour/tour_tests.blood` "what is set up in Settings is done here, and the rest is set up with its controls". They are pressed by the names a screen reader says |
| `mac/src/screens/tour/tests.rs` `how_each_step_looks` | `screens/tour/tour_tests.blood` "every beat has short words, goes on and back, and loses nothing off a canvas" |
| `mac/src/screens/tour/tests.rs` `a_filmed_step_moves_and_a_held_one_stands_still` | `screens/tour/tour_tests.blood` "fn stays down as long as it is held, its wave runs meanwhile, and then it answers", "with Reduce Motion everything is where it goes at once" |
| `mac/src/screens/tour/tests.rs` `the_script_films_every_step_for_one_loop` | later: step 12: the film for the README is made from this tour then |
| `mac/src/screens/diagnostics/logs.rs` `a_line_has_only_labels_and_numbers` | `mac/logs_tests.blood` "a switch is timed from the end of the wait to its frame, a drag as one, and nothing while timings are off" |
| `mac/src/screens/diagnostics/logs.rs` `a_log_makes_its_folder_and_stays_under_its_limit` | `mac/logs_tests.blood` "a hang is written down with where it was and when it was over, and nothing after the app quits" |
| `mac/src/screens/diagnostics/logs.rs` `what_the_watchdog_wrote_is_read_back_newest_first` | `screens/tour/tour_tests.blood` "a log of hangs is read back as it was written, newest first" |
| `mac/src/screens/diagnostics/mod.rs` `how_each_state_looks` | `screens/tour/tour_tests.blood` "Diagnostics says how it stands, and opens one stack at a time" |
| `mac/src/screens/diagnostics/mod.rs` `every_control_has_a_name_and_is_reached_with_tab` | `screens/tour/tour_tests.blood` "Diagnostics says how it stands, and opens one stack at a time" |
| `mac/src/screens/diagnostics/mod.rs` `the_page_reads_the_log_when_it_opens_and_when_asked_again` | `mac/tour_tests.blood` "Diagnostics takes the board's place, reads the log each time it is asked, and any board takes its place", `screens/tour/tour_tests.blood` "Diagnostics says how it stands, and opens one stack at a time" |
| `mac/src/screens/diagnostics/mod.rs` `the_screen_says_which_build_it_is` | `screens/tour/tour_tests.blood` "Diagnostics says how it stands, and opens one stack at a time" |
| `mac/src/screens/diagnostics/watchdog.rs` `a_blocked_thread_is_reported_with_its_stack_and_then_its_recovery` | `mac/logs_tests.blood` "a hang is written down with where it was and when it was over, and nothing after the app quits" |
| `mac/src/screens/diagnostics/watchdog.rs` `short_stalls_are_not_reported` | `mac/logs_tests.blood` "only two seconds of silence are a hang, and a Mac that slept is none" |
| `mac/src/screens/diagnostics/watchdog.rs` `a_window_that_cannot_be_seen_is_not_watched_and_asked_once_when_it_can` | `mac/logs_tests.blood` "a hang is written down with where it was and when it was over, and nothing after the app quits" |
| `mac/src/screens/diagnostics/watchdog.rs` `a_round_that_panics_is_written_down_and_the_next_one_asks_again` | not covered: a fault in Blood ends the app, and the guard starts it again |
| `mac/src/screens/diagnostics/watchdog.rs` `an_hour_out_of_sight_is_no_hang` | `mac/logs_tests.blood` "a hang is written down with where it was and when it was over, and nothing after the app quits" |
| `mac/src/screens/diagnostics/watchdog.rs` `it_watches_on_a_thread_of_its_own_until_it_is_dropped` | `mac/logs_tests.blood` "a hang is written down with where it was and when it was over, and nothing after the app quits" |
| `mac/src/screens/diagnostics/watchdog.rs` `a_long_hang_is_looked_at_again_and_a_mac_that_slept_is_no_hang` | `mac/logs_tests.blood` "only two seconds of silence are a hang, and a Mac that slept is none" |
| `mac/src/screens/diagnostics/timings.rs` `nothing_is_kept_or_written_while_timings_are_off` | `mac/logs_tests.blood` "a switch is timed from the end of the wait to its frame, a drag as one, and nothing while timings are off" |
| `mac/src/screens/diagnostics/timings.rs` `the_run_loop_is_followed_only_while_timings_are_on` | not covered: the loop is followed for the hangs, whether timings are on or not |
| `mac/src/screens/diagnostics/timings.rs` `timings_that_are_off_cost_nothing_to_speak_of` | `mac/logs_tests.blood` "a switch is timed from the end of the wait to its frame, a drag as one, and nothing while timings are off" |
| `mac/src/screens/diagnostics/timings.rs` `each_action_is_one_line_with_its_frame_and_the_cards` | `mac/logs_tests.blood` "a switch is timed from the end of the wait to its frame, a drag as one, and nothing while timings are off" |
| `mac/src/screens/diagnostics/timings.rs` `an_action_before_the_last_ones_frame_ends_it` | `mac/logs_tests.blood` "a switch is timed from the end of the wait to its frame, a drag as one, and nothing while timings are off". The frame is the newer one's |
| `mac/src/screens/diagnostics/timings.rs` `a_drag_is_one_line_once_the_edge_stands_still` | `mac/logs_tests.blood` "a switch is timed from the end of the wait to its frame, a drag as one, and nothing while timings are off" |
| `mac/src/screens/diagnostics/timings.rs` `a_hand_that_rests_makes_no_frame_late` | `mac/logs_tests.blood` "a switch is timed from the end of the wait to its frame, a drag as one, and nothing while timings are off" |
