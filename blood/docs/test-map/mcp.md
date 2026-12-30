# The MCP server and its tools

## The list of tools

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/registry_tests.rs` `every_definition_is_the_swift_apps` | `tables/tools_tests.blood` "the tools are the recorded ones, name by name and argument by argument" |
| `clawban-mcp/src/registry_tests.rs` `a_tool_is_filed_under_the_name_in_its_definition` | `tables/tools_tests.blood` "the tools are the recorded ones, name by name and argument by argument". A tool's definition is made from its row, so there is one name |
| `clawban-mcp/src/registry_tests.rs` `the_names_from_when_captains_were_masters_still_work` | `mcp/call_tests.blood` "the names from when captains were masters still work" |
| `clawban-mcp/src/registry_tests.rs` `a_call_needs_only_a_name` | `mcp/call_tests.blood` "a call needs only a name" |
| `clawban-mcp/src/registry_tests.rs` `an_answer_is_mcp_content` | `mcp/marks_tests.blood` "an answer is MCP content, and a refusal's quoted words are marked" |
| `clawban-mcp/src/authz/tests.rs` `the_lists_are_the_swift_apps` | `tables/tools_tests.blood` "each role has the recorded tools" |
| `clawban-mcp/src/authz/tests.rs` `the_document_says_the_same_as_the_lists` | `scripts/tables/make_tests.blood` "what is made from the tables is up to date": the document is made from the same rows |
| `clawban-mcp/src/authz/tests.rs` `each_role_gets_its_tools_and_no_others` | `mcp/guard_tests.blood` "each role gets its tools and no others" |
| `clawban-mcp/src/authz/tests.rs` `a_t3_agent_clawban_started_is_held_to_its_role` | `mcp/guard_tests.blood` "each role gets its tools and no others", and that such an agent is confined in `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board" |
| `clawban-mcp/src/authz/tests.rs` `the_user_may_use_every_tool` | `mcp/guard_tests.blood` "the user's own agents may use every tool, and a coordinator that isn't confined all but theirs" |
| `clawban-mcp/src/authz/tests.rs` `everybody_is_who_the_boards_say` | `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board" |
| `clawban-mcp/src/authz/tests.rs` `only_a_t3_agent_clawban_started_is_confined` | `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board" |
| `clawban-mcp/src/authz/tests.rs` `a_confined_caller_stays_on_its_own_board` | `mcp/tools/lookup_tests.blood` "who is held to a board gets no other one, and doesn't hear what others are called", and the log's word in "whoever asks for what isn't theirs is refused with a word for the log, and nothing else that is refused has one"; every tool that takes a board, through the real server in `scripts/mcp/tools.py`, `keeps_each_on_its_board` |
| `clawban-mcp/src/authz/tests.rs` `a_card_agent_reaches_only_its_own_card` | `mcp/tools/lookup_tests.blood` "who is held to a board finds only its cards, and a card's agent only its own", and `auto_move` and the log's words in "whoever asks for what isn't theirs is refused with a word for the log, and nothing else that is refused has one"; through the real server in `scripts/mcp/tools.py`, `keeps_what_is_the_users` |
| `clawban-mcp/src/authz/tests.rs` `a_coordinator_cant_have_a_file_read_as_an_icon` | `mcp/tools/setup_tests.blood` "nobody who is held to a board sets up another one or has a file read, and the rules' word on a file is passed on"; through the real server in `scripts/mcp/tools.py`, `keeps_what_is_the_users` |
| `clawban-mcp/src/authz/tests.rs` `a_token_works_only_in_its_own_pane` | `mcp/guard_tests.blood` "a token works only in its own pane" |
| `clawban-mcp/src/authz/tests.rs` `a_pane_nobody_knows_is_no_way_out_of_a_thread` | `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board", and the tool it may not use in `mcp/guard_tests.blood` "the user's own agents may use every tool, and a coordinator that isn't confined all but theirs" |
| `clawban-mcp/src/authz/tests.rs` `a_token_keeps_its_scope_when_the_board_is_gone` | `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board". That the tools then refuse other boards comes with `mcp.tools` |

