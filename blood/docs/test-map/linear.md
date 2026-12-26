# Linear

What `linear` does: the plan of a sync, Linear's answers, and the sign-in. Importing an issue is in `rules-cards.md`, and
what the clock starts belongs to `monitor`.

## The plan of a sync

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `columns_mirror_states` | `linear/columns_tests.blood` "columns mirror the states: names and colours follow, and the user's order and own colour stay" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `reordered_columns_survive_reconcile` | `linear/columns_tests.blood` "columns mirror the states: names and colours follow, and the user's order and own colour stay" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `column_order_maps_the_shown_index_to_the_full_list` | `rules/boards_tests.blood` "a moved column goes before another one, or behind the last on show" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_column_moves_to_an_index_among_the_shown` | `rules/boards_tests.blood` "a moved column goes before another one, or behind the last on show" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_new_state_goes_after_its_linear_predecessor` | `linear/columns_tests.blood` "a new state goes after the one before it in Linear, and cards of a removed one to the first column" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_removed_state_is_dropped` | `linear/columns_tests.blood` "a new state goes after the one before it in Linear, and cards of a removed one to the first column" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `colors_follow_linear_and_the_users_pick_stays` | `linear/columns_tests.blood` "columns mirror the states: names and colours follow, and the user's order and own colour stay" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `pull_inserts_updates_and_removes` | `linear/sync_tests.blood` "a pull adds, changes and removes cards, and sends nothing back" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_list_that_isnt_complete_removes_nothing` | `linear/sync_tests.blood` "an edit to an issue that left the board isn't lost, and a card at work stays", `linear/sync_tests.blood` "a card linked, imported or made while Linear was read stays, though the list lacks its issue" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `edited_cards_are_not_overwritten` | `linear/sync_tests.blood` "what the user edited wins, what only Linear changed comes in, and both agree after one sync" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `both_sides_edits_to_different_fields_are_kept` | `linear/sync_tests.blood` "what the user edited wins, what only Linear changed comes in, and both agree after one sync" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `without_a_snapshot_the_card_wins` | `linear/sync_tests.blood` "without an earlier agreement the card wins, and a title that was kept apart stays" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_moved_and_a_deleted_card_are_pushed` | `linear/sync_tests.blood` "a moved and a deleted card are sent, and a closed one is gone on both sides" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_kept_title_is_neither_pushed_nor_overwritten` | `linear/sync_tests.blood` "without an earlier agreement the card wins, and a title that was kept apart stays" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `parent_labels_and_assignee_follow_linear_even_with_edits` | `linear/sync_tests.blood` "labels, parent, assignee and address follow Linear, also for a card with edits" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_pinned_card_ignores_linears_status` | `linear/sync_tests.blood` "a pinned card stays, notes where Linear has it, and only the user's own move is sent" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `turning_auto_move_back_on_follows_linear` | `linear/sync_tests.blood` "a pinned card stays, notes where Linear has it, and only the user's own move is sent" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `the_users_own_move_of_a_pinned_card_goes_to_linear` | `linear/sync_tests.blood` "a pinned card stays, notes where Linear has it, and only the user's own move is sent" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `local_only_cards_are_left_alone_until_they_are_not` | `linear/sync_tests.blood` "a local card is left alone until it isn't local, and then becomes one issue" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_refused_change_is_undone_and_reported` | `linear/sync_tests.blood` "what Linear refuses is undone, and the user is told" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_change_that_couldnt_be_sent_is_kept_for_the_next_pass` | `linear/sync_tests.blood` "a change that didn't get there, or nobody knows, is kept for the next sync" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `an_edit_made_during_the_pass_is_kept_for_the_next` | `linear/sync_tests.blood` "an edit made while a sync is under way is kept, and goes with the next one" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `an_edit_to_an_issue_that_left_the_board_is_not_lost` | `linear/sync_tests.blood` "an edit to an issue that left the board isn't lost, and a card at work stays" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_card_moved_here_brings_its_issue` | `linear/sync_tests.blood` "a card moved here brings its issue along with all it says, or goes back" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_card_linear_wont_move_goes_back` | `linear/sync_tests.blood` "a card moved here brings its issue along with all it says, or goes back" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_card_and_its_issue_go_into_a_missions_milestone_together` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `an_unreported_milestone_does_not_clear_the_mission` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `a_milestone_linear_refuses_is_reported_without_undoing_the_card` | `linear/sync_tests.blood` "a refused milestone is told without undoing the card, and a cancelled mission takes no card back" |
| `clawban-integrations/src/linear/sync/sync_tests.rs` `roles_map_to_the_matching_linear_state` | `data/threads_tests.blood` "a move on a board of the user's own finds the issue's state by the column's name, else by its role" |
| `clawban-integrations/src/linear/sync/property_tests.rs` `a_second_plan_is_empty` | `linear/any_tests.blood` "any mix of edits on both sides settles in one sync, and none of the user's is lost without a word" |
| `clawban-integrations/src/linear/sync/property_tests.rs` `no_edit_is_dropped_without_a_word` | `linear/any_tests.blood` "any mix of edits on both sides settles in one sync, and none of the user's is lost without a word" |
| `clawban-integrations/src/linear/sync/property_tests.rs` `a_refused_edit_is_undone_and_reported` | `linear/any_tests.blood` "whatever Linear refuses is told by the card's name" |

