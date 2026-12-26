# Rex

Taking secrets out of texts (`redact.rs`) is in `keys.md`.

## How agents are doing

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/telemetry/tests.rs` `a_state_file_is_read_until_the_program_ends` | `rex/states_tests.blood` "the state file the older app's hook writes is read", `rex/states_tests.blood` "odd fields cost no more than themselves, and a secret in a message is masked", `rex/look_tests.blood` "a program that ended is never running, and keeps the time of its end after its pane has closed" |
| `clawban-integrations/src/rex/telemetry/tests.rs` `files_that_could_be_somebody_elses_say_nothing` | `rex/states_tests.blood` "a file that could be somebody else's says nothing", `rex/states_tests.blood` "a link in place of the folder is neither read nor cleared"; a folder in the file's place for the pipe, which `files` refuses the same way |
| `clawban-integrations/src/rex/telemetry/tests.rs` `a_coordinators_run_ends_with_its_turn_or_its_program` | `rex/look_tests.blood` "an agent is doing what its hook said last, as long as its program runs", `rex/look_tests.blood` "a program that ended is never running, and keeps the time of its end after its pane has closed", `rex/filled_tests.blood` "a run goes on until its turn or its program ends, and what the user typed is never known" |
| `clawban-integrations/src/rex/telemetry/tests.rs` `state_files_go_with_their_agent_or_after_a_week` | `rex/states_tests.blood` "a state file goes with its agent, or after a week, and so does a prompt" |
| `clawban-integrations/src/rex/telemetry/tests.rs` `listening_goes_on_after_the_stream_ends` | `rex/listen_tests.blood` "listening goes on after the stream ends, and an end is known at once" |

## Rex's program

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/client/tests.rs` `every_way_a_program_ends_is_read` | `rex/look_tests.blood` "a program that ended is never running, and keeps the time of its end after its pane has closed", and "null" in `rex/look_tests.blood` "an agent is doing what its hook said last, as long as its program runs" |
| `clawban-integrations/src/rex/client/tests.rs` `a_missing_rex_and_a_missing_session_are_told_apart` | `rex/look_tests.blood` "a pane that is gone is told from a Rex that doesn't answer" |
| `clawban-integrations/src/rex/client/tests.rs` `a_new_window_has_a_full_path_and_no_shell` | `rex/agents_tests.blood` "an agent starts in its board's session, with a full path and no shell" |
| `clawban-integrations/src/rex/client/tests.rs` `focus_names_the_block_by_position_and_says_when_remote_control_is_off` | `rex/agents_tests.blood` "showing a pane names it by position, and says when Rex doesn't let Clawban switch" |
| `clawban-integrations/src/rex/client/tests.rs` `a_message_goes_in_clean_on_stdin` | `rex/agents_tests.blood` "a message goes in clean on the input, once, and only to the command line it is for" |
| `clawban-integrations/src/rex/client/tests.rs` `a_shell_or_a_waiting_agent_gets_no_message` | `rex/agents_tests.blood` "a message goes in clean on the input, once, and only to the command line it is for", `rex/agents_tests.blood` "only the user's own words reach an agent that waits" |
| `clawban-integrations/src/rex/client/tests.rs` `programs_are_told_apart` | `rex/launch_tests.blood` "programs are told apart, and one that ended is none" |
| `clawban-integrations/src/rex/client/tests.rs` `labels_cannot_be_options` | `rex/launch_tests.blood` "labels are one plain line that is no option, and a session is named after its board" |
| `clawban-integrations/src/rex/client/tests.rs` `a_new_pane_is_found_in_every_shape` | `rex/launch_tests.blood` "a new pane is found in every shape, and only with ids that are some" |
| `clawban-integrations/src/rex/client/tests.rs` `a_real_rex_opens_reads_and_closes_panes` | not covered: no test of ours talks to a real Rex, which would be the user's |
| `clawban-integrations/src/rex/client/tests.rs` `a_program_in_front_counts_and_not_what_the_pane_was_opened_with` | `rex/launch_tests.blood` "programs are told apart, and one that ended is none" |
| `clawban-integrations/src/rex/client/tests.rs` `a_session_is_only_known_when_all_of_it_can_be_read` | `rex/agents_tests.blood` "a pane is closed only when it is alone, and is gone when that comes back", "all panes are listed in order, without starting Rex" |

## The words Rex and its hook use