## What the tools do

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/tools/tests.rs` `every_tool_takes_what_its_schema_says` | `mcp/tools/call_tests.blood` "every tool takes what its row says, and passes over what it doesn't know", with samples made from the rows |
| `clawban-mcp/src/tools/tests.rs` `a_tool_that_isnt_there_says_so` | `mcp/tools/call_tests.blood` "every tool takes what its row says, and passes over what it doesn't know" |
| `clawban-mcp/src/tools/tests.rs` `a_wrong_kind_of_argument_is_named` | `mcp/tools/call_tests.blood` "an argument of the wrong kind is refused by its name", in words of its own |
| `clawban-mcp/src/tools/tests.rs` `boards_are_listed_in_the_users_order` | `mcp/tools/boards_tests.blood` "boards are listed in the user's order, with the one that is open" |
| `clawban-mcp/src/tools/tests.rs` `a_board_is_found_by_its_name_without_the_accents` | `mcp/tools/lookup_tests.blood` "a board is found by its name without the accents" |
| `clawban-mcp/src/tools/tests.rs` `a_blank_board_means_the_callers_own_as_long_as_it_is_there` | `mcp/tools/lookup_tests.blood` "without a board it is the caller's own, as long as it is there" |
| `clawban-mcp/src/tools/tests.rs` `a_board_is_found_as_agents_name_it` | `mcp/tools/lookup_tests.blood` "a board is found as agents name it" |
| `clawban-mcp/src/tools/tests.rs` `prose_on_a_board_is_fenced_and_keys_are_not` | `mcp/tools/boards_tests.blood` "a card says what its agent does, and nothing of it when the user handles the card" has the key it stands under, marked by its keys in `mcp/marks_tests.blood` "prose is marked, and what other things are looked up by is not" |
| `clawban-mcp/src/tools/tests.rs` `a_hands_off_card_shows_nothing_of_its_agent` | `mcp/tools/boards_tests.blood` "a card says what its agent does, and nothing of it when the user handles the card" |
| `clawban-mcp/src/tools/tests.rs` `a_card_says_what_is_set_on_it` | `mcp/tools/boards_tests.blood` "a card says what is set on it"; its parent and subtasks in "a board shows whose subtasks are whose" |
| `clawban-mcp/src/tools/tests.rs` `a_card_is_found_as_agents_name_it` | `mcp/tools/lookup_tests.blood` "a card is found as agents name it" |
| `clawban-mcp/src/tools/tests.rs` `opening_nothing_in_particular_opens_whats_the_callers_own` | `mcp/tools/page_tests.blood` "opening nothing in particular opens what is the caller's own" |
| `clawban-mcp/src/tools/tests.rs` `repos_come_from_the_settings` | `mcp/tools/page_tests.blood` "repos come from the settings, and what can be linked from where it is" |
| `clawban-mcp/src/tools/tests.rs` `a_link_is_read_as_it_is_written` | `mcp/tools/lookup_tests.blood` "a board is found as agents name it" |
| `clawban-mcp/src/tools/show.rs` `an_issue_says_whose_it_is` | `mcp/tools/boards_tests.blood` "a card says which issue it syncs with, whose that is, and when it has none" |
| `clawban-mcp/src/tools/tests/subtasks.rs` `a_board_shows_whose_subtasks_are_whose` | `mcp/tools/boards_tests.blood` "a board shows whose subtasks are whose" |
| `clawban-mcp/src/tools/tests/subtasks.rs` `a_parent_that_is_not_on_the_board_is_only_named` | `mcp/tools/boards_tests.blood` "a board shows whose subtasks are whose". Setting one comes with `update_card` |
| `clawban-mcp/src/tools/tests/subtasks.rs` `the_status_counts_subtasks_and_says_whose_they_are` | `mcp/tools/status_tests.blood` "the status counts subtasks and says whose they are" |
| `clawban-mcp/src/tools/tests/status.rs` `the_status_counts_and_sorts_the_cards` | `mcp/tools/status_tests.blood` "the status counts and sorts the cards" |
| `clawban-mcp/src/tools/tests/status.rs` `a_finished_agent_is_the_users_turn` | `mcp/tools/status_tests.blood` "a finished agent is the user's turn, or its captain's" |
| `clawban-mcp/src/tools/tests/status.rs` `a_hands_off_card_is_named_and_not_reported_as_waiting` | `mcp/tools/status_tests.blood` "a card the user handles is only named" |
| `clawban-mcp/src/tools/tests/status.rs` `only_prose_is_fenced` | `mcp/tools/status_tests.blood` "only what others wrote is marked" |
| `clawban-mcp/src/tools/tests/status.rs` `open_items_are_listed_in_short_and_the_board_has_them_whole` | `mcp/tools/status_tests.blood` "the inbox, the missions and the last messages are in the status"; the whole items in `mcp/tools/boards_tests.blood` "a board in full has its columns, their cards and what is open in the inbox" |
| `clawban-mcp/src/tools/tests/status.rs` `missions_and_the_last_messages_are_in_the_status` | `mcp/tools/status_tests.blood` "the inbox, the missions and the last messages are in the status" |
| `clawban-mcp/src/tools/tests/status.rs` `the_reminder_fits_the_caller` | `mcp/tools/status_tests.blood` "the reminder at the end fits the caller" |
| `clawban-mcp/src/tools/page/tests.rs` `it_shows_what_needs_the_user_with_links_and_escapes` | `mcp/tools/page_tests.blood` "the page shows what needs the user, with web links, and escapes everything" |
| `clawban-mcp/src/tools/page/tests.rs` `what_the_captain_hasnt_looked_at_isnt_the_users_yet` | `mcp/tools/page_tests.blood` "what the captain hasn't looked at isn't the user's yet" |
| `clawban-mcp/src/tools/page/tests.rs` `a_pull_request_says_what_github_says` | `mcp/tools/page_tests.blood` "a pull request says what GitHub said of it last" |
| `clawban-mcp/src/tools/page/tests.rs` `a_long_column_folds_and_a_hidden_one_stays_out` | `mcp/tools/page_tests.blood` "a long column folds, and a hidden one stays out" |
| `clawban-mcp/src/tools/page/tests.rs` `only_web_links_are_linked` | `mcp/tools/page_tests.blood` "only addresses of the web are linked" |
| `clawban-mcp/src/tools/page/tests.rs` `a_captain_gets_its_own_board_in_a_private_file` | `mcp/tools/page_tests.blood` "the page is of the caller's own board". The private file is `mcp`'s, in step 7 |
| `clawban-mcp/src/tools/page/tests.rs` `the_demo_board_has_a_page` | `mcp/tools/page_tests.blood` "the page shows what needs the user, with web links, and escapes everything", on a made-up board |
| `clawban-mcp/src/tools/page/tests.rs` `captains_learn_to_show_the_board_and_minions_dont` | `rules/captain_tests.blood` "each seat is told its own part": the text with `html_render` goes to a captain and not to a minion |
| `clawban-mcp/src/tools/tests/subtasks.rs` `only_a_parent_with_subtasks_here_refuses_an_agent` | `mcp/tools/agents_tests.blood` "a parent's subtasks get the agents" |
| `clawban-mcp/src/tools/tests/subtasks.rs` `a_parent_is_set_once_and_never_in_a_circle` | `mcp/tools/cards_tests.blood` "a parent is set by title or kept by name, and cleared"; the circle is the rules' to refuse, and the tool passes on what they say |
| `clawban-mcp/src/tools/tests/subtasks.rs` `the_parent_of_a_synced_card_is_linears` | `mcp/tools/cards_tests.blood` "a parent is set by title or kept by name, and cleared": it is asked for each time, and the rules refuse it |
| `clawban-mcp/src/tools/tests/cards.rs` `cards_are_added_all_or_none` | `mcp/tools/cards_tests.blood` "cards are added all or none, in one change" |
| `clawban-mcp/src/tools/tests/cards.rs` `a_whole_brief_is_not_called_thin` | `mcp/tools/cards_tests.blood` "a whole brief isn't called thin" |
| `clawban-mcp/src/tools/tests/cards.rs` `a_card_is_changed_by_its_issues_name` | `mcp/tools/cards_tests.blood` "a card is changed in one step, and only what is new" |
| `clawban-mcp/src/tools/tests/cards.rs` `an_agents_move_leaves_auto_move_alone_and_goes_to_the_top` | `mcp/tools/cards_tests.blood` "a card is changed in one step, and only what is new": the move names no place; that the latest comes first then is in `rules/moves_tests.blood` |
| `clawban-mcp/src/tools/tests/cards.rs` `an_issue_on_two_boards_means_the_card_on_the_live_one` | `mcp/tools/lookup_tests.blood` "a card is found as agents name it" |
| `clawban-mcp/src/tools/tests/cards.rs` `a_hands_off_card_is_left_alone` | `mcp/tools/cards_tests.blood` "a card the user handles is left alone by everybody, and what the rules refuse is passed on"; `watch_pr` in `rules/guard_tests.blood` |
| `clawban-mcp/src/tools/tests/cards.rs` `a_parent_is_set_by_title_or_kept_by_name_and_cleared` | `mcp/tools/cards_tests.blood` "a parent is set by title or kept by name, and cleared" |
| `clawban-mcp/src/tools/tests/config.rs` `a_board_is_deleted_only_by_its_exact_name_and_when_it_is_nobody_elses` | `mcp/tools/cards_tests.blood` "a board is deleted only by its exact name, and the rules' refusal is passed on", `rules/guard_tests.blood` "an agent deletes only a board of the user's own where no agent is at work" |
| `clawban-mcp/src/tools/tests/config.rs` `labels_for_pull_requests_are_set_and_turned_off` | `mcp/tools/cards_tests.blood` "labels for pull requests are set and turned off" |
| `clawban-mcp/src/tools/tests/config.rs` `a_board_is_changed_and_what_was_set_is_cleared` | `mcp/tools/setup_tests.blood` "a board is changed, and what was set is cleared" |
| `clawban-mcp/src/tools/tests/config.rs` `a_board_with_its_crew_starts_no_second_one` | `mcp/tools/crew_tests.blood` "a board gets a captain and a minion, but not a second crew" |
| `clawban-mcp/src/tools/tests/config.rs` `a_boards_labels_and_that_it_is_finished_are_shown` | `mcp/tools/setup_tests.blood` "a new board is set up as asked, in one change, and its crew starts after it"; how they are shown in `mcp/tools/boards_tests.blood` "a board says how it is set up, and nothing of what isn't set" |
| `clawban-mcp/src/tools/tests/config.rs` `a_dry_run_makes_neither_the_linear_project_nor_a_board_of_the_whole_team` | `mcp/tools/setup_tests.blood` "in a dry run neither the Linear project nor a board of the whole team is made, and a new board's crew isn't said to start" |
| `clawban-mcp/src/tools/tests/config.rs` `a_dry_run_says_that_nobody_was_started` | `mcp/tools/crew_tests.blood` "in a dry run nobody is said to be started, seated in a new session or told", `mcp/tools/setup_tests.blood` "in a dry run neither the Linear project nor a board of the whole team is made, and a new board's crew isn't said to start" |
| `clawban-mcp/src/tools/tests/config.rs` `a_linear_board_has_its_teams_columns` | `mcp/tools/setup_tests.blood` "a board for a team of Linear's has its columns, and is limited to one project or gets a new one" |
| `clawban-mcp/src/tools/tests/config.rs` `a_linear_project_is_made_once_and_the_board_is_linked_to_it` | `mcp/tools/setup_tests.blood` "a board for a team of Linear's has its columns, and is limited to one project or gets a new one"; that it is made once and linked in `engine/first_tests.blood` |
| `clawban-mcp/src/tools/tests/config.rs` `a_linear_project_that_cant_be_made_leaves_no_board` | `engine/first_tests.blood` "without its project there is no board, and when nobody knows whether it was made, that is said" |
| `clawban-mcp/src/tools/tests/config.rs` `a_mistake_leaves_no_board_behind` | `mcp/tools/setup_tests.blood` "a mistake leaves no board behind"; a picture that can't be fetched in `engine/first_tests.blood` |
| `clawban-mcp/src/tools/tests/config.rs` `a_new_board_has_the_calling_thread_as_its_captain` | `mcp/tools/setup_tests.blood` "a new board has the calling thread as its captain" |
| `clawban-mcp/src/tools/tests/config.rs` `a_new_board_is_set_up_as_asked` | `mcp/tools/setup_tests.blood` "a new board is set up as asked, in one change, and its crew starts after it", "what goes wrong with the crew of a new board is told, and is no failure" |
| `clawban-mcp/src/tools/tests/config.rs` `a_rex_board_works_in_a_registered_repo` | `mcp/tools/setup_tests.blood` "a board for Rex works in a registered repo" |
| `clawban-mcp/src/tools/tests/config.rs` `teams_and_projects_are_listed` | `mcp/tools/page_tests.blood` "repos come from the settings, and what can be linked from where it is" |
| `clawban-mcp/src/tools/tests/config.rs` `the_tickets_due_today_get_a_board` | `mcp/tools/setup_tests.blood` "the board for today is asked for with what it is to be, and says what came of it" |
| `clawban-mcp/src/tools/tests/config.rs` `what_is_not_connected_says_so` | `linear/gql_tests.blood` "the key goes bare, only in its header; without one nothing is asked", `t3/act_tests.blood` "T3's command comes back in time and says what to do"; that a tool passes such words on in `mcp/tools/imports_tests.blood` "a thread or a pane that a card has already, on whichever board, stays where it is" |
| `clawban-mcp/src/tools/tests/icon.rs` `an_emoji_is_set_and_cleared` | `mcp/tools/setup_tests.blood` "an icon is one emoji, a picture from the web or a file, or cleared" |
| `clawban-mcp/src/tools/tests/icon.rs` `an_image_on_the_web_goes_through_the_guard` | `mcp/tools/setup_tests.blood` "an icon is one emoji, a picture from the web or a file, or cleared"; the guard in `engine/first_tests.blood` |
| `clawban-mcp/src/tools/tests/icon.rs` `only_a_whole_path_to_an_image_is_taken` | `mcp/tools/setup_tests.blood` "an icon is one emoji, a picture from the web or a file, or cleared"; what is no picture in `engine/pictures_tests.blood` |
| `clawban-mcp/src/tools/tests/icon.rs` `a_replaced_image_is_deleted` | `engine/pictures_tests.blood` "the user's board gets its picture in the same save, and the last one's file goes" |
| `clawban-mcp/src/tools/tests/import.rs` `an_issue_becomes_a_card_once` | `mcp/tools/imports_tests.blood` "an issue becomes a card, or the one that is there is shown"; that it is one card in `rules/issues_tests.blood` |
| `clawban-mcp/src/tools/tests/import.rs` `an_imported_issue_is_shown_and_found_by_its_name` | `mcp/tools/imports_tests.blood` "an issue becomes a card, or the one that is there is shown"; found by its name in `mcp/tools/lookup_tests.blood` "a card is found as agents name it" |
| `clawban-mcp/src/tools/tests/import.rs` `a_thread_becomes_a_card_the_user_keeps` | `mcp/tools/imports_tests.blood` "a thread becomes a card the user keeps, or one left to the captain"; its column, agent and project in `rules/threads_tests.blood` "a thread's card goes where its state says, without Clawban's mark", "a thread's card has its link, its agent and its project" |
| `clawban-mcp/src/tools/tests/import.rs` `a_thread_can_be_left_to_the_captain` | `mcp/tools/imports_tests.blood` "a thread becomes a card the user keeps, or one left to the captain" |
| `clawban-mcp/src/tools/tests/import.rs` `a_thread_on_a_card_or_a_captain_is_refused_before_t3_is_asked` | `mcp/tools/imports_tests.blood` "a thread or a pane that a card has already, on whichever board, stays where it is"; whose it is in `rules/threads_tests.blood` "a thread that somebody has, or that nobody read, is not taken" |
| `clawban-mcp/src/tools/tests/import.rs` `a_thread_on_a_linear_board_gets_a_ticket_unless_told_not_to` | `mcp/tools/imports_tests.blood` "a thread becomes a card the user keeps, or one left to the captain"; what the board says in `rules/threads_tests.blood` "a session has an issue if that is asked for, else if the board says so" |
| `clawban-mcp/src/tools/tests/import.rs` `a_rex_pane_becomes_a_card_when_rex_is_on` | `mcp/tools/imports_tests.blood` "a pane of a session becomes a card when Rex is on"; its agent in `rules/threads_tests.blood` "a pane of the user's gets a card of its own, once, and always hands-off" |
| `clawban-mcp/src/tools/tests/watch.rs` `a_coordinator_watches_a_pull_request_and_stops` | `mcp/tools/watch_tests.blood` "a coordinator watches a pull request and stops", "whoever has no seat on the board watches nothing there, unless for its captain"; that a reason is kept in `rules/watch_tests.blood` "watching again keeps since when, and a board watches only so many" |
| `clawban-mcp/src/tools/tests/watch.rs` `a_watcher_hears_where_the_pull_request_stands` | `mcp/tools/watch_tests.blood` "a watcher hears where the pull request stands" |
| `clawban-mcp/src/tools/tests/agents.rs` `an_agent_starts_in_the_project_that_is_asked_for` | `mcp/tools/agents_tests.blood` "an agent starts where the card or its board says, or in the project that is asked for" |
| `clawban-mcp/src/tools/tests/agents.rs` `a_blank_model_is_none` | `mcp/tools/agents_tests.blood` "an agent starts where the card or its board says, or in the project that is asked for" |
| `clawban-mcp/src/tools/tests/agents.rs` `a_parents_subtasks_get_the_agents` | `mcp/tools/agents_tests.blood` "a parent's subtasks get the agents" |
| `clawban-mcp/src/tools/tests/agents.rs` `an_agent_in_rex_starts_with_the_cli_that_is_asked_for` | `mcp/tools/agents_tests.blood` "an agent in Rex starts with the command line that is asked for" |
| `clawban-mcp/src/tools/tests/agents.rs` `an_agent_is_needed_to_talk_to_one` | `mcp/tools/agents_tests.blood` "a message waits its turn or doesn't, and not when the agent asks the user something" |
| `clawban-mcp/src/tools/tests/agents.rs` `a_detached_agent_is_off_the_card_and_goes_on` | `mcp/tools/agents_tests.blood` "an agent is let go of, or its thread put away once it has finished" |
| `clawban-mcp/src/tools/tests/agents.rs` `a_dry_run_says_that_the_pane_wasnt_let_go_of` | `mcp/tools/agents_tests.blood` "in a dry run nothing is said to have reached an agent" |
| `clawban-mcp/src/tools/tests/agents.rs` `a_thread_is_settled_once_its_agent_has_finished` | `mcp/tools/agents_tests.blood` "an agent is let go of, or its thread put away once it has finished" |
| `clawban-mcp/src/tools/tests/agents.rs` `what_rex_cant_do_is_said_in_a_form_to_act_on` | `mcp/tools/agents_tests.blood` "an agent is let go of, or its thread put away once it has finished" |
| `clawban-mcp/src/tools/tests/agents.rs` `a_hands_off_cards_agent_is_the_users` | `mcp/tools/agents_tests.blood` "nobody reaches the agent of a card the user handles, or of another board" |
| `clawban-mcp/src/tools/tests/agents.rs` `nothing_starts_or_settles_in_a_dry_run` | `mcp/tools/agents_tests.blood` "in a dry run nothing is said to have reached an agent" |
| `clawban-mcp/src/tools/tests/agents.rs` `a_thread_becomes_the_captain_by_asking` | `mcp/tools/crew_tests.blood` "a thread becomes the captain by asking, and the seat is emptied" |
| `clawban-mcp/src/tools/tests/agents.rs` `a_captains_pane_is_let_go_of_with_its_seat` | `mcp/tools/crew_tests.blood` "a thread becomes the captain by asking, and the seat is emptied"; the dry run in `mcp/tools/crew_tests.blood` "in a dry run nobody is said to be started, seated in a new session or told" |
| `clawban-mcp/src/tools/tests/messages.rs` `the_captain_asks_the_user_an_agents_question_and_passes_the_answer_on` | `mcp/tools/agents_tests.blood` "the user's answer to an agent's question is passed on" |
| `clawban-mcp/src/tools/tests/messages.rs` `what_isnt_a_question_waits_for_the_users_button` | `mcp/tools/agents_tests.blood` "an approval, a secret and a sign-in are the user's to answer, whoever asks" |
| `clawban-mcp/src/tools/tests/messages.rs` `an_agents_thread_is_read_from_its_end` | `mcp/tools/agents_tests.blood` "an agent's chat is read from its end, with what it asks" |
| `clawban-mcp/src/tools/tests/messages.rs` `what_an_agent_wrote_is_fenced` | `mcp/tools/agents_tests.blood` "an agent's chat is read from its end, with what it asks" has the key it stands under, marked by its keys in `mcp/marks_tests.blood` "prose is marked, and what other things are looked up by is not" |
| `clawban-mcp/src/tools/tests/messages.rs` `a_message_waits_its_turn_or_doesnt` | `mcp/tools/agents_tests.blood` "a message waits its turn or doesn't, and not when the agent asks the user something" |
| `clawban-mcp/src/tools/tests/messages.rs` `an_agent_that_watches_its_pull_request_takes_messages` | `mcp/tools/agents_tests.blood` "a message waits its turn or doesn't, and not when the agent asks the user something" |
| `clawban-mcp/src/tools/tests/messages.rs` `an_agent_with_an_open_question_takes_no_messages` | `mcp/tools/agents_tests.blood` "a message waits its turn or doesn't, and not when the agent asks the user something" |
| `clawban-mcp/src/tools/tests/messages.rs` `an_agent_in_rex_that_waits_has_asked_something` | `mcp/tools/agents_tests.blood` "a message waits its turn or doesn't, and not when the agent asks the user something" |
| `clawban-mcp/src/tools/tests/messages.rs` `a_panes_text_is_what_its_agent_says` | `mcp/tools/agents_tests.blood` "an agent's chat is read from its end, with what it asks" |
| `clawban-mcp/src/tools/tests/messages.rs` `a_card_that_goes_round_in_circles_isnt_steered` | `rules/guard_tests.blood` "an agent that keeps failing is left alone until somebody resets its loop, and the button is the user's" |
| `clawban-mcp/src/tools/tests/messages.rs` `a_guard_that_trips_while_t3_is_asked_stops_the_message` | `rules/guard_tests.blood` "an agent that keeps failing is left alone until somebody resets its loop, and the button is the user's": the rules look when the message is sent, and not before |
| `clawban-mcp/src/tools/tests/messages.rs` `nothing_is_sent_or_answered_in_a_dry_run` | `mcp/tools/agents_tests.blood` "in a dry run nothing is said to have reached an agent" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_captains_reply_comes_back_as_somebody_elses_words` | `mcp/tools/ask_tests.blood` "a captain's or a mate's answer comes back, whole or in part"; the question's fence in `rules/tell_tests.blood` "a message says who sends it, and only those who may send it do" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_question_nobody_answers_in_time_is_still_delivered` | `mcp/tools/ask_tests.blood` "a question nobody answers in time is delivered, and Rex's answers are read there" |
| `clawban-mcp/src/tools/tests/talk.rs` `only_a_chat_with_the_user_asks_other_boards` | `mcp/tools/ask_tests.blood` "only a chat with the user asks, and only somebody who is there" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_missions_mate_is_asked_by_id_or_link` | `mcp/tools/ask_tests.blood` "a captain's or a mate's answer comes back, whole or in part" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_captain_is_asked_by_its_link` | `mcp/tools/ask_tests.blood` "a question nobody answers in time is delivered, and Rex's answers are read there"; the words in `rules/tell_tests.blood` "a message says who sends it, and only those who may send it do" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_mission_without_a_mate_or_an_unknown_one_cant_be_asked` | `mcp/tools/ask_tests.blood` "only a chat with the user asks, and only somebody who is there" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_captain_whose_thread_cant_be_read_isnt_asked` | `mcp/tools/ask_tests.blood` "only a chat with the user asks, and only somebody who is there" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_captain_tells_its_minion_and_the_minion_answers_in_the_inbox` | `mcp/tools/crew_tests.blood` "a captain tells its minion and a mission's mate, and the mate posts to the board"; what it settles in `rules/tell_tests.blood` "what the minion is told settles the items it names, once" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_board_without_a_minion_has_none_to_tell` | `mcp/tools/crew_tests.blood` "a captain tells its minion and a mission's mate, and the mate posts to the board" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_mission_mate_and_its_captain_tell_each_other` | `mcp/tools/crew_tests.blood` "a captain tells its minion and a mission's mate, and the mate posts to the board"; the words in `rules/tell_tests.blood` "a message says who sends it, and only those who may send it do" and `rules/crew_tests.blood` "a note says who left it, and the captain hears what a mission's mate posts" |
| `clawban-mcp/src/tools/tests/talk.rs` `only_a_mission_mate_posts_and_only_its_captain_answers` | `mcp/tools/crew_tests.blood` "a captain tells its minion and a mission's mate, and the mate posts to the board" |
| `clawban-mcp/src/tools/tests/talk.rs` `a_post_is_kept_when_the_captain_cant_be_reached` | `rules/crew_tests.blood` "a note says who left it, and the captain hears what a mission's mate posts": it is saved before the captain is told |
| `clawban-mcp/src/tools/tests/talk.rs` `a_captain_in_rex_gets_the_message_as_it_is` | `mcp/tools/ask_tests.blood` "a question nobody answers in time is delivered, and Rex's answers are read there"; the words, the same for both, in `rules/tell_tests.blood` "a message says who sends it, and only those who may send it do" |
| `clawban-mcp/src/tools/tests/talk.rs` `nobody_is_told_in_a_dry_run` | `mcp/tools/crew_tests.blood` "in a dry run nobody is said to be started, seated in a new session or told" |
| `clawban-mcp/src/tools/tests/notify.rs` `a_captains_question_opens_its_chat` | `mcp/tools/crew_tests.blood` "the user is asked or told, in the name of whoever asks" |
| `clawban-mcp/src/tools/tests/notify.rs` `a_notification_says_something_of_a_known_kind` | `mcp/tools/crew_tests.blood` "the user is asked or told, in the name of whoever asks" |
| `clawban-mcp/src/tools/tests/notify.rs` `a_mission_mates_question_opens_the_missions_chat` | `mcp/tools/crew_tests.blood` "the user is asked or told, in the name of whoever asks" |
| `clawban-mcp/src/tools/tests/notify.rs` `a_question_about_a_card_opens_the_chat_and_an_update_the_card` | `mcp/tools/crew_tests.blood` "the user is asked or told, in the name of whoever asks" |
| `clawban-mcp/src/tools/tests/notify.rs` `a_minion_tells_the_captain_and_not_the_user` | `rules/tell_tests.blood` "an agent notifies the user in the name of the captain or of its own mission" |

## The tools for missions

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/tools/tests/missions.rs` `a_captain_proposes_a_mission_once_and_the_user_starts_it` | `mcp/tools/missions_tests.blood` "a mission is proposed once, and the user starts it" |
| `clawban-mcp/src/tools/tests/missions.rs` `only_the_captain_runs_missions` | `mcp/tools/missions_tests.blood` "only a board's captain, a mission's mate and the user's own chat run missions" |
| `clawban-mcp/src/tools/tests/missions.rs` `the_user_is_asked_only_while_planning_and_three_things_at_most` | `mcp/tools/missions_tests.blood` "the user is asked one decision, and once", `missions/rules_tests.blood` "questions are asked a few at a time, and only while there is something to decide" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_missions_base_branch_is_set_checked_and_cleared` | `mcp/tools/missions_tests.blood` "everything an update brings goes to the engine as one change, the Continue first", `missions/rules_tests.blood` "a mission's own words change, or none of them" |
| `clawban-mcp/src/tools/tests/missions.rs` `an_update_keeps_notes_defaults_and_cards` | `mcp/tools/missions_tests.blood` "everything an update brings goes to the engine as one change, the Continue first", `missions/rules_tests.blood` "cards join and leave a mission, together with what else the call says or not at all" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_card_is_in_one_mission_at_most` | `missions/rules_tests.blood` "cards join and leave a mission, together with what else the call says or not at all" |
| `clawban-mcp/src/tools/tests/missions.rs` `what_only_the_user_decides_is_refused_over_mcp` | `mcp/tools/missions_tests.blood` "what only the user decides, and what Clawban writes itself, no agent sets" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_mate_has_its_own_mission_only` | `mcp/tools/missions_tests.blood` "a mission's mate reaches its own mission and no other", `mcp/tools/missions_tests.blood` "only a board's captain, a mission's mate and the user's own chat run missions" |
| `clawban-mcp/src/tools/tests/missions.rs` `an_answer_the_user_typed_is_recorded` | `mcp/tools/missions_tests.blood` "a question the user answered in the chat is named by its place, its id or its text", `missions/rules_tests.blood` "an answer becomes the next decision in the user's words" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_missions_mate_hears_what_the_user_told_the_captain` | `mcp/tools/missions_tests.blood` "an update says what was recorded and who hears of it", `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_plan_waits_for_the_user_and_the_minion_is_asked_to_review_it` | `mcp/tools/missions_tests.blood` "a plan goes in with its stages in order, and names what it builds on", `missions/plan_tests.blood` "a minion is asked to vet the plan" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_dry_run_says_that_nobody_was_told` | `mcp/tools/missions_tests.blood` "an update says what was recorded and who hears of it", `mcp/tools/missions_tests.blood` "a plan goes in with its stages in order, and names what it builds on", `mcp/tools/build_tests.blood` "a verdict is recorded with its lenses, and the worst of them counts" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_plan_is_refused_when_it_is_thin_early_late_or_too_long` | `missions/plan_tests.blood` "a plan that isn't ready is refused with what is missing", `missions/plan_tests.blood` "a plan is only taken while it is being planned, and with nothing left to ask" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_plans_waves_and_scopes_are_checked_and_shown` | `mcp/tools/missions_tests.blood` "a plan goes in with its stages in order, and names what it builds on", `mcp/tools/mission_info_tests.blood` "a mission shows where its stages stand, and which proof is out of date", `missions/plan_tests.blood` "an order that doesn't hold is refused by name" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_mission_shows_where_its_stages_stand` | `mcp/tools/mission_info_tests.blood` "a mission shows where its stages stand, and which proof is out of date" |
| `clawban-mcp/src/tools/tests/missions.rs` `the_captain_presses_continue_when_the_user_says_so` | `mcp/tools/missions_tests.blood` "an update says what was recorded and who hears of it", `missions/build_tests.blood` "Continue lets the next stage go, for the user or whoever they said it to" |
| `clawban-mcp/src/tools/tests/missions.rs` `who_presses_continue_gets_what_it_means_in_the_answer_and_not_as_a_message` | `mcp/tools/missions_tests.blood` "an update says what was recorded and who hears of it", `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_plans_scopes_are_checked_against_the_repositorys_files` | `missions/plan_tests.blood` "a plan is held against the repo's files, and refused when nobody looked them up" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_frozen_plan_changes_by_amendments_only_and_escapes_are_kept` | `mcp/tools/missions_tests.blood` "everything an update brings goes to the engine as one change, the Continue first", `mcp/tools/mission_info_tests.blood` "a mission shows its record: decisions, review, checks, and what came up in the build", `missions/amendments_tests.blood` "an approved plan changes only through an amendment that the user approves", `missions/amendments_tests.blood` "what planning missed is kept, all of it or none" |
| `clawban-mcp/src/tools/tests/missions.rs` `the_minion_reads_the_plan_then_its_verdict_is_recorded` | `mcp/tools/build_tests.blood` "the plan is read before it is judged", `mcp/tools/build_tests.blood` "a verdict is recorded with its lenses, and the worst of them counts", `mcp/tools/build_tests.blood` "only a board's minion, captain and mate judge its missions" |
| `clawban-mcp/src/tools/tests/missions.rs` `five_lenses_roll_up_and_need_the_current_revision` | `mcp/tools/build_tests.blood` "a verdict is recorded with its lenses, and the worst of them counts", `missions/checks_tests.blood` "a review counts only for the plan it read", `missions/checks_tests.blood` "a review with lenses has all five, once each" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_stages_proof_is_the_captains_to_record_and_only_in_build` | `mcp/tools/build_tests.blood` "a minion and a card's agent prove nothing", `mcp/tools/build_tests.blood` "a proof goes to its stage, with what it shows to be met", `missions/proof_tests.blood` "a stage's proof is recorded, by tag or card, only in Build" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_proof_turns_only_the_criteria_it_names_passing` | `mcp/tools/build_tests.blood` "a proof goes to its stage, with what it shows to be met", `missions/proof_tests.blood` "criteria turn passing only on evidence of their own, for their stage and a commit" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_stages_proof_takes_the_commit_from_its_pull_request` | `missions/proof_tests.blood` "recorded proof is of the commit that is given, or else of the pull request's" |
| `clawban-mcp/src/tools/tests/missions.rs` `the_closing_checks_read_the_build_first` | `mcp/tools/build_tests.blood` "the closing checks read the build first" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_mission_is_done_when_both_checks_pass` | `mcp/tools/build_tests.blood` "a check is recorded, and whoever has to act on it hears what to do", `missions/checks_tests.blood` "both checks have to pass, and the coordinator hears what the minion found" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_captain_without_a_minion_runs_the_checks_itself` | `mcp/tools/build_tests.blood` "a check is recorded, and whoever has to act on it hears what to do", `missions/checks_tests.blood` "a result that says nothing is refused, and one that came early is kept" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_check_is_refused_from_a_card_and_when_it_says_too_little` | `mcp/tools/build_tests.blood` "only a board's minion, captain and mate judge its missions", `mcp/tools/build_tests.blood` "a check is recorded, and whoever has to act on it hears what to do", `missions/checks_tests.blood` "a result that says nothing is refused, and one that came early is kept" |
| `clawban-mcp/src/tools/tests/missions.rs` `notes_count_as_a_handoff_and_a_proof_does_not` | `missions/seats_tests.blood` "the notes a coordinator writes count as its handoff, and short ones don't replace a whole one it just left" |

## The tools for the inbox

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/tools/tests/inbox.rs` `what_the_minion_needs_goes_to_the_users_inbox` | `mcp/tools/inbox_tests.blood` "what the minion needs goes to the inbox of the user", `mcp/tools/inbox_tests.blood` "what the minion says has to make sense", `mcp/tools/inbox_tests.blood` "only a board's minion tells the captain" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_sketch_is_drawn_unless_there_is_a_page` | `mcp/tools/inbox_tests.blood` "a sketch is drawn into the inbox, unless there is a page or it is too big" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_plain_message_is_a_decision_with_a_summary_of_its_own` | `mcp/tools/inbox_tests.blood` "what the minion says has to make sense", `rules/inbox_tests.blood` "a new item is open, from now, and has a short summary" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_board_without_a_crew_has_nobody_to_tell` | `mcp/tools/inbox_tests.blood` "only a board's minion tells the captain" |
| `clawban-mcp/src/tools/tests/inbox.rs` `an_inbox_fences_only_prose` | `mcp/tools/inbox_tests.blood` "an inbox shows what is open, and what is settled when asked" has the key it stands under, marked by its keys in `mcp/marks_tests.blood` "prose is marked, and what other things are looked up by is not" |
| `clawban-mcp/src/tools/tests/inbox.rs` `resolved_items_are_shown_when_asked_for` | `mcp/tools/inbox_tests.blood` "an inbox shows what is open, and what is settled when asked" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_mission_mate_resolves_the_boards_item_and_the_minion_hears_it` | `mcp/tools/inbox_tests.blood` "an item is resolved for the user, dismissed, or held", `rules/inbox_tests.blood` "an item is settled in the words of whoever did it, the minion hears what it waits for, and the captain what the user said elsewhere" |
| `clawban-mcp/src/tools/tests/inbox.rs` `an_item_stays_open_when_the_minion_cant_be_told` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again", `mcp/tools/inbox_tests.blood` "nobody is said to have heard who hasn't". The item is settled at once, and the message to the minion stays owed |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_minion_only_withdraws_what_its_board_asked` | `mcp/tools/inbox_tests.blood` "a minion only withdraws, and only what its own board asked", `rules/inbox_tests.blood` "an agent that only asks can't answer itself, whoever it says it speaks for" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_held_item_is_the_captains_and_an_empty_answer_dismisses` | `mcp/tools/inbox_tests.blood` "an item is resolved for the user, dismissed, or held", `rules/inbox_tests.blood` "an item is settled in the words of whoever did it, the minion hears what it waits for, and the captain what the user said elsewhere" |

