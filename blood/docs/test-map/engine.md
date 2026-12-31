# The engine

What the engine's own code did in Rust. A row that names another package is filled by that package's card.

## The owner of the boards

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/engine/tests.rs` `several_commands_are_told_as_one` | `engine/owner_tests.blood` "of several at once each is answered for itself, and one that fails halfway leaves nothing" |
| `clawban-engine/src/engine/tests.rs` `when_one_of_several_is_refused_none_is_made` | `engine/owner_tests.blood` "of several at once each is answered for itself, and one that fails halfway leaves nothing" |
| `clawban-engine/src/engine/tests.rs` `a_command_that_changes_nothing_tells_nothing` | `engine/owner_tests.blood` "only what changed is told, once" |
| `clawban-engine/src/engine/tests.rs` `subscribers_hear_only_from_when_they_ask_and_may_leave` | `engine/owner_tests.blood` "only what changed is told, once" |
| `clawban-engine/src/engine/tests.rs` `editing_a_card_copies_no_other_board` | later: step 6: open. not shown: it checks a time or how much is copied or looked at, and nobody measured that here |
| `clawban-engine/src/engine/tests.rs` `commands_from_several_threads_all_count` | `engine/inside_tests.blood` "whoever asks at once, one thread writes the log: every move has its line, whole and once" |
| `clawban-engine/src/engine/tests.rs` `a_canvas_page_loads_later_and_a_new_version_loads_anew` | `engine/drawn_tests.blood` "a canvas is read with its page, or it says why there is none", `mac/canvases_tests.blood` "the board's canvases are a list in its place, and a page is read only once its row is pressed", `mac/canvases_tests.blood` "a canvas that can't be read says why in its place, and Try Again has it read again" |
| `clawban-engine/src/engine/tests.rs` `a_page_that_is_read_at_once_is_there_on_the_first_ask` | `engine/drawn_tests.blood` "a canvas is read with its page, or it says why there is none", `mac/canvases_tests.blood` "the board's canvases are a list in its place, and a page is read only once its row is pressed", `mac/canvases_tests.blood` "a canvas that can't be read says why in its place, and Try Again has it read again" |
| `clawban-engine/src/engine/tests.rs` `a_page_that_cannot_be_read_says_so_and_can_be_tried_again` | `engine/drawn_tests.blood` "a canvas is read with its page, or it says why there is none", `mac/canvases_tests.blood` "the board's canvases are a list in its place, and a page is read only once its row is pressed", `mac/canvases_tests.blood` "a canvas that can't be read says why in its place, and Try Again has it read again" |
| `clawban-engine/src/engine/tests.rs` `rex_is_used_only_while_the_settings_say_so` | `engine/agents_tests.blood` "while Rex is turned off no agent starts there, and the one that is there stays", `engine/seats_tests.blood` "while Rex is turned off nobody gets a seat there, however it is asked for, and nobody is asked for a handoff" |
| `clawban-engine/src/engine/tests.rs` `everything_is_there_after_a_restart` | `engine/owner_tests.blood` "a change is on the disk before it is answered, and the same one again changes nothing" |

## Messages that wait

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/outbox/mail.rs` `a_question_nobody_waits_on_any_more_is_forgotten` | `rules/waiting_tests.blood` "whoever wrote to an agent hears its answer once, while the card has that agent and its board" |
| `clawban-engine/src/outbox/tests.rs` `it_comes_back_from_disk_as_it_was_in_a_file_only_the_user_can_read` | `engine/outbox_tests.blood` "an engine that ends before, during or after a send loses no message and sends none twice" |
| `clawban-engine/src/outbox/tests.rs` `a_file_that_cannot_be_read_is_an_error_and_never_replaced` | not covered: the messages are in `clawban.bdb`, and one rule in `store` refuses a file that can't be read |
| `clawban-engine/src/outbox/tests.rs` `the_swift_apps_outbox_is_read` | not covered: the Swift app's data isn't taken over: one rule in `store` refuses it |
| `clawban-engine/src/outbox/tests.rs` `the_wait_doubles_and_never_passes_five_minutes` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/outbox/tests.rs` `a_threads_lines_go_together_and_a_send_that_works_empties_the_outbox` | `engine/outbox_tests.blood` "messages for one seat go in their order, and those that wait go together" |
| `clawban-engine/src/outbox/tests.rs` `a_failed_send_waits_then_goes_again_with_new_lines_behind_it` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/outbox/tests.rs` `the_fifth_failure_makes_a_dead_letter` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/outbox/tests.rs` `dead_letters_go_again_ahead_of_newer_lines` | `engine/outbox_tests.blood` "a message that fails is tried five times, then the user hears of it and can send it again" |
| `clawban-engine/src/outbox/tests.rs` `dropping_a_thread_forgets_its_batches_and_says_which_events_were_in_them` | `engine/notes_tests.blood` "completing a board forgets its messages, and neither a send that ends later nor opening it again brings one back" |
| `clawban-engine/src/outbox/tests.rs` `events_belong_to_their_own_lines` | `engine/notes_tests.blood` "all that a message had to say counts as told once it arrived, in the save it is gone with, and what is refused takes nothing from the rest" |
| `clawban-engine/src/outbox/tests.rs` `a_batch_held_back_keeps_its_attempts` | `engine/outbox_tests.blood` "messages for one seat go in their order, and those that wait go together" |
| `clawban-engine/src/outbox/tests.rs` `a_new_thread_takes_over_what_waits_for_the_old_one` | `engine/outbox_tests.blood` "a message goes to whoever has the seat then, and is given up when nobody has it" |
| `clawban-engine/src/outbox/tests.rs` `only_the_newest_hundred_dead_letters_are_kept` | `engine/outbox_tests.blood` "the newest hundred that were given up are kept" |
| `clawban-engine/src/outbox/tests.rs` `a_card_that_goes_hands_off_takes_back_only_its_own_lines` | `engine/outbox_tests.blood` "a card that goes hands-off takes back only its own lines, and not what is just being sent" |
| `clawban-engine/src/outbox/tests.rs` `no_line_is_lost_or_overtaken` | `engine/notes_tests.blood` "no line is lost or there twice, and a seat never gets two messages at once, whatever happens in between" |

## The one way out

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/outbound/tests.rs` `a_dry_run_reaches_no_runtime_github_or_linear` | `outside/dry_run_tests.blood` "in a dry run a request passes when it is a GET or says that it reads", `outside/dry_run_tests.blood` "in a dry run a socket opens and hears, and says only what reads", `outside/dry_run_tests.blood` "in a dry run only a program that reads is run or started", `t3/act_tests.blood` "nothing gets past a dry run" |
| `clawban-engine/src/outbound/tests.rs` `with_leave_every_act_is_done` | `engine/doing_tests.blood` "an act says whether the user did it, and none is done again by itself" |
| `clawban-engine/src/outbound/tests.rs` `a_linear_project_is_made_once_with_leave_and_not_in_a_dry_run` | `engine/first_tests.blood` "a new project is made in Linear, then its board in one change with the link", `engine/first_tests.blood` "without its project there is no board, and when nobody knows whether it was made, that is said"; the gate itself is `outside.DryRun` |
| `clawban-engine/src/outbound/tests.rs` `an_answer_is_written_down_without_what_it_says` | `engine/working_tests.blood` "a secret answer whose end nobody knows goes out once, and nothing that is kept, logged or said about it holds what was typed" |
| `clawban-engine/src/outbound/tests.rs` `what_only_t3_can_do_is_refused_for_a_pane_in_rex` | `rex/agents_tests.blood` "what Rex can't do is refused" |
| `clawban-engine/src/outbound/tests.rs` `live_is_refused_for_imported_boards_while_the_shipped_app_has_its_data_open` | `engine/main/main_tests.blood` "only a program of the installed app acts for real, and one that can't tell doesn't begin", `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes" |
| `clawban-engine/src/outbound/tests.rs` `acts_are_held_once_the_shipped_app_opens_its_data` | not covered: there is no trial build beside an installed app any more. Whoever has the data folder is told by its lock: `engine/main/order_tests.blood` "a folder that another engine is leaving is waited for five seconds, and then refused without its path" |
| `clawban-engine/src/outbound/tests.rs` `the_shipped_apps_lock_is_seen_and_never_kept` | not covered: there is no trial build beside an installed app any more. Whoever has the data folder is told by its lock: `engine/main/order_tests.blood` "a folder that another engine is leaving is waited for five seconds, and then refused without its path" |
| `clawban-engine/src/outbound/tests.rs` `the_shipped_app_is_told_from_others_by_its_bundle_id` | not covered: there is no trial build beside an installed app any more. Whoever has the data folder is told by its lock: `engine/main/order_tests.blood` "a folder that another engine is leaving is waited for five seconds, and then refused without its path" |
| `clawban-engine/src/outbound/tests.rs` `it_is_looked_for_by_name` | not covered: there is no trial build beside an installed app any more. Whoever has the data folder is told by its lock: `engine/main/order_tests.blood` "a folder that another engine is leaving is waited for five seconds, and then refused without its path" |
| `clawban-engine/src/outbound/tests.rs` `a_sessions_end_is_asked_for_in_t3s_words` | `t3/act_tests.blood` "each act is the command T3 knows for it" |
| `clawban-engine/src/outbound/real/tests.rs` `stop_ends_the_running_turn_and_holds_the_queue` | `t3/act_tests.blood` "each act is the command T3 knows for it" |
| `clawban-engine/src/outbound/real/tests.rs` `a_message_sent_now_steers_the_running_turn` | `t3/act_tests.blood` "each act is the command T3 knows for it" |
| `clawban-engine/src/outbound/real/tests.rs` `a_message_sent_in_place_of_the_turn_goes_through_the_cli` | `t3/act_tests.blood` "a message sent past the queue comes next" |
| `clawban-engine/src/outbound/real/tests.rs` `a_queued_message_is_steered_in` | `t3/act_tests.blood` "each act is the command T3 knows for it" |
| `clawban-engine/src/outbound/real/tests.rs` `a_queued_message_takes_the_turns_place` | `t3/act_tests.blood` "a message that waits is pushed in front, and what half worked says so", `t3/act_tests.blood` "a message sent past the queue comes next" |
| `clawban-engine/src/outbound/real/tests.rs` `a_queued_message_is_cancelled` | `t3/act_tests.blood` "each act is the command T3 knows for it" |
| `clawban-engine/src/outbound/real/tests.rs` `a_model_is_set_with_its_options_and_across_providers_the_provider_is_switched` | `t3/act_tests.blood` "each act is the command T3 knows for it" |
| `clawban-engine/src/outbound/real/tests.rs` `a_question_is_answered` | `t3/answers_tests.blood` "each answer goes to its own call" |
| `clawban-engine/src/outbound/real/tests.rs` `an_approval_is_decided_with_what_to_do_instead` | `t3/answers_tests.blood` "each answer goes to its own call" |
| `clawban-engine/src/outbound/real/tests.rs` `a_secret_is_handed_over` | `t3/answers_tests.blood` "each answer goes to its own call" |
| `clawban-engine/src/outbound/real/tests.rs` `clawban_connects_to_t3_before_its_first_act` | `t3/server_tests.blood` "without a token only what the user did connects first, and a new title or a restart never does" |
| `clawban-engine/src/outbound/real/tests.rs` `an_agent_cant_have_clawban_connect_to_t3` | `t3/server_tests.blood` "without a token only what the user did connects first, and a new title or a restart never does", `t3/agents_tests.blood` "the service reads and lists what T3 has with one database, and no secret is in what it quotes" |
| `clawban-engine/src/outbound/real/tests.rs` `rexs_hooks_are_only_installed_and_removed_with_leave` | `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes", `rex/hooks_tests.blood` "putting the hook in adds lines, and taking it out restores every byte" |
| `clawban-engine/src/outbound/real/tests.rs` `clawbans_tools_are_only_added_to_a_cli_and_taken_out_with_leave` | `mcp/setup_tests.blood` "Codex and Antigravity are told once, all else in their settings stays, and taking it out restores every byte", `mcp/setup_tests.blood` "a development build, a bridge no file can name and a dry run change nothing and start nothing" |
| `clawban-engine/src/outbound/real/tests.rs` `a_repo_only_gets_clove_and_loses_worktrees_with_leave` | `work/repos_tests.blood` "Clove is turned on and off in a repository's t3.json", `work/repos_tests.blood` "in a dry run no worktree is made or removed, and no t3.json is changed", `work/repos_tests.blood` "a locked worktree, a link, a repository itself and whatever lies elsewhere are never removed" |
| `clawban-engine/src/outbound/real/tests.rs` `a_github_act_goes_through_gh_and_a_review_command_through_the_shell` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all", `github/acts_tests.blood` "a command of the user's gets the values as variables, and says how it went" |
| `clawban-engine/src/outbound/real/tests.rs` `labels_are_put_on_and_taken_off_a_pull_request` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `clawban-engine/src/outbound/github/tests.rs` `a_dry_run_writes_each_github_act_down_and_sends_nothing` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all", `engine/working_tests.blood` "a dry run has one line in Health, however much it held back and whoever couldn't start" |
| `clawban-engine/src/outbound/github/tests.rs` `with_leave_each_github_act_is_sent_once_and_written_down` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `clawban-engine/src/outbound/github/tests.rs` `a_thread_is_answered_resolved_and_reopened_by_its_id` | `github/acts_tests.blood` "each act is sent once with its words as input, and in a dry run not at all" |
| `clawban-engine/src/outbound/github/tests.rs` `a_review_command_gets_its_values_as_variables_and_says_how_it_went` | `github/acts_tests.blood` "a command of the user's gets the values as variables, and says how it went" |
| `clawban-engine/src/outbound/github/tests.rs` `githubs_refusal_comes_back` | `github/acts_tests.blood` "what GitHub refuses comes back in its words, and nothing is sent a second time" |
| `clawban-engine/src/outbound/github/tests.rs` `a_github_act_is_held_once_the_shipped_app_opens_its_data` | `engine/main/main_tests.blood` "only a program of the installed app acts for real, and one that can't tell doesn't begin", `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes" |
| `clawban-engine/src/outbound/github/tests.rs` `a_dry_run_posts_no_picture` | `github/acts_tests.blood` "a picture that isn't stored is linked to nowhere, and each failure says at which step" |
| `clawban-engine/src/outbound/github/tests.rs` `with_leave_a_picture_is_stored_then_posted_and_written_down_without_its_bytes` | `github/acts_tests.blood` "a picture is stored and then shown, in a comment or in the description" |
| `clawban-engine/src/outbound/github/tests.rs` `a_picture_that_isnt_stored_or_is_too_large_is_not_posted` | `github/acts_tests.blood` "a picture that isn't stored is linked to nowhere, and each failure says at which step" |

## Tokens

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/tokens/tests.rs` `t3s_token_is_kept_in_a_file_only_the_user_can_read` | `keys/secrets_tests.blood` "keys are kept, replaced and removed, only the user can read them, and one added by hand counts at once", `keys/secrets_tests.blood` "every key that was read or saved is taken out of texts, also the tokens in a sign-in" |
| `clawban-engine/src/tokens/tests.rs` `t3s_token_can_be_forgotten_and_a_restart_finds_none` | `keys/secrets_tests.blood` "keys are kept, replaced and removed, only the user can read them, and one added by hand counts at once", `keys/secrets_tests.blood` "a sign-in that is replaced is forgotten with its tokens, and one that is removed isn't" |
| `clawban-engine/src/tokens/tests.rs` `a_token_for_t3_that_cant_be_read_is_not_forgotten` | `keys/secrets_tests.blood` "a file that isn't right is an error that quotes nothing, and is never replaced" |
| `clawban-engine/src/tokens/tests.rs` `subscribers_hear_when_t3_is_connected_and_disconnected` | `mac/asking_tests.blood` "the services are asked before their time when their list opens and when a setting takes back what one said" |
| `clawban-engine/src/tokens/tests.rs` `a_panes_token_works_from_its_start_until_it_is_revoked` | `engine/tokens_tests.blood` "a pane's token works from its start until it is ended, and it is only in its file" |
| `clawban-engine/src/tokens/tests.rs` `tokens_of_panes_that_never_started_or_are_gone_end` | `engine/tokens_tests.blood` "tokens of panes that never started, are gone or were on a board that ends, end", `engine/seats_tests.blood` "a pane whose captain is taken off the board goes on without Clawban, and its token ends" |
| `clawban-engine/src/tokens/tests.rs` `an_id_that_would_leave_the_folder_is_refused` | `engine/tokens_tests.blood` "an id that leads out of the folder is no agent's, and a list that can't be read is left alone" |
| `clawban-engine/src/tokens/tests.rs` `a_broken_list_is_reported_and_left_alone` | `engine/tokens_tests.blood` "an id that leads out of the folder is no agent's, and a list that can't be read is left alone" |
| `clawban-engine/src/tokens/tests.rs` `a_token_that_cannot_be_read_is_an_error_and_never_replaced` | `keys/secrets_tests.blood` "a file that isn't right is an error that quotes nothing, and is never replaced", `engine/tokens_tests.blood` "agents that the Swift app started keep their tokens, one broken file stops no other, and the list keeps its form" |
| `clawban-engine/src/tokens/tests.rs` `a_panes_broken_token_is_reported_and_the_others_go_on` | `engine/tokens_tests.blood` "agents that the Swift app started keep their tokens, one broken file stops no other, and the list keeps its form" |
| `clawban-engine/src/tokens/tests.rs` `the_agents_the_swift_app_started_keep_their_tokens` | `engine/tokens_tests.blood` "agents that the Swift app started keep their tokens, one broken file stops no other, and the list keeps its form" |
| `clawban-engine/src/tokens/tests.rs` `a_card_agents_token_names_its_card` | `engine/tokens_tests.blood` "a pane's token works from its start until it is ended, and it is only in its file" |