| Rust test | Blood |
| --- | --- |
| `clawban-rex-protocol/src/event.rs` `a_wrapped_event_is_unwrapped` | `rex/events_tests.blood` "every shape of an event is read, and nothing else is one" |
| `clawban-rex-protocol/src/event.rs` `a_flat_event_is_read_as_well` | `rex/events_tests.blood` "every shape of an event is read, and nothing else is one" |
| `clawban-rex-protocol/src/event.rs` `an_oversized_line_is_dropped` | `rex/events_tests.blood` "every shape of an event is read, and nothing else is one" |
| `clawban-rex-protocol/src/id.rs` `only_the_exact_forms_pass` | `base/pane_tests.blood` "only the exact forms of ids pass", `rex/ids_tests.blood` "a session and a window have a form of their own" |
| `clawban-rex-protocol/src/state.rs` `a_record_is_sorted_compact_json` | `rex/hook/event_tests.blood` "the file is one line of JSON with its keys in order, and nothing for what wasn't said" |
| `clawban-rex-protocol/src/state.rs` `long_text_is_cut` | `rex/hook/event_tests.blood` "a long message and a long name are cut, and what a reader sees as one character counts once" |
| `clawban-rex-protocol/src/state.rs` `what_the_hook_writes_the_app_reads` | `rex/states_tests.blood` "the state file the older app's hook writes is read", `rex/states_tests.blood` "odd fields cost no more than themselves, and a secret in a message is masked" |
| `clawban-rex-protocol/src/state.rs` `times_are_utc` | `rex/hook/event_tests.blood` "times are in UTC, to the second" |
| `clawban-rex-protocol/src/state.rs` `a_file_name_keeps_sibling_blocks_apart` | `rex/states_tests.blood` "the state file the older app's hook writes is read" |
| `clawban-rex-protocol/src/payload/tests.rs` `the_first_filled_key_wins_and_other_types_are_skipped` | `rex/hook/event_tests.blood` "the first filled key counts, and a value of another type is none" |
| `clawban-rex-protocol/src/payload/tests.rs` `anything_but_an_object_is_an_empty_payload` | `rex/hook/event_tests.blood` "anything but one JSON object says nothing". Half of an emoji is written as `�` and the event counts; an event with values more than 128 deep in each other says nothing |
| `clawban-rex-protocol/src/payload/tests.rs` `each_cli_event_has_its_state` | `rex/hook/event_tests.blood` "each event of a command line has its state" |
| `clawban-rex-protocol/src/payload/tests.rs` `only_notifications_that_ask_something_wait` | `rex/hook/event_tests.blood` "only notifications that are known to ask nothing don't wait" |
| `clawban-rex-protocol/src/payload/tests.rs` `only_the_first_invocation_of_a_turn_starts_it` | `rex/hook/event_tests.blood` "only the first call of a turn starts it" |
| `clawban-rex-protocol/src/text.rs` `what_a_reader_sees_as_one_character_counts_once` | `rex/hook/event_tests.blood` "a long message and a long name are cut, and what a reader sees as one character counts once" |

## The hook

| Rust test | Blood |
| --- | --- |
| `clawban-rex-hook/src/args.rs` `both_forms_are_read_and_the_rest_ignored` | `rex/hook/told_tests.blood` "both ways of writing an argument are read, and the rest is ignored" |
| `clawban-rex-hook/src/args.rs` `a_tilde_is_the_home_folder` | `rex/hook/told_tests.blood` "a tilde is the home folder" |
| `clawban-rex-hook/src/args.rs` `only_an_absolute_state_folder_counts` | `rex/hook/told_tests.blood` "only a full path to a folder counts", `rex/hook/told_tests.blood` "a tilde is the home folder" |
| `clawban-rex-hook/src/shipped.rs` `a_hook_the_swift_app_installed_still_reports` | `rex/hook/told_tests.blood` "only the installed app's hook has a folder when it isn't told one" |
| `clawban-rex-hook/src/shipped.rs` `only_the_shipped_apps_hook_has_a_folder_of_its_own` | `rex/hook/told_tests.blood` "only the installed app's hook has a folder when it isn't told one" |
| `clawban-rex-hook/src/hook/tests.rs` `outside_a_managed_pane_it_does_nothing` | `rex/hook/hook_tests.blood` "outside a pane of ours it does nothing, and doesn't even read the event" |
| `clawban-rex-hook/src/hook/tests.rs` `a_sibling_pane_does_not_write_over_the_agents_own` | `rex/hook/hook_tests.blood` "a pane beside the agent's has a file of its own, and only the user can read them" |
| `clawban-rex-hook/src/hook/tests.rs` `antigravity_always_gets_an_empty_answer` | `rex/hook/hook_tests.blood` "only Antigravity gets an answer, and always the same" |
| `clawban-rex-hook/src/hook/tests.rs` `it_never_writes_through_a_link` | `rex/hook/hook_tests.blood` "a link in place of the folder or of the file leads to nothing being written there". A link in the file's place is replaced by the file |
| `clawban-rex-hook/src/hook/tests.rs` `it_writes_the_same_bytes_as_the_swift_hook` | `rex/hook/hook_tests.blood` "it writes the same bytes as the hooks before it", on the same 15 events in `rex/hook/samples` |
| `clawban-rex-hook/src/hook/tests.rs` `without_a_state_folder_it_writes_nothing_under_the_home_folder` | `rex/hook/hook_tests.blood` "without a full path to a folder it writes nothing, not in the home folder and not where the agent works" |
| `clawban-rex-hook/src/hook/tests.rs` `a_relative_or_empty_state_folder_writes_nothing_where_the_agent_works` | `rex/hook/hook_tests.blood` "without a full path to a folder it writes nothing, not in the home folder and not where the agent works" |
| `clawban-rex-hook/src/hook/tests.rs` `the_shipped_apps_state_folder_is_left_as_it_was` | `rex/hook/hook_tests.blood` "without a full path to a folder it writes nothing, not in the home folder and not where the agent works" |