## The tools for canvases and Grafana

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_captain_publishes_reads_lists_and_deletes_a_canvas` | `mcp/tools/canvases_tests.blood` "a page is put up with all that was said of it", `mcp/tools/canvases_tests.blood` "a canvas is read by its id, its link, or as the latest", `mcp/tools/canvases_tests.blood` "several canvases go at once, and what stays says why" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_canvas_keeps_what_it_is_for_and_that_it_is_a_favorite` | `mcp/tools/canvases_tests.blood` "a page is put up with all that was said of it", `mcp/tools/canvases_tests.blood` "the list of canvases says whose each is, and each caller what it should tidy up", `rules/canvases_tests.blood` "the next version of a canvas keeps what isn't given", `rules/tidy_tests.blood` "a board's page has the favorites first, then the latest" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_sketch_is_drawn_and_redrawn_as_one_canvas` | `mcp/tools/sketch_tests.blood` "a sketch is put up as a canvas, and again as the same one", `rules/canvases_tests.blood` "the next version of a canvas keeps what isn't given" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_canvas_published_for_a_mission_becomes_its_canvas` | `mcp/tools/canvases_tests.blood` "a page for a mission becomes its canvas", `rules/canvases_tests.blood` "a mission shows a canvas of its board until that is deleted" |
| `clawban-mcp/src/tools/tests/canvases.rs` `another_boards_canvas_is_never_written_over` | `rules/canvases_tests.blood` "a refused canvas command says why and changes nothing" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_canvass_queries_are_checked_before_it_is_published` | `mcp/tools/canvases_tests.blood` "a page's queries are checked before it is put up, and tried after" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_captain_deletes_several_and_hears_what_was_kept` | `mcp/tools/canvases_tests.blood` "several canvases go at once, and what stays says why", `rules/tidy_tests.blood` "a mission's mate deletes its canvases, and everyone else the others" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_mission_mate_tidies_only_its_missions_canvases` | `rules/tidy_tests.blood` "a mission's mate deletes its canvases, and everyone else the others" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_captain_leaves_a_missions_canvases_alone_until_it_is_over` | `rules/tidy_tests.blood` "a mission's mate deletes its canvases, and everyone else the others" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_pile_of_canvases_is_to_be_tidied` | `rules/tidy_tests.blood` "a new canvas too many asks an agent to tidy up, and names the oldest first", `mcp/tools/canvases_tests.blood` "a page is put up with all that was said of it", `mcp/tools/canvases_tests.blood` "the list of canvases says whose each is, and each caller what it should tidy up" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_studio_canvas_is_linked_shown_and_unlinked` | `mcp/tools/canvases_tests.blood` "a page elsewhere is linked, shown and unlinked", `rules/canvases_tests.blood` "a page elsewhere is linked once, and takes a new title" |
| `clawban-mcp/src/tools/tests/canvases.rs` `a_card_agents_canvas_goes_to_its_own_board` | `mcp/tools/canvases_tests.blood` "a page elsewhere is linked, shown and unlinked" |
| `clawban-mcp/src/tools/tests/grafana.rs` `datasources_say_whether_a_canvas_may_read_them` | `mcp/tools/canvases_tests.blood` "Grafana's sources say whether a canvas may read them" |
| `clawban-mcp/src/tools/tests/grafana.rs` `a_query_shows_its_first_rows_and_how_many_there_are` | `mcp/tools/canvases_tests.blood` "a query shows its first rows, how many there are, and whether there were more" |
| `clawban-mcp/src/tools/tests/grafana.rs` `without_grafana_both_tools_say_how_to_set_it_up` | `github/grafana_tests.blood` "without an address or a token Grafana isn't asked", `mcp/tools/canvases_tests.blood` "Grafana's sources say whether a canvas may read them" |
| `clawban-mcp/src/tools/tests/grafana.rs` `a_canvass_queries_are_tried_when_it_is_published` | `mcp/tools/canvases_tests.blood` "a page's queries are checked before it is put up, and tried after" |

