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
| `clawban-mcp/src/tools/tests/missions.rs` `a_dry_run_says_that_nobody_was_told` | `mcp/tools/missions_tests.blood` "an update says what was recorded and who hears of it", `mcp/tools/missions_tests.blood` "a plan goes in with its stages in order, and names what it builds on". The verdict's words come with `review_plan` |
| `clawban-mcp/src/tools/tests/missions.rs` `a_plan_is_refused_when_it_is_thin_early_late_or_too_long` | `missions/plan_tests.blood` "a plan that isn't ready is refused with what is missing", `missions/plan_tests.blood` "a plan is only taken while it is being planned, and with nothing left to ask" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_plans_waves_and_scopes_are_checked_and_shown` | `mcp/tools/missions_tests.blood` "a plan goes in with its stages in order, and names what it builds on", `mcp/tools/mission_info_tests.blood` "a mission shows where its stages stand, and which proof is out of date", `missions/plan_tests.blood` "an order that doesn't hold is refused by name" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_mission_shows_where_its_stages_stand` | `mcp/tools/mission_info_tests.blood` "a mission shows where its stages stand, and which proof is out of date" |
| `clawban-mcp/src/tools/tests/missions.rs` `the_captain_presses_continue_when_the_user_says_so` | `mcp/tools/missions_tests.blood` "an update says what was recorded and who hears of it", `missions/build_tests.blood` "Continue lets the next stage go, for the user or whoever they said it to" |
| `clawban-mcp/src/tools/tests/missions.rs` `who_presses_continue_gets_what_it_means_in_the_answer_and_not_as_a_message` | `mcp/tools/missions_tests.blood` "an update says what was recorded and who hears of it", `missions/rules_tests.blood` "a caller hears of its own step in the answer, and another by a message" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_plans_scopes_are_checked_against_the_repositorys_files` | `missions/plan_tests.blood` "a plan is held against the repo's files, and refused when nobody looked them up" |
| `clawban-mcp/src/tools/tests/missions.rs` `a_frozen_plan_changes_by_amendments_only_and_escapes_are_kept` | `mcp/tools/missions_tests.blood` "everything an update brings goes to the engine as one change, the Continue first", `mcp/tools/mission_info_tests.blood` "a mission shows its record: decisions, review, checks, and what came up in the build", `missions/amendments_tests.blood` "an approved plan changes only through an amendment that the user approves", `missions/amendments_tests.blood` "what planning missed is kept, all of it or none" |
| `clawban-mcp/src/tools/tests/missions.rs` `the_minion_reads_the_plan_then_its_verdict_is_recorded` | later: step 7: `mcp.tools`: `review_plan` |
| `clawban-mcp/src/tools/tests/missions.rs` `five_lenses_roll_up_and_need_the_current_revision` | later: step 7: `mcp.tools`: `review_plan` |
| `clawban-mcp/src/tools/tests/missions.rs` `a_stages_proof_is_the_captains_to_record_and_only_in_build` | later: step 7: `mcp.tools`: `stage_proof`, `check_result` |
| `clawban-mcp/src/tools/tests/missions.rs` `a_proof_turns_only_the_criteria_it_names_passing` | later: step 7: `mcp.tools`: `stage_proof`, `check_result` |
| `clawban-mcp/src/tools/tests/missions.rs` `a_stages_proof_takes_the_commit_from_its_pull_request` | later: step 7: `mcp.tools`: `stage_proof`, `check_result` |
| `clawban-mcp/src/tools/tests/missions.rs` `the_closing_checks_read_the_build_first` | later: step 7: `mcp.tools`: `stage_proof`, `check_result` |
| `clawban-mcp/src/tools/tests/missions.rs` `a_mission_is_done_when_both_checks_pass` | later: step 7: `mcp.tools`: `stage_proof`, `check_result` |
| `clawban-mcp/src/tools/tests/missions.rs` `a_captain_without_a_minion_runs_the_checks_itself` | later: step 7: `mcp.tools`: `stage_proof`, `check_result` |
| `clawban-mcp/src/tools/tests/missions.rs` `a_check_is_refused_from_a_card_and_when_it_says_too_little` | later: step 7: `mcp.tools`: `stage_proof`, `check_result` |
| `clawban-mcp/src/tools/tests/missions.rs` `notes_count_as_a_handoff_and_a_proof_does_not` | later: step 7: `mcp.tools`: `stage_proof`; who keeps a coordinator's handoff is the engine's |