### Going back to the Rust app

A note `new:<card>:<when>:<id>` stands in `linearSync` under a key that is no issue's id. The Rust app isn't harmed by it, by its
code: a `LinearIssueId` is any text and the note has all of an `AgreedIssue`, so the file is read whole; `plan` goes through the
cards and Linear's issues and only looks entries up by an issue's id, so nothing is archived or removed for it; `Applier::agree`
keeps only the entries of linked issues, so the first pass drops it. The card has no issue yet and gets one, as it always did there.

### Known gap

When the answer to a new issue got lost with a sign-in, whose server takes no id of ours, and somebody renames that very issue in
Linear before the next pass, it isn't recognized as the card's: it gets a card of its own, and the first card a second issue.

## Asking Linear

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/linear/tests.rs` `an_api_key_goes_bare_to_graphql` | `linear/gql_tests.blood` "the key goes bare, only in its header; without one nothing is asked" |
| `clawban-integrations/src/linear/tests.rs` `a_rejected_api_key_is_not_retried` | `linear/gql_tests.blood` "what goes wrong is told apart, and only Linear's own no is a refusal" |
| `clawban-integrations/src/linear/tests.rs` `a_sign_in_wins_over_an_api_key` | `linear/sign_in_tests.blood` "a sign-in goes before a key, as bearer; one that can't be read isn't one" |
| `clawban-integrations/src/linear/tests.rs` `errors_are_told_apart` | `linear/gql_tests.blood` "what goes wrong is told apart, and only Linear's own no is a refusal" |
| `clawban-integrations/src/linear/tests.rs` `issues_are_read_page_by_page` | `linear/gql_tests.blood` "issues are read page by page, all of them or none" |
| `clawban-integrations/src/linear/tests.rs` `a_list_cut_short_says_so` | `linear/gql_tests.blood` "issues are read page by page, all of them or none". Up to 6,000 are read, and more fail with a text that says what to do |
| `clawban-integrations/src/linear/tests.rs` `one_issue_comes_with_its_comments_when_asked` | `linear/gql_tests.blood` "one issue, a search, and what is due". They always come along; each is cut at 20,000 bytes and says so |
| `clawban-integrations/src/linear/tests.rs` `states_come_in_linears_order` | `linear/gql_tests.blood` "states come in Linear's order, and projects and milestones with what they say" |
| `clawban-integrations/src/linear/tests.rs` `a_mutation_that_did_not_work_is_a_refusal` | `linear/gql_tests.blood` "a change says only what changes, and empty takes a thing away" |
| `clawban-integrations/src/linear/tests.rs` `update_set_sends_milestone_id` | `linear/gql_tests.blood` "a change says only what changes, and empty takes a thing away" |
| `clawban-integrations/src/linear/tests.rs` `update_clear_sends_null` | `linear/gql_tests.blood` "a change says only what changes, and empty takes a thing away" |
| `clawban-integrations/src/linear/tests.rs` `update_keep_omits_key` | `linear/gql_tests.blood` "a change says only what changes, and empty takes a thing away" |
| `clawban-integrations/src/linear/tests.rs` `create_issue_milestone` | `linear/gql_tests.blood` "a change says only what changes, and empty takes a thing away" |
| `clawban-integrations/src/linear/tests.rs` `list_milestones_decodes` | `linear/gql_tests.blood` "states come in Linear's order, and projects and milestones with what they say" |
| `clawban-integrations/src/linear/tests.rs` `create_and_update_milestone` | `linear/gql_tests.blood` "a change says only what changes, and empty takes a thing away" |
| `clawban-integrations/src/linear/tests.rs` `issues_query_decodes_project_milestone` | `linear/gql_tests.blood` "issues are read page by page, all of them or none" |
| `clawban-integrations/src/linear/tests.rs` `no_secret_is_ever_printed` | `linear/sign_in_tests.blood` "a server that won't register Clawban or trade the code says why, and nothing secret with it", `linear/gql_tests.blood` "a server that repeats all it hears gets no key into what goes wrong" |
| `clawban-integrations/src/linear/mcp_tests.rs` `a_sign_in_goes_to_the_mcp_server_as_bearer` | `linear/sign_in_tests.blood` "a sign-in goes before a key, as bearer; one that can't be read isn't one" |
| `clawban-integrations/src/linear/mcp_tests.rs` `a_rejected_token_is_refreshed_once_and_retried` | `linear/sign_in_tests.blood` "an old token is refreshed first and saved, and one that is turned down once", `linear/sign_in_tests.blood` "a refused refresh asks to sign in again, and a broken server doesn't" |
| `clawban-integrations/src/linear/mcp_tests.rs` `states_follow_linears_type_order` | `linear/mcp_tests.blood` "by the tools: states go by their type, and projects are the running ones with a team the user sees" |
| `clawban-integrations/src/linear/mcp_tests.rs` `issues_are_mapped_and_limited_to_the_team` | `linear/mcp_tests.blood` "by the tools: a board's issues are the team's own, all of them or a failure" |
| `clawban-integrations/src/linear/mcp_tests.rs` `a_reply_that_cant_be_read_is_never_an_empty_board` | `linear/mcp_tests.blood` "by the tools: a board's issues are the team's own, all of them or a failure" |
| `clawban-integrations/src/linear/mcp_tests.rs` `my_projects_are_active_ones_with_a_known_team` | `linear/mcp_tests.blood` "by the tools: states go by their type, and projects are the running ones with a team the user sees" |
| `clawban-integrations/src/linear/mcp_tests.rs` `tool_errors_come_back_as_linear_errors` | `linear/mcp_tests.blood` "by the tools: what goes wrong is told apart, and nothing is sent twice", `linear/mcp_tests.blood` "by the tools: one issue with its comments, a search, and what is due" |
| `clawban-integrations/src/linear/mcp_tests.rs` `reads_plain_json_and_event_stream_replies` | `linear/mcp_tests.blood` "by the tools: what goes wrong is told apart, and nothing is sent twice" |
| `clawban-integrations/src/linear/mcp_tests.rs` `due_issues_are_filtered_by_day` | `linear/mcp_tests.blood` "by the tools: one issue with its comments, a search, and what is due" |
| `clawban-integrations/src/linear/mcp_tests.rs` `deleting_moves_the_issue_to_canceled` | `linear/mcp_tests.blood` "by the tools: a change says only what changes, and is read back when the answer leaves something out" |
| `clawban-integrations/src/linear/mcp_tests.rs` `a_save_that_leaves_something_out_is_read_back` | `linear/mcp_tests.blood` "by the tools: a change says only what changes, and is read back when the answer leaves something out" |
| `clawban-integrations/src/linear/mcp_tests.rs` `a_new_project_named_only_by_its_slug_is_looked_up` | `linear/mcp_tests.blood` "by the tools: milestones and new projects, bare or wrapped, and looked up when the answer says too little" |
| `clawban-integrations/src/linear/mcp_tests.rs` `parses_bare_list_and_object` | `linear/mcp_tests.blood` "by the tools: milestones and new projects, bare or wrapped, and looked up when the answer says too little" |
| `clawban-integrations/src/linear/mcp_tests.rs` `parses_single_milestone_wrapped` | `linear/mcp_tests.blood` "by the tools: milestones and new projects, bare or wrapped, and looked up when the answer says too little" |
| `clawban-integrations/src/linear/mcp_tests.rs` `issue_milestone_is_unreported_without_a_uuid` | `linear/mcp_tests.blood` "by the tools: who has an issue and its milestone are read in every way they come" |
| `clawban-integrations/src/linear/mcp_tests.rs` `milestone_arguments` | `linear/mcp_tests.blood` "by the tools: a change says only what changes, and is read back when the answer leaves something out" |
| `clawban-integrations/src/linear/mcp_tests.rs` `an_assignee_is_a_name_or_an_object` | `linear/mcp_tests.blood` "by the tools: who has an issue and its milestone are read in every way they come" |
| `clawban-integrations/src/linear/dates.rs` `a_day_is_the_users_in_any_zone` | `linear/sync_tests.blood` "a day is the one on this Mac, and taking it away is sent too" |
| `clawban-integrations/src/linear/dates.rs` `noon_uses_the_offset_of_that_noon` | `linear/sync_tests.blood` "a due day stays that day when the clocks change before it": `data.Seen` has one offset, that of now, for both ways, so noon is an hour off then and still the same day |
| `clawban-integrations/src/linear/dates.rs` `only_real_days_are_read` | `linear/gql_tests.blood` "issues are read page by page, all of them or none" |

## The sign-in

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/linear/oauth_tests.rs` `signing_in_trades_the_browsers_code_for_tokens` | `linear/sign_in_tests.blood` "signing in trades the browser's code for tokens, and only the one who opened the page can bring it" |
| `clawban-integrations/src/linear/oauth_tests.rs` `a_server_that_wont_register_clawban_says_why` | `linear/sign_in_tests.blood` "a server that won't register Clawban or trade the code says why, and nothing secret with it" |
| `clawban-integrations/src/linear/oauth_tests.rs` `an_expired_token_is_refreshed_and_saved` | `linear/sign_in_tests.blood` "an old token is refreshed first and saved, and one that is turned down once" |
| `clawban-integrations/src/linear/oauth_tests.rs` `a_token_rejected_twice_at_once_is_refreshed_once` | `linear/sign_in_tests.blood` "many who ask at once share one refresh" |
| `clawban-integrations/src/linear/oauth_tests.rs` `a_refused_refresh_asks_to_sign_in_again_but_a_broken_server_does_not` | `linear/sign_in_tests.blood` "a refused refresh asks to sign in again, and a broken server doesn't" |
| `clawban-integrations/src/linear/oauth_tests.rs` `tokens_round_trip_as_json` | `linear/sign_in_tests.blood` "a sign-in goes before a key, as bearer; one that can't be read isn't one", `linear/sign_in_tests.blood` "an old token is refreshed first and saved, and one that is turned down once" |
| `clawban-integrations/src/linear/loopback_tests.rs` `it_reads_the_redirect_on_a_port_of_this_machine_only` | `linear/sign_in_tests.blood` "only a request with the right check value ends the wait, and the page repeats nothing of it" |
| `clawban-integrations/src/linear/loopback_tests.rs` `a_wrong_state_is_rejected` | `linear/sign_in_tests.blood` "only a request with the right check value ends the wait, and the page repeats nothing of it" |
| `clawban-integrations/src/linear/loopback_tests.rs` `a_second_request_is_refused` | `linear/sign_in_tests.blood` "only a request with the right check value ends the wait, and the page repeats nothing of it" |
| `clawban-integrations/src/linear/loopback_tests.rs` `a_redirect_after_the_timeout_is_refused` | `linear/sign_in_tests.blood` "a slow, silent or endless request holds up nobody, and the wait has an end" |
| `clawban-integrations/src/linear/loopback_tests.rs` `a_connection_that_says_nothing_is_not_the_request` | `linear/sign_in_tests.blood` "a slow, silent or endless request holds up nobody, and the wait has an end" |
| `clawban-integrations/src/linear/loopback_tests.rs` `the_users_no_is_passed_on` | `linear/sign_in_tests.blood` "only a request with the right check value ends the wait, and the page repeats nothing of it" |

