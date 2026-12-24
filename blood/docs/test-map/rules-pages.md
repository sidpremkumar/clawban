# Pages: what waits on the user, search, the yard

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/bridge/tests.rs` `an_agent_watching_its_pr_is_not_on_the_bridge` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/bridge/tests.rs` `blocking_comes_before_review_and_a_stopped_agent_before_a_mission_before_the_minion` | `rules/pages_tests.blood` "the Bridge has what blocks before what is to be seen, the longest wait first, across boards" |
| `clawban-domain/src/bridge/tests.rs` `the_longest_wait_comes_first_across_boards` | `rules/pages_tests.blood` "the Bridge has what blocks before what is to be seen, the longest wait first, across boards" |
| `clawban-domain/src/bridge/tests.rs` `an_item_waits_for_the_captains_review_as_on_the_board` | `rules/pages_tests.blood` "an ask stands in for its card, and reaches the user after the captain" |
| `clawban-domain/src/bridge/tests.rs` `the_captains_ask_stands_in_for_its_finished_card` | `rules/pages_tests.blood` "an ask stands in for its card, and reaches the user after the captain" |
| `clawban-domain/src/bridge/tests.rs` `a_completed_board_has_nothing_on_the_bridge` | `rules/pages_tests.blood` "the Bridge has what blocks before what is to be seen, the longest wait first, across boards" |
| `clawban-domain/src/bridge/tests.rs` `stepping_through_the_list_stops_at_the_ends` | `screens/bridge/bridge_tests.blood` "the arrows stop at the ends, Return goes to what answers, and Escape back to the list" |
| `clawban-domain/src/bridge/tests.rs` `selection_initializes_to_first_and_auto_advances_on_resolution` | `screens/bridge/bridge_tests.blood` "when the picked item is gone the next is picked, or the one before the last" |
| `clawban-domain/src/bridge/tests.rs` `a_paused_mission_offers_its_continue` | `missions/page_tests.blood` "no Continue is offered while a decision waits" |
| `clawban-domain/src/bridge/tests.rs` `order_puts_mission_cards_first_then_longest_wait` | `screens/yard/yard_tests.blood` "on the user's turn, the cards of missions come first, then the longest wait" |
| `clawban-domain/src/bridge/tests.rs` `detail_shows_stage_the_mates_ask_and_the_wait` | `screens/yard/yard_tests.blood` "on the user's turn, the cards of missions come first, then the longest wait" |
| `clawban-domain/src/bridge/tests.rs` `waiting_count_for_mission` | `screens/yard/yard_tests.blood` "missions that wait on the user come first, in the board's order" |
| `clawban-domain/src/bridge/tests.rs` `reminder_waits_then_repeats_daily_three_times` | `rules/nudge_tests.blood` "the user is reminded once a day, three times, of a card that is theirs", `rules/noticed_tests.blood` "what the user was told of is noted once, and a reminder is counted from when the wait began" |
| `clawban-domain/src/bridge/tests.rs` `reminder_stops_when_the_person_has_it_or_it_is_not_theirs` | `rules/nudge_tests.blood` "the user is reminded once a day, three times, of a card that is theirs" for one being talked through and an old one, `rules/nudge_tests.blood` "a reminder is for work that waits and that nobody brought to the user" for a running and a hands-off one |
| `clawban-domain/src/bridge/tests.rs` `reminder_text_names_the_ask` | `rules/nudge_tests.blood` "the user is reminded once a day, three times, of a card that is theirs" |
| `clawban-domain/src/bridge/tests.rs` `reminder_waits_while_the_mate_has_it` | `rules/nudge_tests.blood` "the user is reminded once a day, three times, of a card that is theirs", `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-domain/src/bridge/tests.rs` `the_mate_lets_go_when_its_nudges_are_spent_or_the_wait_is_old` | `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-domain/src/bridge/tests.rs` `nobody_has_it_without_a_mate_or_when_hands_off_or_busy` | `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-domain/src/bridge/tests.rs` `only_an_agent_with_a_request_on_a_card_still_open_waits` | `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/search/tests.rs` `ranking_tiers` | `rules/search_tests.blood` "a text is found by the whole of it, its start, a word, a part, all words, then its letters" |
| `clawban-domain/src/search/tests.rs` `scattered_match_prefers_word_starts` | `rules/search_tests.blood` "a text is found by the whole of it, its start, a word, a part, all words, then its letters" |
| `clawban-domain/src/search/tests.rs` `fuzzy_results_ranked_and_no_agent_cards_excluded` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `linear_identifier_and_board_name` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `pr_query_parsing` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `pr_number_finds_card` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `pr_number_ranks_above_title_digits` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `linear_number_parsing` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `bare_number_matches_linear_identifier_number` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `linear_number_ranks_with_pr_hits_above_fuzzy` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `pr_url_matches_owner_and_repo` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board" |
| `clawban-domain/src/search/tests.rs` `empty_query_lists_in_flight_first_then_recent` | `rules/search_tests.blood` "without a query the agents that want the user come first, then those at work, then the latest" |
| `clawban-domain/src/search/tests.rs` `unattached_linear_references` | `rules/sessions_tests.blood` "the issues a prompt names find their sessions, and the first that no card has is said" |
| `clawban-domain/src/search/tests.rs` `suggestions_are_the_named_tickets_then_similar_titles` | `rules/sessions_tests.blood` "titles are close only with all their words, the three closest are said, and none twice" |
| `clawban-domain/src/search/tests.rs` `mentions_find_the_token_and_replace_it` | later: step 8: `screens.captain`: the composer's mentions |
| `clawban-domain/src/search/tests.rs` `mentions_list_home_cards_first` | later: step 8: `screens.captain`: the composer's mentions |
| `clawban-domain/src/search/tests.rs` `mentions_are_the_cards_and_boards_that_were_given_and_no_copies` | later: step 8: `screens.captain`: the composer's mentions |
| `clawban-domain/src/search/tests.rs` `mentions_find_other_boards_and_canvases` | later: step 8: `screens.captain`: the composer's mentions |
| `clawban-domain/src/search/tests.rs` `mentions_find_captains_and_mates_by_their_handle` | later: step 8: `screens.captain`: the composer's mentions |
| `clawban-domain/src/search/tests.rs` `settings_are_found_by_words_and_by_claudes_answer` | later: step 8: `screens.settings`: asking Claude where a setting is |
| `clawban-domain/src/search/tests.rs` `a_search_wants_every_word_and_puts_titles_first` | `screens/settings/settings_tests.blood` "a search wants every word and puts titles first" |
| `clawban-domain/src/search/tests.rs` `claudes_answer_is_read_even_wrapped_in_prose` | later: step 8: `screens.settings`: finding a setting |
| `clawban-domain/src/search/tests.rs` `claude_is_told_every_section_and_the_question` | later: step 8: `screens.settings`: finding a setting |
| `clawban-domain/src/yard/tests.rs` `questions_then_approvals_then_cards` | `screens/yard/yard_tests.blood` "questions come first, then plans, what is paused, the cards, and the Inbox" |
| `clawban-domain/src/yard/tests.rs` `nothing_waiting_is_empty` | `screens/yard/yard_tests.blood` "questions come first, then plans, what is paused, the cards, and the Inbox" |
| `clawban-domain/src/yard/tests.rs` `inbox_decisions_wait_on_you_but_fyis_do_not` | `screens/yard/yard_tests.blood` "questions come first, then plans, what is paused, the cards, and the Inbox" |
| `clawban-domain/src/yard/tests.rs` `missions_waiting_on_you_come_first_in_board_order` | `screens/yard/yard_tests.blood` "missions that wait on the user come first, in the board's order" |
| `clawban-domain/src/yard/tests.rs` `one_question_reads_singular` | `screens/yard/yard_tests.blood` "questions come first, then plans, what is paused, the cards, and the Inbox" |
| `clawban-domain/src/yard/tests.rs` `only_in_motion_and_finished_sections_start_folded` | `screens/yard/yard_tests.blood` "what waits is open, what is in motion or finished is folded, and a press turns it" |
| `clawban-domain/src/yard/tests.rs` `section_openness` | `screens/yard/yard_tests.blood` "what waits is open, what is in motion or finished is folded, and a press turns it" |
| `clawban-domain/src/yard/tests.rs` `unread_finished_card_is_grouped_until_read` | `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish" |
| `clawban-domain/src/yard/tests.rs` `a_visit_in_the_runtime_clears_it` | `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish" |
| `clawban-domain/src/yard/tests.rs` `other_groups_win` | `rules/pages_tests.blood` "a card is in the first group that fits, and in one that asks only while it asks", `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish" |
| `clawban-domain/src/yard/tests.rs` `an_agent_watching_its_pr_works_in_the_background` | `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish", `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-domain/src/yard/tests.rs` `every_group_has_its_cards` | `rules/pages_tests.blood` "a card is in the first group that fits, and in one that asks only while it asks", `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish", `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-engine/src/query/pages.rs` `a_page_whose_reading_panics_says_so_and_can_be_tried_again` | not covered: the engine makes the pages in its own process, so no screen has a reading that can fail in its middle |
| `clawban-engine/src/query/tests.rs` `agents_are_grouped_with_the_urgent_ones_first` | `rules/pages_tests.blood` "a card is in the first group that fits, and in one that asks only while it asks", `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish", `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-engine/src/query/tests.rs` `an_open_pr_waits_for_review_unless_its_agent_works_or_asks` | `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish", `rules/pages_tests.blood` "a card is in the first group that fits, and in one that asks only while it asks" |
| `clawban-engine/src/query/tests.rs` `a_captains_finished_card_is_the_users_only_once_it_asks` | `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-engine/src/query/tests.rs` `without_a_captain_a_finished_card_is_the_users` | `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-engine/src/query/tests.rs` `the_bridge_covers_every_open_board` | `rules/pages_tests.blood` "the Bridge has what blocks before what is to be seen, the longest wait first, across boards" |
| `clawban-engine/src/query/tests.rs` `boards_are_listed_where_they_belong` | `rules/pages_tests.blood` "the sidebar has the completed boards last, the latest first". Which part of the sidebar a board is in, the screen reads from `BoardRow.section` and `.linear` |
| `clawban-engine/src/query/tests.rs` `a_board_shows_its_cards_in_columns_and_who_belongs_to_whom` | `rules/pages_tests.blood` "a board's page has its cards by column, with their family and pull requests" |
| `clawban-engine/src/query/tests.rs` `a_mission_narrows_its_board_and_says_how_far_it_is` | later: step 8: a board narrowed to one mission isn't built. How far it is, is in `missions/page_tests.blood` "a mission's page says where each stage stands" |
| `clawban-engine/src/query/tests.rs` `a_card_that_joins_a_mission_counts_at_once` | `missions/page_tests.blood` "a card counts as soon as it joins a mission, and no longer once it leaves" |
| `clawban-engine/src/query/tests.rs` `cards_are_found_by_thread_issue_and_pull_request` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board", `rules/threads_tests.blood` "a thread that somebody has, or that nobody read, is not taken", `rules/issues_tests.blood` "an issue that can't be a card says why and changes nothing" |
| `clawban-engine/src/query/tests.rs` `canvases_are_listed_with_the_boards_own_first` | `rules/tidy_tests.blood` "a board's page has the favorites first, then the latest" |
| `clawban-engine/src/query/tests.rs` `a_ticket_in_a_prompt_finds_its_session_on_any_board` | `rules/sessions_tests.blood` "the issues a prompt names find their sessions, and the first that no card has is said" |
| `clawban-engine/src/query/tests.rs` `only_sessions_in_progress_are_found` | `rules/sessions_tests.blood` "only what is still under way is found, but a pull request's link finds the session that has it in any case" |
| `clawban-engine/src/query/tests.rs` `similar_titles_need_a_strong_match` | `rules/sessions_tests.blood` "titles are close only with all their words, the three closest are said, and none twice" |
| `clawban-engine/src/query/tests.rs` `a_ticket_found_is_not_repeated_as_similar` | `rules/sessions_tests.blood` "titles are close only with all their words, the three closest are said, and none twice" |
| `clawban-engine/src/query/tests.rs` `a_pasted_pr_finds_the_session_that_opened_it` | `rules/sessions_tests.blood` "only what is still under way is found, but a pull request's link finds the session that has it in any case" |
| `clawban-engine/src/query/tests.rs` `agents_are_searched_in_flight_first` | `rules/search_tests.blood` "without a query the agents that want the user come first, then those at work, then the latest" |
| `clawban-domain/src/no_io_tests.rs` `the_crate_does_no_io` | not covered: `rules` may use only the packages that its row in AGENTS.md names, none of which reads a file, a clock or the network, and `scripts/facts.py deps` checks that |
| `clawban-domain/src/no_io_tests.rs` `grouped_imports_are_fine_unless_they_do_io` | not covered: `rules` may use only the packages that its row in AGENTS.md names, none of which reads a file, a clock or the network, and `scripts/facts.py deps` checks that |
| `clawban-domain/src/agent_runtime.rs` `rex_is_reachable_only_once_turned_on` | `engine/agents_tests.blood` "while Rex is turned off no agent starts there, and the one that is there stays"; where a new session starts by itself later: step 8: the New Session window |
| `clawban-domain/src/agent_runtime.rs` `a_new_session_runs_where_its_board_works_and_else_where_the_setting_says` | later: step 8: the New Session window; that nothing starts in Rex while it is turned off is in `engine/agents_tests.blood` "while Rex is turned off no agent starts there, and the one that is there stays" |
| `clawban-domain/src/pr/tests.rs` `formats_number_repo_and_title` | later: step 8: the board names a card after the link that was pasted |
| `clawban-domain/src/pr/tests.rs` `recognizes_pr_links_only` | `github/reading_tests.blood` "links and remotes are read, and none that could break a question" |
| `clawban-domain/src/pr/tests.rs` `pr_line_names_what_matters` | not covered: nothing in the app calls the function |
| `clawban-domain/src/pr/tests.rs` `github_refs_parse_links_and_shorthand` | `mcp/tools/lookup_tests.blood` "a card is found as agents name it" |
| `clawban-domain/src/pr/tests/action.rs` `every_spelling_becomes_a_quoted_reference` | `github/acts_tests.blood` "each placeholder becomes a reference that suits the quotes around it" |
| `clawban-domain/src/pr/tests/action.rs` `preview_writes_each_value_single_quoted` | later: step 8: the page of a pull request shows a command with its values before it runs |
| `clawban-domain/src/pr/tests/action.rs` `variables_carry_the_values_on_one_line` | `github/acts_tests.blood` "a command of the user's gets the values as variables, and says how it went", `github/acts_tests.blood` "zsh gives every value back as one word, whatever quotes stand around it" |
| `clawban-domain/src/pr/tests/action.rs` `values_never_appear_in_the_command` | `github/acts_tests.blood` "a command of the user's gets the values as variables, and says how it went", `github/acts_tests.blood` "zsh gives every value back as one word, whatever quotes stand around it" |
| `clawban-domain/src/pr/tests/action.rs` `preview_of_placeholder_text_stays_literal` | later: step 8: the page of a pull request shows a command with its values before it runs |
| `clawban-domain/src/pr/tests/action.rs` `a_reference_suits_the_quotes_around_it` | `github/acts_tests.blood` "each placeholder becomes a reference that suits the quotes around it" |
| `clawban-domain/src/pr/tests/action.rs` `quoting_keeps_awkward_values_one_word_on_one_line` | later: step 8: the page of a pull request shows a command with its values before it runs |
| `clawban-domain/src/pr/tests/action.rs` `the_longest_dollar_name_wins` | `github/acts_tests.blood` "each placeholder becomes a reference that suits the quotes around it" |
| `clawban-domain/src/pr/tests/action.rs` `a_bare_dollar_name_needs_a_word_boundary` | `github/acts_tests.blood` "each placeholder becomes a reference that suits the quotes around it" |
| `clawban-domain/src/pr/tests/action.rs` `unknown_placeholders_are_left_alone` | `github/acts_tests.blood` "each placeholder becomes a reference that suits the quotes around it" |
| `clawban-domain/src/pr/tests/action.rs` `review_action_quotes_placeholders` | `github/acts_tests.blood` "each placeholder becomes a reference that suits the quotes around it". How it is shown is the page's, in step 8 |
| `clawban-domain/src/pr/tests/action.rs` `action_placeholders_both_styles` | `github/acts_tests.blood` "each placeholder becomes a reference that suits the quotes around it". How it is shown is the page's, in step 8 |
| `clawban-domain/src/pr/tests/board_list.rs` `aggregates` | not covered: nothing in the app calls the function |
| `clawban-domain/src/pr/tests/board_list.rs` `filters` | `screens/pick/pulls_tests.blood` "the most urgent pull request comes first, each once, and every filter keeps its own" |
| `clawban-domain/src/pr/tests/board_list.rs` `sort_puts_failing_then_needs_review_first` | `screens/pick/pulls_tests.blood` "the most urgent pull request comes first, each once, and every filter keeps its own" |
| `clawban-domain/src/pr/tests/board_list.rs` `groups_follow_the_most_urgent_pr` | `screens/review/list_tests.blood` "the most urgent of a repository comes first, those of the boards before the others, and one with nothing to show says so" |
| `clawban-domain/src/pr/tests/board_list.rs` `badges_of_open_prs` | not covered: nothing in the app calls the function |
| `clawban-domain/src/pr/tests/card_list.rs` `mixed_open_and_merged_is_not_fully_merged` | `rules/pages_tests.blood` "a board's page has its cards by column, with their family and pull requests", `rules/pages_tests.blood` "a card says what its agent does, or what is asked about it", `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" |
| `clawban-domain/src/pr/tests/card_list.rs` `all_merged_is_fully_merged` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark", `rules/pages_tests.blood` "a card says what its agent does, or what is asked about it" |
| `clawban-domain/src/pr/tests/card_list.rs` `merged_plus_closed_is_fully_merged` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" |
| `clawban-domain/src/pr/tests/card_list.rs` `no_prs_or_no_merge_or_unknown_state_is_not_done` | `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark" |
| `clawban-domain/src/pr/tests/card_list.rs` `counts_offer_only_filters_that_narrow_the_list` | `screens/pick/pulls_tests.blood` "a list offers only the filters that narrow it, and says what it has" |
| `clawban-domain/src/pr/tests/card_list.rs` `all_open_with_some_failing_offers_only_all_and_failing` | `screens/pick/pulls_tests.blood` "a list offers only the filters that narrow it, and says what it has" |
| `clawban-domain/src/pr/tests/card_list.rs` `query_matches_number_title_repo_branch_and_every_word` | `screens/pick/pulls_tests.blood` "a search finds what has all its words, in five hundred too", `screens/review/list_tests.blood` "every word of the search has to be in the number, title, repository, branch or address" |
| `clawban-domain/src/pr/tests/card_list.rs` `deduplicated_preserves_first_seen_order` | `screens/pick/pulls_tests.blood` "the most urgent pull request comes first, each once, and every filter keeps its own" |
| `clawban-domain/src/pr/tests/card_list.rs` `refresh_order_puts_live_prs_first` | not covered: nothing in the app calls the function |
| `clawban-domain/src/pr/tests/card_list.rs` `has_multiple_repos` | `screens/card/agent_tests.blood` "the pull requests are listed by urgency, opened and copied" |
| `clawban-domain/src/pr/tests/card_list.rs` `closed_pr_card_line_fallback` | not covered: nothing in the app calls the function |
| `clawban-domain/src/pr/tests/card_list.rs` `filtering_and_sorting_five_hundred_prs` | `screens/pick/pulls_tests.blood` "a search finds what has all its words, in five hundred too", `screens/review/list_tests.blood` "the most urgent of a repository comes first, those of the boards before the others, and one with nothing to show says so", `screens/review/list_tests.blood` "of hundreds only those near the view are drawn, and what is read again keeps the place" |
| `clawban-domain/src/pr/tests/card_list.rs` `the_review_line_is_about_the_most_urgent_pr` | not covered: nothing in the app calls the function |
| `clawban-domain/src/pr/tests/ids.rs` `key_from_link_and_shorthand` | `github/reading_tests.blood` "links and remotes are read, and none that could break a question" |
| `clawban-domain/src/pr/tests/ids.rs` `a_pull_request_link_names_its_repo` | `github/reading_tests.blood` "links and remotes are read, and none that could break a question" |
| `clawban-domain/src/pr/tests/ids.rs` `remote_parsing_rejects_crafted_urls` | `github/reading_tests.blood` "links and remotes are read, and none that could break a question" |
| `clawban-domain/src/pr/tests/labels.rs` `card_repos_are_one_per_folder_most_recent_first` | later: step 8: the pickers of labels |
| `clawban-domain/src/pr/tests/labels.rs` `a_rex_card_uses_its_rex_repo` | later: step 8: the pickers of labels |
| `clawban-domain/src/pr/tests/labels.rs` `card_repos_put_the_boards_last_task_project_first` | later: step 8: the pickers of labels |
| `clawban-domain/src/pr/tests/labels.rs` `other_repos_and_text_color` | later: step 8: the pickers of labels |
| `clawban-domain/src/pr/tests/labels.rs` `parse_trims_dedupes_and_drops_empty` | later: step 8: the pickers of labels, where nothing but commas is typed. The rest is in `rules/cards_tests.blood` "a card's own pull request labels replace the board's, and an edit keeps keys it doesn't know" |
| `clawban-domain/src/pr/tests/labels.rs` `labels_section_shows_when_agents_can_open_prs` | later: step 8: the pickers of labels |
| `clawban-domain/src/pr/tests/labels.rs` `only_new_open_unlabelled_prs_when_the_board_has_labels` | `monitor/carried_tests.blood` "a pull request that appears on a thread is labelled once, and one that came with its thread isn't", `monitor/carried_tests.blood` "a pull request is labelled once GitHub was read, and never when it is over", `monitor/carried_tests.blood` "a card's own labels, once they change, go to its open pull requests that never got any" |
| `clawban-domain/src/pr/tests/labels.rs` `github_state_wins_and_drafts_count` | `monitor/carried_tests.blood` "a pull request is labelled once GitHub was read, and never when it is over" with drafts |
| `clawban-domain/src/pr/tests/labels.rs` `applying_ignores_case` | later: step 8: the pickers of labels |
| `clawban-domain/src/pr/tests/labels.rs` `filter_missing_and_toggle` | later: step 8: the pickers of labels |
| `clawban-domain/src/pr/tests/labels.rs` `a_missing_label_is_named_with_its_repo` | `rules/noticed_tests.blood` "a labelled pull request is noted once, and the board says which labels GitHub doesn't have" |
| `clawban-domain/src/pr/tests/watches.rs` `changes` | `rules/watched_tests.blood` "what a watcher hears is what changed since it was last told, and at first what needs somebody" |
| `clawban-domain/src/pr/tests/watches.rs` `message` | `rules/watched_tests.blood` "a watcher's message says what is new, how it stands, what it promised and what to do" |
| `clawban-domain/src/pr/tests/watches.rs` `first_sighting_tells_only_what_needs_acting` | `rules/watched_tests.blood` "what a watcher hears is what changed since it was last told, and at first what needs somebody" |
| `clawban-domain/src/pr/tests/watches.rs` `ready_to_merge` | `rules/watched_tests.blood` "a pull request can be merged once nothing stands in its way" |
| `clawban-domain/src/pr/tests/watches.rs` `card_pr_ready_to_merge_goes_to_the_events_thread` | `monitor/happened_tests.blood` "what a read of a pull request says is new, and what its agent sees by itself", `rules/watched_tests.blood` "a pull request can be merged once nothing stands in its way" |
| `clawban-domain/src/pr/tests/watches.rs` `is_due` | `monitor/watched_tests.blood` "a watcher is told of a merge at once, of anything else once it lasted, and at a lull if it talks with the user" |
| `clawban-domain/src/pr/tests/watches.rs` `a_fenced_reason_brings_its_instruction` | `rules/watched_tests.blood` "a watcher's message says what is new, how it stands, what it promised and what to do" |
| `clawban-domain/src/pr/tests/watches.rs` `messages_match_swift` | `rules/watched_tests.blood` "a watcher's message says what is new, how it stands, what it promised and what to do" |
| `clawban-domain/src/pr/tests/watches.rs` `canonical_url` | `mcp/tools/watch_tests.blood` "a pull request is known by its link, its name, or its number when that is clear" |
| `clawban-domain/src/pr/tests/watches.rs` `the_log_reports_each_role_newest_first` | later: step 8: the log of what coordinators were told isn't built |