## What the engine needs from outside

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/ports/fakes.rs` `the_clock_moves_only_when_told` | not covered: Blood's own `std.sys.Clock.Test` stands in for the clock |
| `clawban-engine/src/ports/fakes.rs` `a_notification_is_replaced_and_cleared_by_its_id` | not covered: it tests a fake Blood doesn't have: a test there writes a layer with what it needs |
| `clawban-engine/src/ports/fakes.rs` `a_cli_is_registered_only_when_it_is_installed` | not covered: it tests a fake Blood doesn't have: a test there writes a layer with what it needs |
| `clawban-engine/src/ports/fakes.rs` `pictures_links_sounds_and_secrets_are_remembered` | `outside/end_to_end_tests.blood` "the fakes answer from what they were given, and show no secret" |
| `clawban-engine/src/ports/fakes/lookups.rs` `the_samples_fit_each_other` | not covered: it tests a fake Blood doesn't have: a test there writes a layer with what it needs |
| `clawban-engine/src/ports/fakes/lookups.rs` `an_empty_one_has_nothing` | not covered: it tests a fake Blood doesn't have: a test there writes a layer with what it needs |
| `clawban-engine/src/ports/fakes/lookups.rs` `linear_answers_from_the_sample_or_with_its_error` | not covered: it tests a fake Blood doesn't have: a test there writes a layer with what it needs |
| `clawban-engine/src/ports/fakes/outside.rs` `services_run_on_it_and_have_nothing_to_act_with` | not covered: it tests a fake Blood doesn't have: a test there writes a layer with what it needs |
| `clawban-engine/src/ports/this_mac/tests.rs` `tokens_for_t3_and_for_a_pane_are_still_good_after_a_restart` | `engine/tokens_tests.blood` "tokens of panes that never started, are gone or were on a board that ends, end", `keys/secrets_tests.blood` "keys are kept, replaced and removed, only the user can read them, and one added by hand counts at once" |
| `clawban-engine/src/ports/this_mac/tests.rs` `deleting_a_board_ends_the_tokens_of_everybody_on_it` | `engine/tokens_tests.blood` "tokens of panes that never started, are gone or were on a board that ends, end" |
| `clawban-engine/src/ports/this_mac/tests.rs` `rex_writes_to_the_log_that_others_are_given` | `rex/audit_tests.blood` "an entry is one line in the older app's words, without secrets, and a full log moves aside", `rex/audit_tests.blood` "two that write at the same time lose no line" |
| `clawban-engine/src/ports/this_mac/tests.rs` `whoever_reads_github_waits_for_the_same_rate_limit` | `github/reading_tests.blood` "each way gh fails means one thing, and polling waits after those that asking again won't help" |
| `clawban-engine/src/ports/this_mac/tests.rs` `the_hook_writes_into_the_data_folder_where_the_telemetry_reads` | `engine/main/hook_tests.blood` "the folder the hook is told to write to is the one its states are read from, and it, the prompts and the tokens are this user's alone" |
| `clawban-engine/src/ports/this_mac/tests.rs` `rex_goes_by_the_engines_settings_as_they_are_now` | `engine/agents_tests.blood` "while Rex is turned off no agent starts there, and the one that is there stays", `engine/seats_tests.blood` "while Rex is turned off nobody gets a seat there, however it is asked for, and nobody is asked for a handoff" |
| `clawban-engine/src/ports/this_mac/tests.rs` `linear_is_asked_with_the_sign_in_before_the_key_and_with_a_new_secret_at_once` | `linear/sign_in_tests.blood` "a sign-in goes before a key, as bearer; one that can't be read isn't one", `linear/gql_tests.blood` "the key goes bare, only in its header; without one nothing is asked" |
| `clawban-engine/src/ports/this_mac/tests.rs` `linear_can_be_read_once_there_is_a_key_live_or_not` | `linear/gql_tests.blood` "the key goes bare, only in its header; without one nothing is asked", `linear/gql_tests.blood` "a dry run reads Linear and changes nothing there" |
| `clawban-engine/src/ports/this_mac/tests.rs` `labels_of_a_folder_that_is_gone_are_an_error` | `work/programs_tests.blood` "a tool is found in its own folders, and one that is nowhere isn't installed" |
| `clawban-engine/src/ports/this_mac/tests.rs` `a_picture_is_only_asked_for_by_a_live_app_and_never_on_this_machine_or_its_network` | `scripts/web/guarded_tests.blood` "guarded downloads: addresses, redirects, certificates and limits", `scripts/web/guarded_tests.blood` "a guarded download can't reach this Mac in any spelling", `outside/dry_run_tests.blood` "in a dry run a request passes when it is a GET or says that it reads" |
| `clawban-engine/src/ports/this_mac/tests.rs` `what_was_said_in_a_thread_comes_without_the_users_secrets` | `t3/agents_tests.blood` "the service reads and lists what T3 has with one database, and no secret is in what it quotes", `keys/secrets_tests.blood` "every key that was read or saved is taken out of texts, also the tokens in a sign-in" |
| `clawban-engine/src/ports/this_mac/tests.rs` `what_is_on_a_panes_screen_comes_without_the_users_secrets` | `rex/chat_tests.blood` "the text in a pane is asked for every two seconds, and is only shown", `keys/secrets_tests.blood` "every key that was read or saved is taken out of texts, also the tokens in a sign-in" |
| `clawban-engine/src/ports/this_mac/tests.rs` `transcripts_are_read_with_the_one_set_of_clients_and_without_the_users_keys` | `t3/agents_tests.blood` "the service reads and lists what T3 has with one database, and no secret is in what it quotes", `rex/chat_tests.blood` "a transcript is read as it grows, without secrets, and afresh when it was written anew", `keys/secrets_tests.blood` "every key that was read or saved is taken out of texts, also the tokens in a sign-in" |
| `clawban-engine/src/ports/this_mac/tests.rs` `what_a_thread_asks_is_read_without_the_users_keys` | `t3/agents_tests.blood` "the service reads and lists what T3 has with one database, and no secret is in what it quotes", `keys/secrets_tests.blood` "every key that was read or saved is taken out of texts, also the tokens in a sign-in" |
| `clawban-engine/src/ports/this_mac/tests.rs` `a_grafana_without_an_address_or_a_token_isnt_asked` | `github/grafana_tests.blood` "without an address or a token Grafana isn't asked" |
| `clawban-engine/src/ports/this_mac/tests.rs` `a_rex_pane_can_be_imported_beside_ones_that_cant_be_read` | `rex/agents_tests.blood` "all panes are listed in order, without starting Rex"; `mcp/tools/imports_tests.blood` "a pane of a session becomes a card when Rex is on" |

## Starting, and what goes wrong

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/services/tests.rs` `a_dry_run_keeps_the_board_current_and_only_writes_down_what_it_would_do` | `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes", `rex/look_tests.blood` "a dry run looks, and Rex's words come without secrets", `engine/working_tests.blood` "a dry run has one line in Health, however much it held back and whoever couldn't start" |
| `clawban-engine/src/services/tests.rs` `live_services_act` | `engine/working_tests.blood` "what the engine gives out is done, a message counts as sent once it is, and what couldn't be done is said" |
| `clawban-engine/src/services/tests.rs` `live_is_refused_for_imported_boards_beside_the_installed_app` | `engine/main/main_tests.blood` "only a program of the installed app acts for real, and one that can't tell doesn't begin", `engine/main/main_tests.blood` "a dry run holds back a message, a start, a push and a key, and a GET passes" |
| `clawban-engine/src/services/tests.rs` `everybody_gets_the_one_set_for_as_long_as_it_runs` | `store/store_tests.blood` "one engine and one app at a time, and the refused one learns who it is" |
| `clawban-engine/src/services/tests.rs` `many_at_once_start_one_set` | `store/store_tests.blood` "one engine and one app at a time, and the refused one learns who it is" |
| `clawban-engine/src/services/tests.rs` `one_set_runs_without_an_outside_too` | not covered: an engine in Blood always has an outside; its dry run is the gate's |
| `clawban-engine/src/services/tests.rs` `a_service_that_keeps_panicking_is_among_the_troubles_and_the_others_go_on` | `mac/starts_tests.blood` "an engine that dies at once is started five times in ten minutes, later each time, and then not until the user asks", `mac/starts_tests.blood` "after the third death in a row engines are quiet until the user ends that, whatever the app and the engine do meanwhile". The engine is one program, so no part of it stops alone |
| `clawban-engine/src/services/tests.rs` `without_an_outside_there_is_nothing_to_act_with` | not covered: an engine in Blood always has an outside; its dry run is the gate's |
| `clawban-engine/src/services/tests.rs` `rex_is_listened_to_while_it_is_turned_on` | `monitor/stirs_tests.blood` "nobody listens while Rex is turned off, and whoever waits then is let go", `engine/main/listening_tests.blood` "whoever lets go of Rex's events ends the program that tells of them, though somebody waits for its next word" |
| `clawban-engine/src/services/tests.rs` `what_a_mission_leaves_to_do_is_done_by_itself` | `missions/rules_tests.blood` "the user starts planning, and the mission gets a mate", `engine/seats_tests.blood` "the one before goes only once the new one has the seat, and a thread that left no handoff stays to be read" |
| `clawban-engine/src/services/tests.rs` `a_broken_outbox_is_among_the_troubles` | `engine/rusts_tests.blood` "a list that can't be read stays, and the user hears of it" |
| `clawban-engine/src/services/tests.rs` `boards_whose_saving_panics_are_among_the_troubles_until_they_are_saved` | `engine/owner_tests.blood` "a save that fails is said, puts the boards back, and the change can be asked for again" |
| `clawban-engine/src/services/tests.rs` `keys_that_cant_be_read_are_among_the_troubles_and_stay_as_they_are` | `keys/secrets_tests.blood` "a file that isn't right is an error that quotes nothing, and is never replaced", `engine/checking_tests.blood` "in a dry run, or with a file of keys nobody can read, a key is not even tried" |
| `clawban-engine/src/services/tests.rs` `the_view_state_is_saved_a_moment_after_it_changed` | `mac/left_tests.blood` "a drag is saved once, a moment after its last change" |
| `clawban-engine/src/services/tests.rs` `stopping_saves_what_is_left` | `engine/owner_tests.blood` "a change is on the disk before it is answered, and the same one again changes nothing" |
| `clawban-engine/src/services/care.rs` `a_service_that_panics_once_runs_again` | `mac/starts_tests.blood` "an engine that dies at once is started five times in ten minutes, later each time, and then not until the user asks", `mac/starts_tests.blood` "after the third death in a row engines are quiet until the user ends that, whatever the app and the engine do meanwhile". The engine is one program, so no part of it stops alone |
| `clawban-engine/src/services/care.rs` `one_that_always_panics_stops_after_three_and_is_reported` | `mac/starts_tests.blood` "an engine that dies at once is started five times in ten minutes, later each time, and then not until the user asks", `mac/starts_tests.blood` "after the third death in a row engines are quiet until the user ends that, whatever the app and the engine do meanwhile". The engine is one program, so no part of it stops alone |
| `clawban-engine/src/services/care.rs` `a_service_that_starts_again_is_no_trouble_any_more` | `mac/starts_tests.blood` "an app has been well once its engine answered for ten minutes without a break, and that is said once", `mac/starts_tests.blood` "after the third death in a row engines are quiet until the user ends that, whatever the app and the engine do meanwhile" |
| `clawban-engine/src/services/care.rs` `a_worker_that_answers_requests_never_stops_and_pauses_longer_each_time` | not covered: Blood can't catch a trap and go on: the whole engine starts again |
| `clawban-engine/src/services/care.rs` `only_panics_in_a_row_count` | `mac/starts_tests.blood` "an engine that dies at once is started five times in ten minutes, later each time, and then not until the user asks", `mac/starts_tests.blood` "after the third death in a row engines are quiet until the user ends that, whatever the app and the engine do meanwhile". The engine is one program, so no part of it stops alone |
| `clawban-engine/src/services/care.rs` `a_pause_has_an_end_and_a_log_no_secrets` | `recover/keep_tests.blood` "the report has nothing private in it, wherever Blood or a library prints it", `engine/follows_tests.blood` "a line for the log is in moves.log at once, on one line and without a secret" |

## Pages

| Rust test | Blood |
| --- | --- |
| `clawban-engine/src/query/tests.rs` `agents_are_grouped_with_the_urgent_ones_first` | `rules/pages_tests.blood` "a card is in the first group that fits, and in one that asks only while it asks", `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish", `rules/turn_tests.blood` "what an agent wants of the user follows from its state" |
| `clawban-engine/src/query/tests.rs` `an_open_pr_waits_for_review_unless_its_agent_works_or_asks` | `rules/pages_tests.blood` "Clear All reads what Recently Finished shows, and no other finish", `rules/pages_tests.blood` "a card is in the first group that fits, and in one that asks only while it asks" |
| `clawban-engine/src/query/tests.rs` `a_captains_finished_card_is_the_users_only_once_it_asks` | `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-engine/src/query/tests.rs` `without_a_captain_a_finished_card_is_the_users` | `rules/turn_tests.blood` "a coordinator has a finished card for three days, and only one that hears of it" |
| `clawban-engine/src/query/tests.rs` `the_bridge_covers_every_open_board` | `rules/pages_tests.blood` "the Bridge has what blocks before what is to be seen, the longest wait first, across boards" |
| `clawban-engine/src/query/tests.rs` `boards_are_listed_where_they_belong` | `rules/pages_tests.blood` "the sidebar has the completed boards last, the latest first". Which part of the sidebar a board is in, the screen reads from `BoardRow.section` and `.linear` |
| `clawban-engine/src/query/tests.rs` `a_board_shows_its_cards_in_columns_and_who_belongs_to_whom` | `rules/pages_tests.blood` "a board's page has its cards by column, with their family and pull requests" |
| `clawban-engine/src/query/tests.rs` `a_mission_narrows_its_board_and_says_how_far_it_is` | `screens/board/page_tests.blood` "a picked mission shows its cards alone and says how far it is", `screens/missions/missions_tests.blood` "a tab shows its mission, and the filter goes with it", `mac/cards_tests.blood` "only a mission's cards show with its filter, also while the panel is closed" |
| `clawban-engine/src/query/tests.rs` `a_card_that_joins_a_mission_counts_at_once` | `missions/page_tests.blood` "a card counts as soon as it joins a mission, and no longer once it leaves" |
| `clawban-engine/src/query/tests.rs` `cards_are_found_by_thread_issue_and_pull_request` | `rules/search_tests.blood` "a card with an agent is found by its title, issue, pull request and board", `rules/threads_tests.blood` "a thread that somebody has, or that nobody read, is not taken", `rules/issues_tests.blood` "an issue that can't be a card says why and changes nothing" |
| `clawban-engine/src/query/tests.rs` `canvases_are_listed_with_the_boards_own_first` | `rules/tidy_tests.blood` "a board's page has the favorites first, then the latest" |
| `clawban-engine/src/query/tests.rs` `a_ticket_in_a_prompt_finds_its_session_on_any_board` | `rules/sessions_tests.blood` "the issues a prompt names find their sessions, and the first that no card has is said" |
| `clawban-engine/src/query/tests.rs` `only_sessions_in_progress_are_found` | `rules/sessions_tests.blood` "only what is still under way is found, but a pull request's link finds the session that has it in any case" |
| `clawban-engine/src/query/tests.rs` `similar_titles_need_a_strong_match` | `rules/sessions_tests.blood` "titles are close only with all their words, the three closest are said, and none twice" |
| `clawban-engine/src/query/tests.rs` `a_ticket_found_is_not_repeated_as_similar` | `rules/sessions_tests.blood` "titles are close only with all their words, the three closest are said, and none twice" |
| `clawban-engine/src/query/tests.rs` `a_pasted_pr_finds_the_session_that_opened_it` | `rules/sessions_tests.blood` "only what is still under way is found, but a pull request's link finds the session that has it in any case" |
| `clawban-engine/src/query/tests.rs` `agents_are_searched_in_flight_first` | `rules/search_tests.blood` "without a query the agents that want the user come first, then those at work, then the latest" |
| `clawban-engine/src/query/pages.rs` `a_page_whose_reading_panics_says_so_and_can_be_tried_again` | not covered: Blood can't catch a trap. A page that can't be read has its own row in `engine/tests.rs` |