## Panes

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_status_is_what_is_known_for_certain` | `rex/look_tests.blood` "an agent is doing what its hook said last, as long as its program runs", `rex/look_tests.blood` "a pane that is gone is told from a Rex that doesn't answer", `rex/look_tests.blood` "a program that ended is never running, and keeps the time of its end after its pane has closed" |
| `clawban-integrations/src/rex/runtime/tests.rs` `an_agent_starts_works_and_is_settled` | `rex/agents_tests.blood` "an agent starts in its board's session, with a full path and no shell", `rex/agents_tests.blood` "a message goes in clean on the input, once, and only to the command line it is for", `rex/agents_tests.blood` "a pane is closed only when it is alone, and is gone when that comes back", `rex/look_tests.blood` "an agent is doing what its hook said last, as long as its program runs"; the worktree and the token are `engine`'s, in the rows below |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_pane_is_closed_and_gone_before_its_worktree_is_removed` | `engine/doing_tests.blood` "a worktree goes after its agent, nothing is closed when it can't go, and it stays when its agent does", `rex/agents_tests.blood` "a pane is closed only when it is alone, and is gone when that comes back". A worktree stays until its program has gone: `engine/doing_tests.blood` "a worktree stays while Rex doesn't run, and goes once the card is settled again", `rex/agents_tests.blood` "a Rex that doesn't run hasn't said that a pane is gone, and is asked again". Without a worktree to remove the card is settled all the same: `engine/doing_tests.blood` "a card without a worktree to remove is settled also while Rex doesn't run" |
| `clawban-integrations/src/rex/runtime/tests.rs` `work_in_the_worktree_keeps_the_pane_and_the_token` | `engine/doing_tests.blood` "a worktree goes after its agent, nothing is closed when it can't go, and it stays when its agent does", `rex/agents_tests.blood` "what Rex can't do is refused" |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_failed_start_takes_its_worktree_away` | `engine/starting_tests.blood` "the worktree of an agent that surely didn't start goes, and stays when it may be running in there", `engine/starting_tests.blood` "a pane whose token can't be made to work is closed before its worktree goes" |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_missing_cli_is_found_out_before_anything_is_made` | `rex/agents_tests.blood` "what can't be started is refused before anything is made" |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_card_agent_without_a_card_is_refused_before_anything_is_made` | not covered: `outside.PaneRole.Card` always has its card |
| `clawban-integrations/src/rex/runtime/tests.rs` `coordinators_have_their_own_role_and_are_let_go_together` | `rex/agents_tests.blood` "an agent starts in its board's session, with a full path and no shell", `rex/agents_tests.blood` "a pane is closed only when it is alone, and is gone when that comes back"; a board without a workspace, and the tokens, are `engine`'s. The log says `interactive` where Rust said `coordinator_interactive`: who it is stands in the line of its start |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_failed_start_leaves_the_worktree_of_a_program_that_may_still_run` | `engine/starting_tests.blood` "the worktree of an agent that surely didn't start goes, and stays when it may be running in there", "a pane whose token can't be made to work is closed before its worktree goes" |
| `clawban-integrations/src/rex/runtime/tests.rs` `a_worktree_stays_until_its_program_has_gone` | `rex/agents_tests.blood` "a pane is closed only when it is alone, and is gone when that comes back", "a Rex that doesn't run hasn't said that a pane is gone, and is asked again"; `engine/doing_tests.blood` "a worktree goes after its agent, nothing is closed when it can't go, and it stays when its agent does", "a worktree stays while Rex doesn't run, and goes once the card is settled again" |
| `clawban-integrations/src/rex/runtime/labels.rs` `labels_are_one_plain_line` | `rex/launch_tests.blood` "labels are one plain line that is no option, and a session is named after its board" |
| `clawban-integrations/src/rex/runtime/labels.rs` `a_session_is_named_after_its_board` | `rex/launch_tests.blood` "labels are one plain line that is no option, and a session is named after its board" |
| `clawban-integrations/src/rex/import/tests.rs` `panes_are_found_by_what_the_user_sees` | `screens/imports/imports_tests.blood` "a pane is put on one board only, and who uses Rex can change between the two apps", "the arrows and Return import a thread hands-off, and one that is on a card is shown" |
| `clawban-integrations/src/rex/import/tests.rs` `a_title_says_something` | `rex/agents_tests.blood` "a title says something, and so do the names around a pane of its command line" |
| `clawban-integrations/src/rex/import/tests.rs` `a_pane_is_on_one_board_only` | `rules/importable_tests.blood` "a thread or a pane is offered when it can be imported, and one that is on a card says on which" |
| `clawban-integrations/src/rex/import/tests.rs` `all_panes_are_listed_in_order_without_starting_rex` | `rex/agents_tests.blood` "all panes are listed in order, without starting Rex" |
| `clawban-integrations/src/rex/models.rs` `each_cli_has_its_own_command` | `rex/launch_tests.blood` "each command line has its own command", `rex/agents_tests.blood` "what can't be started is refused before anything is made" |
| `clawban-integrations/src/rex/models.rs` `a_long_prompt_goes_in_a_private_file` | `rex/agents_tests.blood` "a long prompt goes in a private file, which goes when nothing was started", `rex/states_tests.blood` "a state file goes with its agent, or after a week, and so does a prompt" |
| `clawban-integrations/src/rex/models.rs` `nothing_that_switches_off_approvals_is_passed_on` | `rex/launch_tests.blood` "nothing that switches off approvals is passed on", `rex/launch_tests.blood` "a switch is left out in every spelling", `rex/launch_tests.blood` "what is left out brings no blocked pair together", `rex/launch_tests.blood` "ordinary switches pass unchanged and in order"; more switches are left out |
| `clawban-integrations/src/rex/models.rs` `a_model_is_a_name_and_nothing_else` | `base/ids_tests.blood` "a model is a name and nothing else" |
| `clawban-integrations/src/rex/models.rs` `a_switch_is_left_out_in_every_spelling` | `rex/launch_tests.blood` "a switch is left out in every spelling", "nothing that switches off approvals is passed on" |
| `clawban-integrations/src/rex/models.rs` `ordinary_switches_pass_unchanged_and_in_order` | `rex/launch_tests.blood` "ordinary switches pass unchanged and in order" |
| `clawban-integrations/src/rex/models.rs` `what_is_left_out_brings_no_blocked_pair_together` | `rex/launch_tests.blood` "what is left out brings no blocked pair together" |
| `clawban-integrations/src/rex/audit.rs` `each_entry_is_a_line_and_a_full_log_moves_aside` | `rex/audit_tests.blood` "an entry is one line in the older app's words, without secrets, and a full log moves aside", `rex/audit_tests.blood` "two that write at the same time lose no line"; links and the length of a line are `files`' |
| `clawban-integrations/src/rex/audit.rs` `what_a_caller_can_put_in_an_entry_is_cut` | `rex/audit_tests.blood` "a refusal says who, as far as it is known, and what a caller put into it is cleaned and cut" |
| `clawban-integrations/src/rex/audit.rs` `a_caller_is_named_as_far_as_it_is_known` | `rex/audit_tests.blood` "a refusal says who, as far as it is known, and what a caller put into it is cleaned and cut" |
| `clawban-integrations/src/rex/audit.rs` `the_log_is_in_the_data_folder_and_never_in_one_of_the_shipped_app` | `rex/audit_tests.blood` "an entry is one line in the older app's words, without secrets, and a full log moves aside"; `rex` writes only in the folder `store` opens for logs, which is in our data folder |

