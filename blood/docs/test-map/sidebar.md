# The sidebar

| Rust test | Blood |
| --- | --- |
| `mac/src/shell/sidebar/mod.rs` `a_board_goes_before_another_or_to_the_end_of_a_section` | `sidebar/sidebar_tests.blood` "a board goes before another or to the end of a section" |
| `mac/src/shell/sidebar/mod.rs` `a_section_goes_only_before_another_section` | `sidebar/sidebar_tests.blood` "a section goes only before another section" |
| `mac/src/shell/sidebar/list_tests.rs` `a_keystroke_in_the_captains_box_goes_through_no_boards` | `sidebar/sidebar_tests.blood` "a redraw lists nothing again, and more boards draw no more rows". A key pressed in another screen is a redraw to the sidebar |
| `mac/src/shell/sidebar/list_tests.rs` `a_redraw_looks_at_no_more_boards_when_there_are_more` | `sidebar/sidebar_tests.blood` "a redraw lists nothing again, and more boards draw no more rows" |
| `mac/src/shell/sidebar/list_tests.rs` `a_redraw_lists_nothing_again` | `sidebar/sidebar_tests.blood` "a redraw lists nothing again, and more boards draw no more rows" |
| `mac/src/shell/sidebar/list_tests.rs` `a_new_inbox_item_is_counted` | `sidebar/sidebar_tests.blood` "a row says what waits, or else what is open". Counting is the engine's, and the words in the menu bar are step 8's |
| `mac/src/shell/sidebar/list_tests.rs` `an_agent_is_listed_as_it_starts_and_moves_when_it_finishes` | `sidebar/sidebar_tests.blood` "agents of all boards are listed by what they are up to, and move as the time passes without another page". That the page has it as it starts is the engine's |
| `mac/src/shell/sidebar/list_tests.rs` `a_board_comes_and_goes` | `sidebar/sidebar_tests.blood` "a board comes and goes" |
| `mac/src/shell/sidebar/list_tests.rs` `time_alone_changes_the_rows` | `sidebar/sidebar_tests.blood` "agents of all boards are listed by what they are up to, and move as the time passes without another page" and "a card that a coordinator has counts once its time is over, without another page" |
| `mac/src/shell/sidebar/agents.rs` `a_run_is_timed_in_whole_minutes` | `sidebar/sidebar_tests.blood` "agents of all boards are listed by what they are up to, and move as the time passes without another page" |
| `mac/src/shell/sidebar/agents.rs` `a_pull_request_is_named_by_its_repo_and_number` | `sidebar/sidebar_tests.blood` "an agent with work to review opens its pull request, and of several the user picks one" |
| `mac/src/shell/sidebar/suggested_tests.rs` `projects_without_a_board_are_offered_until_they_have_one_or_are_dismissed` | `sidebar/sidebar_tests.blood` "projects without a board are offered until they have one or are dismissed". Which have none is the engine's to say |
| `mac/src/shell/sidebar/suggested_tests.rs` `the_section_folds_up_and_that_is_remembered` | `sidebar/sidebar_tests.blood` "the suggested projects fold up". The window that keeps it comes with the program |
| `mac/src/shell/sidebar/suggested_tests.rs` `completed_boards_come_first_and_fold_by_themselves` | `sidebar/sidebar_tests.blood` "a completed board has a check in its row, under a title that folds" |
| `mac/src/shell/sidebar/suggested_tests.rs` `a_press_opens_a_filled_in_board_that_starts_its_captain` | `screens/board_settings/sheet_tests.blood` "the form for a suggested project is filled in, takes its team and project once Linear says them, and starts a captain". That the press opens it comes with the form in the window |
| `mac/src/shell/sidebar/suggested_tests.rs` `its_menu_is_there_from_the_keyboard_too` | `sidebar/sidebar_tests.blood` "a suggested project's menu is there from the keyboard too" |
| `mac/src/shell/history.rs` `back_and_forward_walk_the_visited_places` | `sidebar/sidebar_tests.blood` "Back and Forward skip what is gone and where the user is already, and a new place drops what was ahead" |
| `mac/src/shell/history.rs` `visiting_the_current_place_adds_nothing` | `sidebar/sidebar_tests.blood` "Back and Forward skip what is gone and where the user is already, and a new place drops what was ahead" |
| `mac/src/shell/history.rs` `visiting_after_back_drops_the_forward_list` | `sidebar/sidebar_tests.blood` "Back and Forward skip what is gone and where the user is already, and a new place drops what was ahead" |
| `mac/src/shell/history.rs` `back_skips_places_that_are_gone` | `sidebar/sidebar_tests.blood` "Back and Forward skip what is gone and where the user is already, and a new place drops what was ahead" |
| `mac/src/shell/history.rs` `back_stays_put_when_everything_behind_is_gone` | `sidebar/sidebar_tests.blood` "Back and Forward skip what is gone and where the user is already, and a new place drops what was ahead" |
| `mac/src/shell/history.rs` `back_skips_places_that_come_to_where_you_are` | `sidebar/sidebar_tests.blood` "Back and Forward skip what is gone and where the user is already, and a new place drops what was ahead" |
| `mac/src/shell/history.rs` `only_the_latest_places_are_kept` | `sidebar/sidebar_tests.blood` "Back and Forward skip what is gone and where the user is already, and a new place drops what was ahead" |
| `mac/src/shell/history.rs` `switching_the_captains_chat_is_a_place_to_go_back_to` | not covered: which chat is open is no place for Back here. The boards, the Bridge and the yard are: `mac/places_tests.blood` and `mac/yard_tests.blood` |

`shell.md` has the tests of `mac/src/shell/tests.rs` that are about the sidebar.

New here, all in `sidebar/sidebar_tests.blood`, because boards change while someone uses them:

- "a press counts although new boards come and move the row before it ends"
- "a drag goes by ids while boards come and go under it, and ends with its board"
- "a board is renamed in its row": the board gets another name and place while it is typed.
- "new boards leave the rows on screen where they are"
- "what is held is let go when it is scrolled out of reach"

And because no Rust test has them: "review boards stand under PR Review, which offers the one that isn't there" and "a row's tooltip
says what its signs mean".

What differs from Rust: the sidebar's edge also moves with the arrow keys, since Blood makes a stop for Tab of whatever listens to
the pointer; a board's menu has "Rename", which in Rust only the pencil does; and the
tooltips of a board's count and warning belong to its whole row, because the pencil takes their place under the pointer.
