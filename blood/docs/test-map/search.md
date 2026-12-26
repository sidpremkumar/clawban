# Search

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/search/tests.rs` `a_word_of_a_title_finds_the_card_and_return_opens_it` | `screens/search/search_tests.blood` "the arrows stop at the ends, the keyboard stays in the field, and Return opens what they are on" |
| `mac/src/screens/search/tests.rs` `a_card_without_an_agent_and_a_board_are_found_too` | `rules/search_tests.blood` "a query also finds cards without an agent, at most 12 a board, each with its column", `screens/search/search_tests.blood` "agents come first, then cards with those of the board on show before others, then boards" |
| `mac/src/screens/search/tests.rs` `the_arrows_go_through_the_results_and_stop_at_the_ends` | `screens/search/search_tests.blood` "the arrows stop at the ends, the keyboard stays in the field, and Return opens what they are on" |
| `mac/src/screens/search/tests.rs` `command_return_shows_the_card_on_its_board` | `screens/search/search_tests.blood` "a card is shown on its board, and an agent in the app it runs in" |
| `mac/src/screens/search/tests.rs` `escape_closes_it` | `screens/search/search_tests.blood` "every control is reached with Tab and has a name, and Escape and Close close it" |
| `mac/src/screens/search/tests.rs` `it_says_when_nothing_matches` | `screens/search/search_tests.blood` "Return before the engine has answered opens what those words find, and a late page changes nothing" |
| `mac/src/screens/search/tests.rs` `every_control_is_reached_with_tab_and_has_a_name` | `screens/search/search_tests.blood` "every control is reached with Tab and has a name, and Escape and Close close it" |
| `mac/src/screens/search/tests.rs` `it_searches_again_only_for_another_query_or_other_boards` | `data/held_tests.blood` "an open search is read again at news of a card, but once a second at most, and other words at once" and "a page is read again only for what it shows" |
| `mac/src/screens/search/goldens.rs` `agents_and_what_else_matches` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/search/search_tests.blood` |
| `mac/src/screens/search/goldens.rs` `a_pull_requests_number` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/search/search_tests.blood` |
| `mac/src/screens/search/goldens.rs` `nothing_found` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/search/search_tests.blood` |
| `mac/src/screens/search/goldens.rs` `no_agents_yet` | not covered: it only compares a picture, and no test here does. What the screen says and does is in `screens/search/search_tests.blood` |