## Transcripts

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/transcript/tests.rs` `only_transcripts_of_the_same_workspace_are_opened` | `rex/chat_tests.blood` "only a transcript of the agent's own folder is read"; that a link is refused on a real disk is `work`'s, with `outside.Others.part` |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_transcript_is_read_as_it_grows` | `rex/chat_tests.blood` "a transcript is read as it grows, without secrets, and afresh when it was written anew" |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_line_that_is_too_long_is_left_out` | `rex/chat_tests.blood` "a line that is too long is left out, and of a long transcript the end is read" |
| `clawban-integrations/src/rex/transcript/tests.rs` `tools_and_thoughts_are_items_too` | `rex/chat_tests.blood` "tools and thoughts are entries too, a call has its result, and a long text is cut" |
| `clawban-integrations/src/rex/transcript/tests.rs` `the_text_of_a_pane_is_asked_for_every_two_seconds` | `rex/chat_tests.blood` "the text in a pane is asked for every two seconds, and is only shown". A pane that can't be read says why, where Rust showed its last text |
| `clawban-integrations/src/rex/transcript/tests.rs` `an_unchanged_transcript_is_not_read_again` | `rex/chat_tests.blood` "a transcript is read as it grows, without secrets, and afresh when it was written anew". What was read isn't read again; whether the page is new is for the engine to compare |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_transcript_written_anew_replaces_the_old_one` | `rex/chat_tests.blood` "a transcript is read as it grows, without secrets, and afresh when it was written anew"; that another file in its place has another `Part.file` is `work`'s |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_long_addition_is_read_to_its_end` | `rex/chat_tests.blood` "a line that is too long is left out, and of a long transcript the end is read": one longer than a chunk is read afresh from its end |
| `clawban-integrations/src/rex/transcript/tests.rs` `a_pane_is_replaced_only_when_its_text_changed` | `rex/chat_tests.blood` "the text in a pane is asked for every two seconds, and is only shown" |
| `clawban-integrations/src/rex/transcript/tests.rs` `polling_200_unchanged_transcripts` | not covered: a measurement; speed is measured in step 11 |