## The files, saved and read again

| Rust test | Blood |
| --- | --- |
| `clawban-engine/tests/round_trip.rs` `an_imported_store_is_the_same_after_a_restart` | not covered: the Swift app's data isn't taken over: one rule in `store` refuses it |
| `clawban-engine/tests/round_trip.rs` `commands_on_every_board_survive_a_restart` | `engine/round_trip_tests.blood` "any list of commands is there for the next engine, one that was refused changed nothing, and one asked for again is not done twice" |
| `clawban-engine/tests/round_trip.rs` `any_list_of_edits_survives_a_restart` | `engine/round_trip_tests.blood` "any list of commands is there for the next engine, one that was refused changed nothing, and one asked for again is not done twice" |

## No keystroke goes through the boards

[#365](https://github.com/sidpremkumar/clawban/pull/365), from the [carry-over list](../carry-over.md). The app holds no boards in
Blood. So what is left to show is that a redraw asks the engine for nothing, and that a page costs no more when there are more boards.

| Rust test | Blood |
| --- | --- |
| `mac/src/shell/sidebar/list_tests.rs` `a_keystroke_in_the_captains_box_goes_through_no_boards` | `data/held_tests.blood` "a redraw with the same revision asks for nothing" |
| `mac/src/shell/sidebar/list_tests.rs` `a_redraw_looks_at_no_more_boards_when_there_are_more` | later: step 6: open. not shown: it checks a time or how much is copied or looked at, and nobody measured that here |
| `mac/src/shell/sidebar/list_tests.rs` `a_redraw_lists_nothing_again` | `data/held_tests.blood` "a redraw with the same revision asks for nothing" |
| `mac/src/shell/sidebar/list_tests.rs` `a_new_inbox_item_is_counted` | `mac/bridge_tests.blood` "the sidebar counts the rows that the Bridge shows, also those that come and those whose time is over while it is hidden" |
| `mac/src/shell/sidebar/list_tests.rs` `an_agent_is_listed_as_it_starts_and_moves_when_it_finishes` | `rules/pages_tests.blood` "the sidebar has the cards of all boards whose agent has a group at some moment, by board, column and card", `rules/pages_tests.blood` "the sidebar counts what is open, at work and waiting on the user" |
| `mac/src/shell/sidebar/list_tests.rs` `a_board_comes_and_goes` | `rules/pages_tests.blood` "the sidebar has the cards of all boards whose agent has a group at some moment, by board, column and card", `rules/pages_tests.blood` "the sidebar counts what is open, at work and waiting on the user" |
| `mac/src/shell/sidebar/list_tests.rs` `time_alone_changes_the_rows` | `rules/pages_tests.blood` "the sidebar has the cards of all boards whose agent has a group at some moment, by board, column and card", `mac/window_tests.blood` "a time on screen goes on with each minute, and in a hidden window once it shows again" |

## Controlled Durable Opt-In, Schema-2 Cutover & V1 Graduation (S5)

| Spec / invariant | Blood |
| --- | --- |
| `s5/cutover` `shadow_parity_zero_wf_writes` | `engine/cutover_tests.blood` "Shadow mode runs in memory only with zero live wf: writes, zero extra effects, and logs redacted parity diffs" |
| `s5/cutover` `durable_opt_in_drain_backup_schema2` | `engine/cutover_tests.blood` "Durable opt-in refuses until Legacy drains, aborts on backup failure, then atomically upgrades Schema 1->2 while prior Schema-1 refuses NoDb.Newer", `engine/cutover_tests.blood` "Interrupted migration #2 (post-rename ReconciledNew) converges new/new with Schema 2 and zero leaked effects" |
| `s5/cutover` `stop_disk_full_rearm_and_rollback_schema2` | `engine/cutover_tests.blood` "StopDurable fences immediately even on disk-full, restore holds with reconciled counts + Keep Paused + Rearm error/success, and RollbackDurable keeps Schema 2 and receipts" |
| `s5/graduation` `sixteen_seed_boundary_cut_matrix` | `engine/graduation_tests.blood` "V1 graduation 16-seed cut matrix passes all boundary cuts with zero data loss, zero Shadow wf: writes, and Schema-2 invariants" |
| `s5/ui` `recovery_hold_banner_rearm_sheet_and_board_settings` | `mac/banners_tests.blood` "post-restore recovery-hold banner opens Review & Rearm kit.sheet, surfaces rearm errors inline, and supports Keep Paused", `screens/settings/settings_tests.blood` "From Before in Settings lists paused Durable boards with reconciled counts and Rearm button", `screens/board_settings/agents_tests.blood` "workflow mode reflects Durable-by-default, Legacy/Shadow overrides, Schema-2 warning, and kit.question confirmation", `screens/board_settings/agents_tests.blood` "Durable board exposes Stop and Rearm controls directly from Board Settings", `screens/board_settings/hooks_tests.blood` "board settings D2 auto-merge defaults OFF, validates repo name, and persists opt-in policy and kill-switch" |
| `s5/default_durable` `default_durable_auto_promote_and_d2_isolation_scope` | `engine/cutover_tests.blood` "newly created board starts in Durable automatically on Schema 2 with D2 auto-merge OFF", `engine/cutover_tests.blood` "existing Schema-1 board with workflow=.None auto-promotes on live startup, defers when blocked until due() drains, preserves explicit Legacy/Shadow, and never mutates on quiet open", `engine/deckhands_tests.blood` "deckhand on Durable board uses Interactive when D2 auto-merge is OFF and AutonomousWriter only when D2 auto-merge is ON" |