## The tools that draw

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/tools/sketch/tests.rs` `a_flow_hands_the_page_its_data_and_keeps_a_plain_list` | `mcp/tools/sketch_tests.blood` "a flow hands the page its data, and keeps a plain list" |
| `clawban-mcp/src/tools/sketch/tests.rs` `what_an_agent_wrote_cant_end_the_script` | `mcp/tools/sketch_tests.blood` "what an agent wrote can't end the script" |
| `clawban-mcp/src/tools/sketch/tests.rs` `a_walkthrough_keeps_only_the_steps_that_lead_somewhere` | `mcp/tools/sketch_tests.blood` "a walkthrough keeps only the steps that lead somewhere" |
| `clawban-mcp/src/tools/sketch/tests.rs` `a_flow_may_have_forty_nodes` | `mcp/tools/sketch_tests.blood` "there is an end to how much is drawn" |
| `clawban-mcp/src/tools/sketch/tests.rs` `options_checklists_and_notes_are_drawn` | `mcp/tools/sketch_tests.blood` "options, checklists and notes are drawn" |
| `clawban-mcp/src/tools/sketch/tests.rs` `a_block_that_cant_be_drawn_says_why` | `mcp/tools/sketch_tests.blood` "a block that can't be drawn says why, and slips are passed over" |
| `clawban-mcp/src/tools/sketch/tests.rs` `slips_are_passed_over` | `mcp/tools/sketch_tests.blood` "a block that can't be drawn says why, and slips are passed over" |
| `clawban-mcp/src/tools/tests/picture.rs` `a_picture_goes_where_it_was_asked_for` | `mcp/tools/picture_tests.blood` "a picture goes where it was asked for", `engine/drawing_tests.blood` "a picture goes to its file and onto the pull request, and nothing stays among ours" |
| `clawban-mcp/src/tools/tests/picture.rs` `a_picture_with_no_path_goes_to_clawbans_own_folder` | `mcp/tools/picture_tests.blood` "a picture goes where it was asked for", `engine/drawing_tests.blood` "a picture goes to its file and onto the pull request, and nothing stays among ours" |
| `clawban-mcp/src/tools/tests/picture.rs` `a_folder_that_is_there_keeps_who_may_read_it` | `work/others_tests.blood` "a file is saved through no link, also when one was put there after the look". No folder is made or changed for a picture: a path into one that isn't there is refused |
| `clawban-mcp/src/tools/tests/picture.rs` `a_dev_build_writes_pictures_only_outside_the_shipped_apps_folder` | `engine/drawing_tests.blood` "a picture that may not go there isn't drawn, and what is there stays" |
| `clawban-mcp/src/tools/tests/picture.rs` `the_shipped_app_writes_pictures_wherever_it_is_asked_to` | `mcp/tools/picture_tests.blood` "what can't be drawn is refused before anything is", `engine/drawing_tests.blood` "a picture that may not go there isn't drawn, and what is there stays". A picture never goes into Clawban's own folder by its path, in no build |
| `clawban-mcp/src/tools/tests/picture.rs` `what_cant_be_drawn_is_refused_before_anything_is` | `mcp/tools/picture_tests.blood` "what can't be drawn is refused before anything is", `rules/canvases_tests.blood` "a refused canvas command says why and changes nothing" |
| `clawban-mcp/src/tools/tests/picture.rs` `a_page_that_cant_be_drawn_or_is_too_long_says_so` | `mcp/tools/picture_tests.blood` "a picture goes where it was asked for", `engine/drawing_tests.blood` "after a drawing that failed nothing is left, and nothing is put anywhere" |
| `clawban-mcp/src/tools/tests/picture.rs` `a_picture_is_put_on_a_pull_request_once` | `mcp/tools/picture_tests.blood` "a picture on a pull request says where it is, or why it isn't there", `engine/drawing_tests.blood` "a picture goes to its file and onto the pull request, and nothing stays among ours" |
| `clawban-mcp/src/tools/tests/picture.rs` `a_dry_run_keeps_the_picture_and_puts_it_nowhere` | `mcp/tools/picture_tests.blood` "a picture on a pull request says where it is, or why it isn't there" |
| `clawban-mcp/src/tools/tests/picture.rs` `a_picture_that_couldnt_be_posted_is_kept` | `mcp/tools/picture_tests.blood` "a picture on a pull request says where it is, or why it isn't there" |
| `clawban-mcp/src/tools/tests/picture.rs` `every_role_draws_its_own_boards_canvases_only` | `mcp/tools/picture_tests.blood` "every role draws its own board's canvases only", `tables/tools_tests.blood` "each role has the recorded tools" |

## Requests and tokens

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/server/http.rs` `malformed_framing_is_refused_at_once` | `mcp/http_tests.blood` "a request whose length could be read in two ways is refused at once" |
| `clawban-mcp/src/server/http.rs` `a_head_over_the_limit_is_refused_whether_or_not_it_ends` | `mcp/http_tests.blood` "a head over the limit is refused whether or not it ends" |
| `clawban-mcp/src/server/http.rs` `a_request_is_read_once_its_head_is_there` | `mcp/http_tests.blood` "a request is read once its head is there, however it is cut" |
| `clawban-mcp/src/server/http.rs` `only_a_loopback_name_with_the_port_is_this_server` | `mcp/http_tests.blood` "only a loopback name with the port is this server, and any origin is a web page" |
| `clawban-mcp/src/server/http.rs` `an_empty_origin_doesnt_hide_another` | `mcp/http_tests.blood` "only a loopback name with the port is this server, and any origin is a web page" |
| `clawban-mcp/src/server/http.rs` `an_answer_says_how_long_it_is` | `mcp/http_tests.blood` "an answer says how long it is" |
| `clawban-mcp/src/auth/mod.rs` `a_token_is_compared_as_a_whole` | `mcp/token_tests.blood` "the server's own token is known whole, and any other goes on as its hash" |
| `clawban-mcp/src/auth/mod.rs` `each_token_opens_what_it_is_for` | `mcp/token_tests.blood` "the server's own token is known whole, and any other goes on as its hash", `mcp/guard_tests.blood` "a stranger gets nothing, and a tool must have a name we know" |

