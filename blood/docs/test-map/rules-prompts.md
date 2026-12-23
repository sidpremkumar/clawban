# What coordinators are told when they start

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/crew/tests.rs` `every_prompt_is_filled_in_completely` | `rules/captain_tests.blood` "each seat is told its own part", `rules/captain_tests.blood` "a Rex board has its own words, and other seats none" |
| `clawban-engine/src/crew/tests.rs` `each_role_knows_its_part_of_the_inbox` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `whoever_runs_the_agents_knows_of_subtasks` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `a_captain_knows_how_missions_run` | `rules/captain_tests.blood` "each seat is told its own part", `rules/captain_tests.blood` "every tool the prompts name is on the list" |
| `clawban-engine/src/crew/tests.rs` `whoever_talks_to_the_user_keeps_it_to_two_sentences` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `version_10_tells_every_role_about_descriptions_and_favorites` | `crew/upkeep_tests.blood` "one version below, a coordinator hears all of its instructions, and at the version or above nothing", `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `each_role_is_told_what_it_is` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `captains_ask_with_a_picker_and_the_minion_never_does` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `captains_brief_the_user_before_a_question` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `captains_put_an_agents_question_to_the_user_and_the_minion_leaves_it_to_them` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `whoever_talks_to_the_user_draws_long_answers` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `both_know_who_an_agents_answer_goes_to` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `only_who_gets_the_boards_events_is_told_of_them` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `a_captain_asks_when_unsure` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `a_captain_doesnt_open_with_a_question` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `a_captain_speaks_through_its_canvases_and_tidies_them` | `rules/captain_tests.blood` "each seat is told its own part" |
| `clawban-engine/src/crew/tests.rs` `linked_canvases_are_named` | `rules/captain_tests.blood` "the captain hears what the board is linked to, how many stages run at once and what the user wants" |
| `clawban-engine/src/crew/tests.rs` `a_linear_board_is_told_what_syncs_and_which_labels_it_gets` | `rules/captain_tests.blood` "the captain hears what the board is linked to, how many stages run at once and what the user wants" |
| `clawban-engine/src/crew/tests.rs` `the_chosen_number_of_stages_at_once_is_said_everywhere` | `rules/captain_tests.blood` "the captain hears what the board is linked to, how many stages run at once and what the user wants" |
| `clawban-engine/src/crew/tests.rs` `the_users_instructions_come_last` | `rules/captain_tests.blood` "the captain hears what the board is linked to, how many stages run at once and what the user wants" |
| `clawban-engine/src/crew/tests.rs` `a_new_captain_takes_the_seat_and_knows_the_instructions` | `engine/seats_tests.blood` "the one before goes only once the new one has the seat, and a thread that left no handoff stays to be read" |
| `clawban-engine/src/crew/tests.rs` `a_board_without_a_project_gets_no_captain` | `rules/crew_tests.blood` "a coordinator starts where there is a project, and a new one takes a seat that is taken only when the user or their agent says so". A `worktree` in `Crew.Start` is dropped, not refused as on a card: a coordinator changes no code and always works in the project's folder, so there is nothing for the user to allow |
| `clawban-engine/src/crew/tests.rs` `a_dry_run_seats_nobody` | `engine/seats_tests.blood` "a start that fails leaves whoever sits there, and the mission hears of it when nobody does" |
| `clawban-engine/src/crew/tests.rs` `the_minion_starts_first_so_the_captain_knows_of_it` | `engine/seats_tests.blood` "whoever asks for a start itself gets it at once after a failure, but no second one beside the first". Wanted difference: on a board that lacks only its minion, the captain that runs stays, where the Rust app starts a new one |
| `clawban-engine/src/crew/tests.rs` `a_minion_that_cant_start_doesnt_keep_the_captain_from_it` | later: step 6: that a minion's start that fails holds up no captain's in the same line of work |
| `clawban-engine/src/crew/tests.rs` `a_captain_that_runs_is_told_of_its_new_minion` | `rules/crew_tests.blood` "a captain that runs is told of the board's first minion, and of no other" |
| `clawban-engine/src/crew/tests.rs` `a_rex_captain_is_let_go_of_only_once_its_successor_runs` | `engine/seats_tests.blood` "the one before goes only once the new one has the seat, and a thread that left no handoff stays to be read" |
| `clawban-engine/src/crew/tests.rs` `a_captain_can_start_in_another_cli_than_the_boards` | `crew/seats_tests.blood` "in Rex a coordinator gets a pane for its seat, in the command line for it" |
| `clawban-engine/src/crew/tests.rs` `an_emptied_seat_lets_go_of_its_rex_pane_and_leaves_a_t3_thread` | `engine/seats_tests.blood` "a pane whose captain is taken off the board goes on without Clawban, and its token ends" |
| `clawban-engine/src/crew/tests.rs` `a_mission_handed_over_is_announced` | `missions/seats_tests.blood` "a mission that was under way is handed to its mate, and the captain hears so" |
| `clawban-engine/src/crew/tests.rs` `each_coordinator_gets_the_model_the_board_has_for_it` | `crew/seats_tests.blood` "a coordinator starts in the project's folder, under its mark and with the model for its seat" |
| `clawban-engine/src/crew/tests.rs` `a_board_keeps_the_minion_it_has` | `engine/seats_tests.blood` "whoever asks for a start itself gets it at once after a failure, but no second one beside the first" |
| `clawban-engine/src/crew/tests.rs` `a_minion_stays_when_the_captain_cant_start` | `engine/seats_tests.blood` "a start that fails leaves whoever sits there, and the mission hears of it when nobody does" |
| `clawban-engine/src/crew/tests.rs` `a_mission_mate_is_told_of_its_own_mission_and_no_other` | `missions/mate_tests.blood` "a mission mate is told of its own mission and no other" |
| `clawban-engine/src/crew/tests.rs` `a_mate_that_takes_over_is_told_where_the_mission_stands` | `missions/mate_tests.blood` "a mate that takes over is told where the mission stands" |
| `clawban-engine/src/crew/tests.rs` `a_mission_that_is_gone_gets_no_mate` | `crew/seats_tests.blood` "no coordinator starts without a place, in the other app, or for a mission that is over" |