## The hook in the command lines' settings

| Rust test | Blood |
| --- | --- |
| `clawban-integrations/src/rex/hooks/tests.rs` `installing_adds_lines_and_uninstalling_restores_every_byte` | `rex/hooks_tests.blood` "putting the hook in adds lines, and taking it out restores every byte" |
| `clawban-integrations/src/rex/hooks/tests.rs` `claude_keeps_other_hooks_and_the_files_are_private` | `work/others_tests.blood` "a file is made, replaced with its mode, and removed, and a link stays a link": a new file, such as the copy, is for the user alone, and one that is there keeps its mode. What stays and what is copied is in `rex/hooks_tests.blood` "putting the hook in adds lines, and taking it out restores every byte" and in `rex/hooks_tests.blood` "copies become one, and somebody else's hook beside ours stays" |
| `clawban-integrations/src/rex/hooks/tests.rs` `the_command_always_says_where_to_write` | `rex/hooks_tests.blood` "the command says where to write, and only the very program is ours" |
| `clawban-integrations/src/rex/hooks/tests.rs` `the_shipped_apps_entries_stay_byte_for_byte_and_are_not_ours` | `rex/hooks_tests.blood` "putting the hook in adds lines, and taking it out restores every byte" |
| `clawban-integrations/src/rex/hooks/tests.rs` `only_the_very_program_is_ours` | `rex/hooks_tests.blood` "the command says where to write, and only the very program is ours" |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_new_state_folder_changes_only_the_command` | `rex/hooks_tests.blood` "a hook that isn't as it should be is outdated until it is put in again" |
| `clawban-integrations/src/rex/hooks/tests.rs` `hooks_the_swift_app_installed_are_outdated_until_installed_again` | `rex/hooks_tests.blood` "a hook that isn't as it should be is outdated until it is put in again" |
| `clawban-integrations/src/rex/hooks/tests.rs` `an_entry_without_a_state_folder_is_outdated_until_installed_again` | `rex/hooks_tests.blood` "a hook that isn't as it should be is outdated until it is put in again" |
| `clawban-integrations/src/rex/hooks/tests.rs` `an_entry_with_another_state_folder_or_cli_is_outdated_until_installed_again` | `rex/hooks_tests.blood` "a hook that isn't as it should be is outdated until it is put in again" |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_hook_missing_from_an_event_is_outdated` | `rex/hooks_tests.blood` "a hook that isn't as it should be is outdated until it is put in again" |
| `clawban-integrations/src/rex/hooks/tests.rs` `copies_of_the_hook_are_reduced_to_one` | `rex/hooks_tests.blood` "copies become one, and somebody else's hook beside ours stays" |
| `clawban-integrations/src/rex/hooks/tests.rs` `antigravity_groups_of_other_copies_are_left_alone` | `rex/hooks_tests.blood` "copies become one, and somebody else's hook beside ours stays" |
| `clawban-integrations/src/rex/hooks/tests.rs` `codex_hooks_count_once_the_user_trusts_them` | `rex/hooks_tests.blood` "Codex's hooks count once the user trusts them, and their notes go with them"; a `config.toml` that isn't TOML counts as no trust, where Rust said it can't be read |
| `clawban-integrations/src/rex/hooks/tests.rs` `removing_codex_hooks_takes_their_trust_and_leaves_the_rest` | `rex/hooks_tests.blood` "Codex's hooks count once the user trusts them, and their notes go with them" |
| `clawban-integrations/src/rex/hooks/tests.rs` `links_and_broken_files_are_refused_and_left_alone` | `work/others_tests.blood` "a file is made, replaced with its mode, and removed, and a link stays a link": a link is followed, and the file it leads to changes; so also in `rex/hooks_tests.blood` "on a real disk, off gives the settings back byte for byte, and what can't be read is never written over". The broken files are in `rex/hooks_tests.blood` "a missing file is made, and a broken or a changed one is left alone" |
| `clawban-integrations/src/rex/hooks/tests.rs` `hooks_accept_a_link_above_a_files_folder_but_not_a_linked_folder` | `work/others_tests.blood` "what is missing of a folder is made for the user alone, below one that is there": a link that leads to a folder is as good as one, here also the settings folder itself. That a hook goes in there is in `rex/hooks_tests.blood` "on a real disk, off gives the settings back byte for byte, and what can't be read is never written over"; that putting one in asks for the folder first is in `rex/hooks_tests.blood` "a missing file is made, and a broken or a changed one is left alone" |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_folder_that_is_missing_is_made_for_the_user_alone` | `work/others_tests.blood` "what is missing of a folder is made for the user alone, below one that is there", `rex/hooks_tests.blood` "a missing file is made, and a broken or a changed one is left alone": that it asks for the folder first |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_file_that_changed_since_the_plan_is_not_written_over` | `work/others_tests.blood` "what somebody else wrote meanwhile is never written over or removed". That `rex` hands it what it read is in `rex/hooks_tests.blood` "a missing file is made, and a broken or a changed one is left alone" |
| `clawban-integrations/src/rex/hooks/tests.rs` `a_missing_or_empty_file_becomes_a_new_one` | `rex/hooks_tests.blood` "a missing file is made, and a broken or a changed one is left alone" |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `every_value_has_its_place` | `json/edit_tests.blood` "every value of a file is found where it is" |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `additions_follow_the_layout_and_removing_them_restores_the_text` | `json/edit_tests.blood` "what is added follows the layout, and taking it out restores the text" |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `other_layouts_are_kept_too` | `json/edit_tests.blood` "what is added follows the layout, and taking it out restores the text"; on one line an added object is `{"k":"v"}`, without the space Rust put after its colon |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `removing_takes_one_comma_along` | `json/edit_tests.blood` "what is added follows the layout, and taking it out restores the text" |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `anything_doubtful_is_refused` | `json/edit_tests.blood` "a file with anything doubtful in it isn't touched" |
| `clawban-integrations/src/rex/hooks/json_edit/tests.rs` `whatever_is_added_can_be_taken_out_again` | `json/edit_tests.blood` "whatever is added can be taken out again, in any layout", made in turn instead of at random |
| `clawban-integrations/src/rex/private_files.rs` `the_file_is_synced_before_the_rename_and_its_folder_after` | `work/others_tests.blood` "a file that can't be saved stays as it was with nothing beside it, and a folder that can't be synced is no failure" |
| `clawban-integrations/src/rex/private_files.rs` `a_file_that_cannot_be_synced_leaves_the_old_one_and_nothing_else` | `work/others_tests.blood` "a file that can't be saved stays as it was with nothing beside it, and a folder that can't be synced is no failure" |
| `clawban-integrations/src/rex/private_files.rs` `a_folder_that_cannot_be_synced_is_no_failed_save` | `work/others_tests.blood` "a file that can't be saved stays as it was with nothing beside it, and a folder that can't be synced is no failure" |