### What it does on purpose

- A request without the right check value gets a short no and the wait goes on, so no page in the browser can break off a sign-in. A
  connection has ten seconds for its request.
- A dry run doesn't renew a sign-in whose token has run out, since a refresh token works once. It says `DryRun` and that the sign-in
  has run out.
- A refresh doesn't write back a sign-in that was taken away while it ran.
- By the tools, a list with a row that can't be read is a failure, as by the key. A list may have 6,000 issues either way.
- When Linear saved a change but can't be asked what became of it, that counts as "nobody knows" and never as "not sent", so that no
  issue is made twice.
- A list or an answer that comes after the board was unlinked, or linked to something else, changes nothing.
- An empty list of milestones by the tools is a failure of its own (`NotFound`), as it may be a reply that wasn't understood.

### Missions' milestones

A plan waits in `Approve`, and while an amendment is pending. Each point has its cases in a table:

- A milestone is made and written only in `Build`, `Checks` and `Done`. In `Planning` one that is there already is only read, so a goal
  changed in Linear while a plan waited is seen as soon as the plan is sent back or approved.
- Each read compares Linear's name and description with the mission's `pushed_name` and `pushed_goal`, never with something the sync
  remembers itself. Changed only in Linear: `MilestoneSaved` with Linear's words, and nothing is written there. Changed only in the
  mission: it is written. Goals that differ only in spaces and line ends count as the same.
