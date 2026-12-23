# Rex

Taking secrets out of texts (`redact.rs`) is in `keys.md`.

## How agents are doing

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/telemetry/tests.rs` `a_state_file_is_read_until_the_program_ends` | `rex/states_tests.blood` "the state file the Rust app's hook writes is read", `rex/states_tests.blood` "odd fields cost no more than themselves, and a secret in a message is masked", `rex/look_tests.blood` "a program that ended is never running, and keeps the time of its end after its pane has closed" |
| `clawban-integrations/src/rex/telemetry/tests.rs` `files_that_could_be_somebody_elses_say_nothing` | `rex/states_tests.blood` "a file that could be somebody else's says nothing"; a folder in its place for the pipe, which `files` refuses the same way. Rust refuses a linked `rex-state`, too: here a folder that is a link is the user's choice, as for the whole data folder |
| `clawban-integrations/src/rex/telemetry/tests.rs` `a_coordinators_run_ends_with_its_turn_or_its_program` | `rex/look_tests.blood` "an agent is doing what its hook said last, as long as its program runs", `rex/look_tests.blood` "a program that ended is never running, and keeps the time of its end after its pane has closed": coordinators are looked at like all others |
| `clawban-integrations/src/rex/telemetry/tests.rs` `state_files_go_with_their_agent_or_after_a_week` | `rex/states_tests.blood` "a state file goes with its agent, or after a week" |
| `clawban-integrations/src/rex/telemetry/tests.rs` `listening_goes_on_after_the_stream_ends` | `rex/listen_tests.blood` "listening goes on after the stream ends, and an end is known at once" |

## Rex's program

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/client/tests.rs` `every_way_a_program_ends_is_read` | `rex/look_tests.blood` "a program that ended is never running, and keeps the time of its end after its pane has closed", and "null" in `rex/look_tests.blood` "an agent is doing what its hook said last, as long as its program runs" |
| `clawban-integrations/src/rex/client/tests.rs` `a_missing_rex_and_a_missing_session_are_told_apart` | `rex/look_tests.blood` "a pane that is gone is told from a Rex that doesn't answer" |
| `clawban-integrations/src/rex/client/tests.rs` `a_new_window_has_a_full_path_and_no_shell` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/client/tests.rs` `focus_names_the_block_by_position_and_says_when_remote_control_is_off` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/client/tests.rs` `a_message_goes_in_clean_on_stdin` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/client/tests.rs` `a_shell_or_a_waiting_agent_gets_no_message` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/client/tests.rs` `programs_are_told_apart` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/client/tests.rs` `labels_cannot_be_options` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/client/tests.rs` `a_new_pane_is_found_in_every_shape` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/client/tests.rs` `a_real_rex_opens_reads_and_closes_panes` | not covered: no test of ours talks to a real Rex, which would be the user's |

## The words Rex and its hook use

| Rust test | Blood |
| --- | --- |
| `clawban-rex-protocol/src/event.rs` `a_wrapped_event_is_unwrapped` | `rex/events_tests.blood` "every shape of an event is read, and nothing else is one" |
| `clawban-rex-protocol/src/event.rs` `a_flat_event_is_read_as_well` | `rex/events_tests.blood` "every shape of an event is read, and nothing else is one" |
| `clawban-rex-protocol/src/event.rs` `an_oversized_line_is_dropped` | `rex/events_tests.blood` "every shape of an event is read, and nothing else is one" |
| `clawban-rex-protocol/src/id.rs` `only_the_exact_forms_pass` | `rex/ids_tests.blood` "only the exact forms of ids pass" |
| `clawban-rex-protocol/src/state.rs` `a_record_is_sorted_compact_json` | later: step 7: `rex.hook` writes it; what it wrote in Rust is what `rex` reads in `rex/states_tests.blood` |
| `clawban-rex-protocol/src/state.rs` `long_text_is_cut` | later: step 7: `rex.hook` writes it |
| `clawban-rex-protocol/src/state.rs` `what_the_hook_writes_the_app_reads` | `rex/states_tests.blood` "the state file the Rust app's hook writes is read", `rex/states_tests.blood` "odd fields cost no more than themselves, and a secret in a message is masked" |
| `clawban-rex-protocol/src/state.rs` `times_are_utc` | later: step 7: `rex.hook` writes them |
| `clawban-rex-protocol/src/state.rs` `a_file_name_keeps_sibling_blocks_apart` | `rex/states_tests.blood` "the state file the Rust app's hook writes is read" |
| `clawban-rex-protocol/src/payload/tests.rs` `the_first_filled_key_wins_and_other_types_are_skipped` | later: step 7: `rex.hook` reads what the command lines send |
| `clawban-rex-protocol/src/payload/tests.rs` `anything_but_an_object_is_an_empty_payload` | later: step 7: `rex.hook` reads what the command lines send |
| `clawban-rex-protocol/src/payload/tests.rs` `each_cli_event_has_its_state` | later: step 7: `rex.hook` reads what the command lines send |
| `clawban-rex-protocol/src/payload/tests.rs` `only_notifications_that_ask_something_wait` | later: step 7: `rex.hook` reads what the command lines send |
| `clawban-rex-protocol/src/payload/tests.rs` `only_the_first_invocation_of_a_turn_starts_it` | later: step 7: `rex.hook` reads what the command lines send |
| `clawban-rex-protocol/src/text.rs` `what_a_reader_sees_as_one_character_counts_once` | later: step 7: `rex.hook` cuts what it writes |

## Panes

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_status_is_what_is_known_for_certain` | `rex/look_tests.blood` "an agent is doing what its hook said last, as long as its program runs", `rex/look_tests.blood` "a pane that is gone is told from a Rex that doesn't answer", `rex/look_tests.blood` "a program that ended is never running, and keeps the time of its end after its pane has closed" |
| `clawban-integrations/src/rex/runtime/tests.rs` `an_agent_starts_works_and_is_settled` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_pane_is_closed_and_gone_before_its_worktree_is_removed` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/runtime/tests.rs` `work_in_the_worktree_keeps_the_pane_and_the_token` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_failed_start_takes_its_worktree_away` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_missing_cli_is_found_out_before_anything_is_made` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_card_agent_without_a_card_is_refused_before_anything_is_made` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/runtime/tests.rs` `coordinators_have_their_own_role_and_are_let_go_together` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/runtime/labels.rs` `labels_are_one_plain_line` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/runtime/labels.rs` `a_session_is_named_after_its_board` | later: step 6: `rex`: starting, telling and letting go of a pane |
| `clawban-integrations/src/rex/import/tests.rs` `panes_are_found_by_what_the_user_sees` | later: step 6: `rex`: the list of panes to put on a board |
| `clawban-integrations/src/rex/import/tests.rs` `a_title_says_something` | later: step 6: `rex`: the list of panes to put on a board |
| `clawban-integrations/src/rex/import/tests.rs` `a_pane_is_on_one_board_only` | later: step 6: `rex`: the list of panes to put on a board |
| `clawban-integrations/src/rex/import/tests.rs` `all_panes_are_listed_in_order_without_starting_rex` | later: step 6: `rex`: the list of panes to put on a board |
| `clawban-integrations/src/rex/models.rs` `each_cli_has_its_own_command` | later: step 6: `rex`: the command an agent is started with |
| `clawban-integrations/src/rex/models.rs` `a_long_prompt_goes_in_a_private_file` | later: step 6: `rex`: the command an agent is started with |
| `clawban-integrations/src/rex/models.rs` `nothing_that_switches_off_approvals_is_passed_on` | later: step 6: `rex`: the command an agent is started with |
| `clawban-integrations/src/rex/models.rs` `a_model_is_a_name_and_nothing_else` | later: step 6: `rex`: the command an agent is started with |
| `clawban-integrations/src/rex/audit.rs` `each_entry_is_a_line_and_a_full_log_moves_aside` | later: step 6: `rex`: the audit log, over `files.Folder.append` |
| `clawban-integrations/src/rex/audit.rs` `what_a_caller_can_put_in_an_entry_is_cut` | later: step 6: `rex`: the audit log, over `files.Folder.append` |
| `clawban-integrations/src/rex/audit.rs` `a_caller_is_named_as_far_as_it_is_known` | later: step 6: `rex`: the audit log, over `files.Folder.append` |
| `clawban-integrations/src/rex/audit.rs` `the_log_is_in_the_data_folder_and_never_in_one_of_the_shipped_app` | later: step 6: `rex`: the audit log, over `files.Folder.append` |