## The server

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/server/tests.rs` `only_a_well_formed_local_request_with_a_token_gets_in` | `mcp/serve_tests.blood` "only a well-formed request from this Mac with a token gets in, and no answer has the token" |
| `clawban-mcp/src/server/tests.rs` `it_answers_its_three_endpoints` | `mcp/serve_tests.blood` "it answers what it is asked, and ends when another engine is there" |
| `clawban-mcp/src/server/tests.rs` `a_panes_token_opens_only_its_panes_part` | `mcp/serve_tests.blood` "a pane's token opens its pane's part, and each refusal is noted" |
| `clawban-mcp/src/server/tests.rs` `one_connection_too_many_is_told_so_at_once` | `mcp/serve_tests.blood` "one connection too many is told so at once" |
| `clawban-mcp/src/server/tests.rs` `a_request_that_stands_still_is_dropped` | `mcp/serve_tests.blood` "a request that stands still is dropped" |
| `clawban-mcp/src/server/tests.rs` `a_request_in_pieces_is_read` | `mcp/serve_tests.blood` "it answers what it is asked, and ends when another engine is there" |
| `clawban-mcp/src/server/tests.rs` `stopping_takes_the_config_away_and_frees_the_port` | `mcp/serve_tests.blood` "a slow tool holds up nobody, and is still answered when the engine ends" |
| `clawban-mcp/src/server/tests.rs` `every_launch_has_a_token_of_its_own` | `mcp/token_tests.blood` "the server's own token is known whole, and any other goes on as its hash" |
| `clawban-mcp/src/server/tests.rs` `a_dev_server_whose_port_is_taken_goes_elsewhere_and_never_to_the_shipped_apps` | not covered: macOS picks the port each time, and the file says which |
| `clawban-mcp/src/server/tests.rs` `it_counts_the_tool_calls` | not covered: nothing shows the number |
| `clawban-mcp/src/server/config.rs` `the_shipped_app_always_takes_the_file` | `store/place_tests.blood` "a development build has its own folder unless told otherwise, and only the installed app gets the installed one". Nobody else writes a file there, so there is nobody to take it from |
| `clawban-mcp/src/server/config.rs` `another_build_leaves_the_file_to_a_running_shipped_app` | `store/place_tests.blood` "the installed app's folder is refused however it is written" |
| `clawban-mcp/src/server/config.rs` `another_build_takes_the_file_when_nothing_running_holds_it` | `mcp/serve_tests.blood` "it answers what it is asked, and ends when another engine is there". A folder has one engine, and `scripts/mcp/check.sh` shows that it has one server at a time |
| `clawban-mcp/src/server/config.rs` `the_file_and_a_new_folder_are_private` | `mcp/serve_tests.blood` "it answers what it is asked, and ends when another engine is there", `files/folder_tests.blood` "on a real disk, files are private from their first moment, and a killed save leaves the old one" |
| `clawban-mcp/src/server/config.rs` `a_link_is_neither_read_nor_written_through` | `files/folder_tests.blood` "on a real disk, a link is replaced and never followed, and a save that fails leaves nothing" |
| `clawban-mcp/src/server/config.rs` `a_dev_build_removes_the_file_and_the_shipped_app_leaves_its_mark` | `mcp/serve_tests.blood` "a slow tool holds up nobody, and is still answered when the engine ends": each build takes its file away. No mark stays: whether the bridge may open the app is said by where it lies |
| `clawban-mcp/src/server/config.rs` `somebody_elses_file_is_left_alone` | `mcp/serve_tests.blood` "it answers what it is asked, and ends when another engine is there" |

## The bridge

| Rust test | Blood |
| --- | --- |
| `clawban-mcp-bridge/src/config.rs` `the_file_is_the_one_named_else_the_one_in_the_root_else_the_dev_builds` | `mcp/bridge/bridge_tests.blood` "any other bridge keeps away from the installed app's folder" |
| `clawban-mcp-bridge/src/config.rs` `the_shipped_app_is_never_asked` | `mcp/bridge/bridge_tests.blood` "any other bridge keeps away from the installed app's folder" |
| `clawban-mcp-bridge/src/config.rs` `the_installed_apps_own_bridge_reads_its_file_and_may_launch_it` | `store/place_tests.blood` "only a program of the installed app's own bundle counts as that app", `mcp/bridge/bridge_tests.blood` "only the installed app's own bridge starts an app, and that one by its full path", `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/config.rs` `the_shipped_app_is_not_asked_through_a_link_before_its_file_is_there` | `store/place_tests.blood` "the installed app's folder is refused however it is written" |
| `clawban-mcp-bridge/src/config.rs` `a_file_without_a_server_says_whether_the_app_may_be_launched` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice". Only the bridge's own place says whether it may, not the file |
| `clawban-mcp-bridge/src/config.rs` `a_token_file_is_used_and_nothing_else_ever_is` | `mcp/bridge/bridge_tests.blood` "a pane's token file is an ordinary one, and nothing else is read in its place" |
| `clawban-mcp-bridge/src/app_tests.rs` `it_speaks_json_rpc` | `mcp/bridge/bridge_tests.blood` "the protocol: what it is, what it doesn't know, and nothing for a notification" |
| `clawban-mcp-bridge/src/app_tests.rs` `a_list_and_a_call_reach_the_app` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/app_tests.rs` `an_app_that_restarted_is_found_again` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/app_tests.rs` `a_call_that_may_have_been_done_isnt_sent_twice` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/app_tests.rs` `a_token_of_its_own_never_gives_way_to_the_main_one` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice", `mcp/bridge/bridge_tests.blood` "a pane's token file is an ordinary one, and nothing else is read in its place" |
| `clawban-mcp-bridge/src/app_tests.rs` `a_token_that_isnt_ready_is_waited_for` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/app_tests.rs` `only_the_shipped_app_is_launched` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice", `mcp/bridge/bridge_tests.blood` "only the installed app's own bridge starts an app, and that one by its full path" |
| `clawban-mcp-bridge/src/app_tests.rs` `the_real_launcher_asks_the_user_instead` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/launch.rs` `it_is_opened_by_its_id_and_else_by_where_the_bridge_is` | not covered: it is opened by where the bridge is, so never another copy |
| `clawban-mcp-bridge/src/launch.rs` `only_the_shipped_apps_bridge_may_open_it` | `store/place_tests.blood` "only a program of the installed app's own bundle counts as that app", `mcp/bridge/bridge_tests.blood` "only the installed app's own bridge starts an app, and that one by its full path" |

