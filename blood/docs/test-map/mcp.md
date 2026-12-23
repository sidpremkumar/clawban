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
| `clawban-mcp/src/tools/tests/missions.rs` `notes_count_as_a_handoff_and_a_proof_does_not` | later: step 7: `mcp.tools`: `stage_proof`; who keeps a coordinator's handoff is the engine's |

## The tools for the inbox

| Rust test | Blood |
| --- | --- |
| `clawban-mcp/src/tools/tests/inbox.rs` `what_the_minion_needs_goes_to_the_users_inbox` | `mcp/tools/inbox_tests.blood` "what the minion needs goes to the inbox of the user", `mcp/tools/inbox_tests.blood` "what the minion says has to make sense", `mcp/tools/inbox_tests.blood` "only a board's minion tells the captain" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_sketch_is_drawn_unless_there_is_a_page` | `mcp/tools/inbox_tests.blood` "a sketch is drawn into the inbox, unless there is a page or it is too big" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_plain_message_is_a_decision_with_a_summary_of_its_own` | `mcp/tools/inbox_tests.blood` "what the minion says has to make sense", `rules/inbox_tests.blood` "a new item is open, from now, and has a short summary" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_board_without_a_crew_has_nobody_to_tell` | `mcp/tools/inbox_tests.blood` "only a board's minion tells the captain" |
| `clawban-mcp/src/tools/tests/inbox.rs` `an_inbox_fences_only_prose` | later: step 7: the MCP server, `mcp`, marks it by its keys. Which key it stands under is in `mcp/tools/inbox_tests.blood` "an inbox shows what is open, and what is settled when asked" |
| `clawban-mcp/src/tools/tests/inbox.rs` `resolved_items_are_shown_when_asked_for` | `mcp/tools/inbox_tests.blood` "an inbox shows what is open, and what is settled when asked" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_mission_mate_resolves_the_boards_item_and_the_minion_hears_it` | `mcp/tools/inbox_tests.blood` "an item is resolved for the user, dismissed, or held", `rules/inbox_tests.blood` "an item is settled in the words of whoever did it, and the minion hears what it waits for" |
| `clawban-mcp/src/tools/tests/inbox.rs` `an_item_stays_open_when_the_minion_cant_be_told` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again", `mcp/tools/inbox_tests.blood` "nobody is said to have heard who hasn't". The item is settled at once, and the message to the minion stays owed |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_minion_only_withdraws_what_its_board_asked` | `mcp/tools/inbox_tests.blood` "a minion only withdraws, and only what its own board asked", `rules/inbox_tests.blood` "an agent that only asks can't answer itself, whoever it says it speaks for" |
| `clawban-mcp/src/tools/tests/inbox.rs` `a_held_item_is_the_captains_and_an_empty_answer_dismisses` | `mcp/tools/inbox_tests.blood` "an item is resolved for the user, dismissed, or held", `rules/inbox_tests.blood` "an item is settled in the words of whoever did it, and the minion hears what it waits for" |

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
