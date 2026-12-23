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
| `clawban-mcp/src/authz/tests.rs` `the_document_says_the_same_as_the_lists` | `tables/make_tests.blood` "what is made from the tables is up to date": the document is made from the same rows |
| `clawban-mcp/src/authz/tests.rs` `each_role_gets_its_tools_and_no_others` | `mcp/guard_tests.blood` "each role gets its tools and no others" |
| `clawban-mcp/src/authz/tests.rs` `a_t3_agent_clawban_started_is_held_to_its_role` | `mcp/guard_tests.blood` "each role gets its tools and no others", and that such an agent is confined in `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board" |
| `clawban-mcp/src/authz/tests.rs` `the_user_may_use_every_tool` | `mcp/guard_tests.blood` "the user's own agents may use every tool, and a coordinator that isn't confined all but theirs" |
| `clawban-mcp/src/authz/tests.rs` `everybody_is_who_the_boards_say` | `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board" |
| `clawban-mcp/src/authz/tests.rs` `only_a_t3_agent_clawban_started_is_confined` | `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board" |
| `clawban-mcp/src/authz/tests.rs` `a_confined_caller_stays_on_its_own_board` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_card_agent_reaches_only_its_own_card` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_coordinator_cant_have_a_file_read_as_an_icon` | later: step 7: the MCP server, `mcp` |
| `clawban-mcp/src/authz/tests.rs` `a_token_works_only_in_its_own_pane` | `mcp/guard_tests.blood` "a token works only in its own pane" |
| `clawban-mcp/src/authz/tests.rs` `a_pane_nobody_knows_is_no_way_out_of_a_thread` | `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board", and the tool it may not use in `mcp/guard_tests.blood` "the user's own agents may use every tool, and a coordinator that isn't confined all but theirs" |
| `clawban-mcp/src/authz/tests.rs` `a_token_keeps_its_scope_when_the_board_is_gone` | `engine/known_tests.blood` "who calls is known by its token, else by a pane or a thread that is on a board". That the tools then refuse other boards comes with `mcp.tools` |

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