## Telling the command lines

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/setup/tests.rs` `codex_is_told_once_and_everything_else_in_its_config_stays` | `mcp/setup_tests.blood` "Codex and Antigravity are told once, all else in their settings stays, and taking it out restores every byte", `work/others_tests.blood` "a file is made, replaced with its mode, and removed, and a link stays a link": a file that is there keeps its mode |
| `clawban-mcp/src/setup/tests.rs` `a_quoted_codex_table_is_changed_in_place` | `mcp/setup_tests.blood` "Codex's settings are read as TOML, whatever the form of our entry" |
| `clawban-mcp/src/setup/tests.rs` `codex_configs_are_read_as_toml_whatever_their_form` | `mcp/setup_tests.blood` "Codex's settings are read as TOML, whatever the form of our entry", `mcp/setup_tests.blood` "settings that aren't there are made, and those nobody can read stay as they are". `clawban` as a table in one line has to be changed by hand, also to take it out |
| `clawban-mcp/src/setup/tests.rs` `antigravity_is_told_once_and_everything_else_in_its_config_stays` | `mcp/setup_tests.blood` "Codex and Antigravity are told once, all else in their settings stays, and taking it out restores every byte", `mcp/setup_tests.blood` "settings that aren't there are made, and those nobody can read stay as they are" |
| `clawban-mcp/src/setup/tests.rs` `a_config_that_isnt_there_is_made_for_the_user_alone` | `mcp/setup_tests.blood` "settings that aren't there are made, and those nobody can read stay as they are", `work/others_tests.blood` "a file is made, replaced with its mode, and removed, and a link stays a link", `work/others_tests.blood` "what is missing of a folder is made for the user alone, below one that is there" |
| `clawban-mcp/src/setup/tests.rs` `a_config_that_is_a_link_is_refused` | `work/others_tests.blood` "a file is made, replaced with its mode, and removed, and a link stays a link": a link is followed, and the file it leads to changes, as with the hooks |
| `clawban-mcp/src/setup/tests.rs` `a_config_under_a_linked_folder_is_refused` | `work/others_tests.blood` "what is missing of a folder is made for the user alone, below one that is there": a link that leads to a folder is as good as one, as with the hooks |
| `clawban-mcp/src/setup/tests.rs` `claude_is_told_in_t3s_config_and_in_the_users_own` | `mcp/setup_tests.blood` "Claude Code is told in T3 Code's settings and in the user's own, and only what isn't so already": it is asked only for what isn't so already |
| `clawban-mcp/src/setup/tests.rs` `what_claude_says_when_it_fails_is_passed_on` | `mcp/setup_tests.blood` "what Claude Code says when it fails is passed on, and after a time limit it isn't asked again" |
| `clawban-mcp/src/setup/tests.rs` `asking_how_the_clis_stand_starts_no_process` | `mcp/setup_tests.blood` "Claude Code is told in T3 Code's settings and in the user's own, and only what isn't so already", `mcp/setup_tests.blood` "a development build, a bridge no file can name and a dry run change nothing and start nothing" |
| `clawban-mcp/src/setup/tests.rs` `a_dev_build_is_never_added_to_a_cli` | `mcp/setup_tests.blood` "a development build, a bridge no file can name and a dry run change nothing and start nothing" |
| `clawban-mcp/src/setup/tests.rs` `a_bridge_no_config_can_name_is_refused` | `mcp/setup_tests.blood` "a development build, a bridge no file can name and a dry run change nothing and start nothing" |