- While a plan waits nothing is taken over or written, neither goal nor title, since the user is reading it, and `pushed_goal` stays.
- A goal changed on both sides: none of the two is written and `pushed_goal` stays. `Synced.trouble` names the mission and says that
  its goal was changed in both places, in the same words at each pass, so the board says it once. It is gone when the two are the same
  again, but for spaces and line ends, and comes anew for another mission or the same one later. The cases are in
  `monitor/milestones_tests.blood`.
- A name changed on both sides: the mission's title wins.
- `MilestoneGone` names the project that was read. It changes nothing when the board is linked to another one or to none by now, or the
  mission has another milestone: `missions/seats_tests.blood`.
- `MilestoneSaved` changes nothing when the board is linked to another project or to none by now, or the mission's sync is off. While a
  plan or an amendment waits only a milestone the mission doesn't have yet is noted, so that it gets no second one, and its title and
  goal stay: `missions/seats_tests.blood`.
- A milestone just like the mission that no mission has is taken instead of a second one: it was made by an earlier try whose answer
  got lost.
- One that isn't in the list counts as deleted only when the list was read to its end, page by page, by the key as by the tools.

### Which missions, and their cards

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/mission/tests/linear.rs` `off_by_default` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync", `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `no_project_or_no_linear_syncs_nothing` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync" |
| `clawban-domain/src/mission/tests/linear.rs` `only_missions_from_build_on_sync` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync", `monitor/milestones_tests.blood` "while a plan waits nothing is written or taken over, and a goal changed in Linear meanwhile isn't forgotten" |
| `clawban-domain/src/mission/tests/linear.rs` `a_local_rename_is_pushed` | `monitor/milestones_tests.blood` "a goal or title goes to the side that didn't change it, and nothing is written over a goal changed in Linear" |
| `clawban-domain/src/mission/tests/linear.rs` `a_remote_rename_is_pulled` | `monitor/milestones_tests.blood` "a goal or title goes to the side that didn't change it, and nothing is written over a goal changed in Linear" |
| `clawban-domain/src/mission/tests/linear.rs` `when_both_changed_the_mission_wins_field_by_field` | `monitor/milestones_tests.blood` "a goal or title goes to the side that didn't change it, and nothing is written over a goal changed in Linear". The mission wins only with its title: a goal changed on both sides is written on neither |
| `clawban-domain/src/mission/tests/linear.rs` `a_milestone_deleted_in_linear_turns_sync_off` | `missions/seats_tests.blood` "a change in Linear is taken over, unless the mission changed too". That a sync says it is in `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync" |
| `clawban-domain/src/mission/tests/linear.rs` `a_card_joining_or_leaving_a_mission_moves_its_issue` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `an_edited_card_that_left_a_synced_mission_clears_the_milestone` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `a_card_follows_its_issue_between_milestones` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `a_move_to_an_unmirrored_milestone_wins_even_when_none_was_known` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `a_mission_that_doesnt_sync_ignores_milestones` | `linear/sync_tests.blood` "a card and its issue go into a mission's milestone together, from either side" |
| `clawban-domain/src/mission/tests/linear.rs` `a_milestone_in_another_project_is_not_the_missions` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync" |
| `clawban-domain/src/mission/tests/linear.rs` `old_missions_decode_with_sync_off` | `monitor/milestones_tests.blood` "a mission gets one milestone, also when an answer got lost, and one that Linear deleted ends the sync" |

## Links and Donzo

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/linear/urls.rs` `identifier_from_issue_url` | `linear/links_tests.blood` "an issue is known by its address, and Linear's app opens what it can show" |
| `clawban-integrations/src/linear/urls.rs` `app_url_mapping` | `linear/links_tests.blood` "an issue is known by its address, and Linear's app opens what it can show" |
| `clawban-integrations/src/linear/urls.rs` `donzo_target_opens_the_task` | `linear/links_tests.blood` "a link opens in the apps that the settings name, the best one first" |
| `clawban-integrations/src/linear/urls.rs` `linear_app_target_and_fallbacks` | `linear/links_tests.blood` "a link opens in the apps that the settings name, the best one first" |
| `clawban-integrations/src/linear/urls.rs` `default_target_prefers_installed_app` | `linear/links_tests.blood` "a link opens in the apps that the settings name, the best one first" |
| `clawban-integrations/src/linear/donzo.rs` `a_ticket_is_looked_up_in_donzos_database` | `linear/links_tests.blood` "Donzo's task is looked up without changing anything, and no answer is none". Donzo's database is read with macOS's `sqlite3 -readonly`; a missing file or a table it doesn't know ends that with an error, as a locked one does |
| `clawban-integrations/src/linear/donzo.rs` `a_database_donzo_is_writing_to_has_no_answer` | `linear/links_tests.blood` "Donzo's task is looked up without changing anything, and no answer is none" |
| `clawban-integrations/src/linear/status.rs` `linear` | `screens/settings/pages_tests.blood` "how a service stands is said, and a file of keys that can't be read can only be tried again" |

## When it syncs

The tests of `clawban-engine/src/sync` are in `monitor.md`.

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/linear/sync/schedule.rs` `it_runs_at_once_then_a_minute_after_each_pass` | `monitor/linear_tests.blood` "a board syncs at once, then a minute after each pass, and soon after an edit" |
| `clawban-integrations/src/linear/sync/schedule.rs` `a_burst_of_edits_is_sent_together` | `monitor/linear_tests.blood` "a board syncs at once, then a minute after each pass, and soon after an edit" |
| `clawban-integrations/src/linear/sync/schedule.rs` `an_edit_during_a_pass_needs_another` | `monitor/linear_tests.blood` "an edit during a pass, or the user's word, means another one after it and never one beside it" |
| `clawban-integrations/src/linear/sync/schedule.rs` `it_leaves_linear_alone_for_as_long_as_it_asked` | `monitor/linear_tests.blood` "a pass that fails is over, says why, and the next one runs when Linear lets it" |
