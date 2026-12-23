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
| `clawban-mcp-bridge/src/config.rs` `the_file_is_the_one_named_else_the_one_in_the_root_else_the_dev_builds` | `mcp/bridge/bridge_tests.blood` "any other bridge keeps away from the installed app's folder, and one that looks elsewhere opens nothing" |
| `clawban-mcp-bridge/src/config.rs` `the_shipped_app_is_never_asked` | `mcp/bridge/bridge_tests.blood` "any other bridge keeps away from the installed app's folder, and one that looks elsewhere opens nothing" |
| `clawban-mcp-bridge/src/config.rs` `the_installed_apps_own_bridge_reads_its_file_and_may_launch_it` | `store/place_tests.blood` "only a program of the installed app's own bundle counts as that app", `mcp/bridge/bridge_tests.blood` "any other bridge keeps away from the installed app's folder, and one that looks elsewhere opens nothing", `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/config.rs` `the_shipped_app_is_not_asked_through_a_link_before_its_file_is_there` | `store/place_tests.blood` "the installed app's folder is refused however it is written" |
| `clawban-mcp-bridge/src/config.rs` `a_file_without_a_server_says_whether_the_app_may_be_launched` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice". Only the bridge's own place says whether it may, not the file |
| `clawban-mcp-bridge/src/config.rs` `a_token_file_is_used_and_nothing_else_ever_is` | `mcp/bridge/bridge_tests.blood` "a pane's token file is an ordinary one, and nothing else is read in its place" |
| `clawban-mcp-bridge/src/app_tests.rs` `it_speaks_json_rpc` | `mcp/bridge/bridge_tests.blood` "the protocol: what it is, what it doesn't know, and nothing for a notification" |
| `clawban-mcp-bridge/src/app_tests.rs` `a_list_and_a_call_reach_the_app` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/app_tests.rs` `an_app_that_restarted_is_found_again` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/app_tests.rs` `a_call_that_may_have_been_done_isnt_sent_twice` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/app_tests.rs` `a_token_of_its_own_never_gives_way_to_the_main_one` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice", `mcp/bridge/bridge_tests.blood` "a pane's token file is an ordinary one, and nothing else is read in its place" |
| `clawban-mcp-bridge/src/app_tests.rs` `a_token_that_isnt_ready_is_waited_for` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/app_tests.rs` `only_the_shipped_app_is_launched` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice", `mcp/bridge/bridge_tests.blood` "any other bridge keeps away from the installed app's folder, and one that looks elsewhere opens nothing" |
| `clawban-mcp-bridge/src/app_tests.rs` `the_real_launcher_asks_the_user_instead` | `mcp/bridge/bridge_tests.blood` "the agent gets its answer whatever becomes of the server, and nothing is done twice" |
| `clawban-mcp-bridge/src/launch.rs` `it_is_opened_by_its_id_and_else_by_where_the_bridge_is` | not covered: it is opened by where the bridge is, so never another copy |
| `clawban-mcp-bridge/src/launch.rs` `only_the_shipped_apps_bridge_may_open_it` | `store/place_tests.blood` "only a program of the installed app's own bundle counts as that app", `mcp/bridge/bridge_tests.blood` "any other bridge keeps away from the installed app's folder, and one that looks elsewhere opens nothing" |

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
