# Links, and where they open

| Rust test | Blood |
| --- | --- |
| `mac/src/shell/outside_tests.rs` `the_browser_gets_the_github_link` | `linear/links_tests.blood` "a pull request opens in the app the user picked, or at the address they wrote, which comes by itself" |
| `mac/src/shell/outside_tests.rs` `linears_app_gets_its_review_link` | `linear/links_tests.blood` "a pull request opens in the app the user picked, or at the address they wrote, which comes by itself" |
| `mac/src/shell/outside_tests.rs` `linears_app_is_the_default_when_it_is_installed` | `linear/links_tests.blood` "a pull request opens in the app the user picked, or at the address they wrote, which comes by itself" |
| `mac/src/shell/outside_tests.rs` `donzo_code_gets_a_link_of_its_own_however_the_url_ends` | `linear/links_tests.blood` "a pull request opens in the app the user picked, or at the address they wrote, which comes by itself" |
| `mac/src/shell/outside_tests.rs` `what_is_no_github_pull_request_stays_as_it_is` | `linear/links_tests.blood` "a pull request opens in the app the user picked, or at the address they wrote, which comes by itself" |
| `mac/src/shell/outside_tests.rs` `without_an_app_for_the_link_the_browser_gets_it` | `shell/loop_tests.blood` "an address opens in the first app that takes it, and an app that fails with it ends the search" |
| `mac/src/shell/outside_tests.rs` `a_custom_template_is_filled_in` | `data/opening_tests.blood` "the user's own address for a pull request is filled in from the link's checked parts, and nothing in the link adds to it" |
| `mac/src/shell/outside_tests.rs` `an_empty_template_leaves_the_browser` | `data/opening_tests.blood` "the user's own address for a pull request is filled in from the link's checked parts, and nothing in the link adds to it" |
| `mac/src/shell/outside_tests.rs` `a_pull_request_has_a_review_page_in_linear` | `linear/links_tests.blood` "an issue is known by its address, and Linear's app opens what it can show" |
| `mac/src/shell/outside_tests.rs` `open_in_linear_uses_the_app_unless_the_user_chose_the_browser` | later: step 8: `mac`: a pull request's "Open in Linear" |
| `mac/src/shell/outside_tests.rs` `an_agent_opens_in_the_app_it_runs_in` | later: step 8: `mac`: an agent opens in its own app |
| `mac/src/shell/outside_tests.rs` `t3s_own_app_gets_the_thread_when_it_is_installed` | later: step 8: `mac`: an agent opens in its own app |
| `mac/src/shell/outside_tests.rs` `pull_request_and_linear_links_are_read` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `ordinary_text_is_no_link` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `the_one_session_with_it_opens` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `its_chat_opens_instead_when_the_user_wants_clawban` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `a_session_with_nowhere_to_open_shows_its_card` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `none_or_several_are_searched_for` | `mac/finds_tests.blood` "a link that is pasted outside a field goes to the one agent that has it, and else into the search" |
| `mac/src/shell/outside_tests.rs` `a_search_for_a_linear_link_finds_its_card` | `rules/search_tests.blood` "a query also finds cards without an agent, at most 12 a board, each with its column" |
| `mac/src/shell/outside_tests.rs` `a_ticket_in_a_message_opens_where_the_user_has_them_open` | `mac/places_tests.blood` "a page of Linear and a pull request open where the engine says, wherever they are pressed, and once for two presses" |
| `mac/src/shell/outside_tests.rs` `a_page_of_t3_in_a_message_is_told_from_others` | `mac/places_tests.blood` "a web address that is pressed leaves for the browser, and one that macOS hands over doesn't". Which host is one of T3 Code's is checked in `scripts/drive/opening_tests.m` |
| `mac/src/shell/outside_tests.rs` `a_link_from_outside_text_opens_only_when_it_is_a_web_address` | `mac/places_tests.blood` "a web address that is pressed leaves for the browser, and one that macOS hands over doesn't", `mac/places_tests.blood` "a link that the engine says nothing about opens in the browser, and one that nobody pressed asks nothing" |
| `mac/src/shell/outside_tests.rs` `an_agents_thread_opens_only_at_a_web_address` | later: step 8: `mac`: an agent opens in its own app |
| `mac/src/shell/outside_tests.rs` `the_icon_says_what_the_bridge_lists_as_soon_as_it_changes` | `engine/notices_tests.blood` "the number on the Dock is what waits on the Bridge now, and none while the user has it off" |