## Transcripts

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/transcript/tests.rs` `only_transcripts_of_the_same_workspace_are_opened` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_transcript_is_read_as_it_grows` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_line_that_is_too_long_is_left_out` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `tools_and_thoughts_are_items_too` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `the_text_of_a_pane_is_asked_for_every_two_seconds` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `an_unchanged_transcript_is_not_read_again` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_transcript_written_anew_replaces_the_old_one` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_long_addition_is_read_to_its_end` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_pane_is_replaced_only_when_its_text_changed` | later: step 6: `rex`: transcripts and what is on a pane's screen |
| `clawban-integrations/src/rex/transcript/tests.rs` `polling_200_unchanged_transcripts` | later: step 6: `rex`: transcripts and what is on a pane's screen |

## The hook in the command lines' settings

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/hooks/tests.rs` `installing_adds_lines_and_uninstalling_restores_every_byte` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `claude_keeps_other_hooks_and_the_files_are_private` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `the_command_always_says_where_to_write` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `the_shipped_apps_entries_stay_byte_for_byte_and_are_not_ours` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `only_the_very_program_is_ours` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_new_state_folder_changes_only_the_command` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `hooks_the_swift_app_installed_are_outdated_until_installed_again` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `an_entry_without_a_state_folder_is_outdated_until_installed_again` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `an_entry_with_another_state_folder_or_cli_is_outdated_until_installed_again` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_hook_missing_from_an_event_is_outdated` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `copies_of_the_hook_are_reduced_to_one` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `antigravity_groups_of_other_copies_are_left_alone` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `codex_hooks_count_once_the_user_trusts_them` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `removing_codex_hooks_takes_their_trust_and_leaves_the_rest` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/tests.rs` `links_and_broken_files_are_refused_and_left_alone` | later: step 6: `work`: `outside.Others` for real |
| `clawban-integrations/src/rex/hooks/tests.rs` `hooks_accept_a_link_above_a_files_folder_but_not_a_linked_folder` | later: step 6: `work`: `outside.Others` for real |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_folder_that_is_missing_is_made_for_the_user_alone` | later: step 6: `work`: `outside.Others` for real |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_file_that_changed_since_the_plan_is_not_written_over` | later: step 6: `work`: `outside.Others` for real |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_missing_or_empty_file_becomes_a_new_one` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `every_value_has_its_place` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `additions_follow_the_layout_and_removing_them_restores_the_text` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `other_layouts_are_kept_too` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `removing_takes_one_comma_along` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `anything_doubtful_is_refused` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `whatever_is_added_can_be_taken_out_again` | later: step 6: `rex`: the hook in the command lines' settings, over `outside.Others` |
| `clawban-integrations/src/rex/private_files.rs` `the_file_is_synced_before_the_rename_and_its_folder_after` | later: step 6: `work`: `outside.Others` for real |
| `clawban-integrations/src/rex/private_files.rs` `a_file_that_cannot_be_synced_leaves_the_old_one_and_nothing_else` | later: step 6: `work`: `outside.Others` for real |
| `clawban-integrations/src/rex/private_files.rs` `a_folder_that_cannot_be_synced_is_no_failed_save` | later: step 6: `work`: `outside.Others` for real |
