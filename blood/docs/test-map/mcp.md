# The MCP server and its tools

## The list of tools

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/registry_tests.rs` `every_definition_is_the_swift_apps` | `tables/tools_tests.blood` "the tools are the recorded ones, name by name and argument by argument" |
| `clawban-mcp/src/registry_tests.rs` `a_tool_is_filed_under_the_name_in_its_definition` | `tables/tools_tests.blood` "the tools are the recorded ones, name by name and argument by argument". A tool's definition is made from its row, so there is one name |
| `clawban-mcp/src/registry_tests.rs` `the_names_from_when_captains_were_masters_still_work` | later: step 7: `mcp.tools` reads the calls. The old names are written above `tables.tools()` |
| `clawban-mcp/src/registry_tests.rs` `a_call_needs_only_a_name` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/registry_tests.rs` `an_answer_is_mcp_content` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `the_lists_are_the_swift_apps` | `tables/tools_tests.blood` "each role has the recorded tools" |
| `clawban-mcp/src/authz/tests.rs` `the_document_says_the_same_as_the_lists` | `tables/make_tests.blood` "what is made from the tables is up to date": the document is made from the same rows |
| `clawban-mcp/src/authz/tests.rs` `each_role_gets_its_tools_and_no_others` | later: step 7: the MCP server, `mcp`. Which tools each role has is in `tables/tools_tests.blood` "each role has the recorded tools" |
| `clawban-mcp/src/authz/tests.rs` `a_t3_agent_clawban_started_is_held_to_its_role` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `the_user_may_use_every_tool` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `everybody_is_who_the_boards_say` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `only_a_t3_agent_clawban_started_is_confined` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_confined_caller_stays_on_its_own_board` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_card_agent_reaches_only_its_own_card` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_coordinator_cant_have_a_file_read_as_an_icon` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_token_works_only_in_its_own_pane` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_pane_nobody_knows_is_no_way_out_of_a_thread` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_token_keeps_its_scope_when_the_board_is_gone` | later: step 7: the MCP server, `mcp` |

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
| `clawban-mcp/src/tools/tests.rs` `prose_on_a_board_is_fenced_and_keys_are_not` | later: step 7: the MCP server, `mcp`, marks it by its keys. Which key it stands under is in `mcp/tools/boards_tests.blood` "a card says what its agent does, and nothing of it when the user handles the card" |
| `clawban-mcp/src/tools/tests.rs` `a_hands_off_card_shows_nothing_of_its_agent` | `mcp/tools/boards_tests.blood` "a card says what its agent does, and nothing of it when the user handles the card" |
| `clawban-mcp/src/tools/tests.rs` `a_card_says_what_is_set_on_it` | `mcp/tools/boards_tests.blood` "a card says what is set on it"; its parent and subtasks in "a board shows whose subtasks are whose" |
| `clawban-mcp/src/tools/tests.rs` `a_card_is_found_as_agents_name_it` | `mcp/tools/lookup_tests.blood` "a card is found as agents name it" |
| `clawban-mcp/src/tools/tests.rs` `opening_nothing_in_particular_opens_whats_the_callers_own` | later: step 7: `mcp.tools`: `open` |
| `clawban-mcp/src/tools/tests.rs` `repos_come_from_the_settings` | later: step 7: `mcp.tools`: `list_repos` |
| `clawban-mcp/src/tools/tests.rs` `a_link_is_read_as_it_is_written` | `mcp/tools/lookup_tests.blood` "a board is found as agents name it" |
| `clawban-mcp/src/tools/show.rs` `an_issue_says_whose_it_is` | `mcp/tools/boards_tests.blood` "a card says which issue it syncs with, whose that is, and when it has none" |
| `clawban-mcp/src/tools/tests/subtasks.rs` `a_board_shows_whose_subtasks_are_whose` | `mcp/tools/boards_tests.blood` "a board shows whose subtasks are whose" |
| `clawban-mcp/src/tools/tests/subtasks.rs` `a_parent_that_is_not_on_the_board_is_only_named` | `mcp/tools/boards_tests.blood` "a board shows whose subtasks are whose". Setting one comes with `update_card` |
| `clawban-mcp/src/tools/tests/subtasks.rs` `the_status_counts_subtasks_and_says_whose_they_are` | later: step 7: `mcp.tools`: `board_status` |
| `clawban-mcp/src/tools/tests/subtasks.rs` `only_a_parent_with_subtasks_here_refuses_an_agent` | later: step 7: `mcp.tools`: `start_agent` |
| `clawban-mcp/src/tools/tests/subtasks.rs` `a_parent_is_set_once_and_never_in_a_circle` | later: step 7: `mcp.tools`: `update_card` |
| `clawban-mcp/src/tools/tests/subtasks.rs` `the_parent_of_a_synced_card_is_linears` | later: step 7: `mcp.tools`: `update_card` |
