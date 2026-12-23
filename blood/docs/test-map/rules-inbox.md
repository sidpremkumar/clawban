# Inbox, canvases and coordinators

| Rust test | Blood |
| --- | --- |
| `clawban-domain/src/inbox/tests.rs` `notification_only_for_decisions_and_actions_still_open_after_mate_review` | `rules/triage_tests.blood` "a quiet captain is sent what is new, once, and the user hears of what it leaves once it has looked", `rules/triage_tests.blood` "without a captain and a minion the user hears of an item after ten minutes, and later when they just spoke" |
| `clawban-domain/src/inbox/tests.rs` `inbox_chat_note` | later: step 8: Clawban's own notes in the chat |
| `clawban-domain/src/inbox/tests.rs` `an_inbox_item_from_before_auto_resend_still_decodes` | `data/files_tests.blood` "a file with unknown keys at every level comes back as it was" |
| `clawban-domain/src/inbox/tests.rs` `should_notify_and_inbox_item_needs_user_agree_on_the_captain_review_gate` | `rules/triage_tests.blood` "a quiet captain is sent what is new, once, and the user hears of what it leaves once it has looked" |
| `clawban-domain/src/inbox/tests.rs` `watching_nudge_only_raises_the_open_cards_items` | `rules/triage_tests.blood` "a captain whose chat the user watches raises what waits about the open card, once" |
| `clawban-domain/src/inbox/tests.rs` `no_watching_nudge_right_after_the_user_answered_elsewhere` | `rules/triage_tests.blood` "a captain whose chat the user watches raises what waits about the open card, once" |
| `clawban-domain/src/inbox/tests.rs` `a_notification_waits_a_while_after_the_user_spoke_elsewhere` | `rules/triage_tests.blood` "without a captain and a minion the user hears of an item after ten minutes, and later when they just spoke" |
| `clawban-domain/src/inbox/tests.rs` `v4_entries` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/inbox/tests.rs` `card_is_read_from_a_link_in_the_message` | `rules/inbox_tests.blood` "the card of an item is the one it names, else the first one linked" |
| `clawban-domain/src/inbox/tests.rs` `a_captain_has_reviewed_after_a_clean_quiet_run` | `rules/triage_tests.blood` "a quiet captain is sent what is new, once, and the user hears of what it leaves once it has looked", `rules/triage_tests.blood` "what the captain's run failed on is sent again once, and what the minion took back is said" |
| `clawban-domain/src/inbox/tests.rs` `notes_that_ride_along_list_open_asks_only` | `rules/waiting_tests.blood` "with the user's words go the open questions they may answer, a mission's own first for its mate". What is new goes in the captain's digest, not along with the user's words |
| `clawban-domain/src/inbox/tests.rs` `summaries_drop_the_kind_and_stay_short` | `rules/inbox_tests.blood` "a new item is open, from now, and has a short summary" |
| `clawban-domain/src/coordinator/tests.rs` `roles_and_pending_entries` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/coordinator/tests.rs` `version_11_teaches_mates_to_ask_with_options_and_keeps_the_minion_on_the_inbox` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/coordinator/tests.rs` `version_22_teaches_mates_to_brief_before_decision_questions` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/coordinator/tests.rs` `version_26_teaches_mission_stage_dag_and_waves` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/coordinator/tests.rs` `version_27_teaches_mission_scoping_acceptance_and_amendments` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/coordinator/tests.rs` `version_28_teaches_structured_five_lens_plan_review` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/coordinator/tests.rs` `older_link_json_decodes_without_a_version` | `data/files_tests.blood` "a file with unknown keys at every level comes back as it was" |
| `clawban-domain/src/coordinator/tests.rs` `an_update_message_fits_the_threads_role` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/coordinator/tests.rs` `events_go_to_the_mission_mate_then_the_minion_then_the_captain` | `rules/report_tests.blood` "an agent's news goes to its mission's mate, else to the minion, else to the captain" |
| `clawban-domain/src/coordinator/tests.rs` `an_agents_changes_are_reported_once` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-domain/src/coordinator/tests.rs` `a_pr_turning_green_is_ready_and_a_first_look_is_not` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-domain/src/coordinator/tests.rs` `a_line_names_the_card_and_links_it` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut" |
| `clawban-domain/src/coordinator/tests.rs` `nudges_start_after_ten_minutes_and_stop_at_three` | `rules/nudge_tests.blood` "whoever hears of a card is reminded after ten minutes and every two hours, three times and never of an old one" |
| `clawban-domain/src/coordinator/tests.rs` `obligations_are_dead_letters_then_stalled_items` | `rules/waiting_tests.blood` "what got stuck shows on its board, and only the user has the Inbox sent again, which starts the captain's time over". That a run failed isn't shown: such an item is sent again, and shows after ten minutes |
| `clawban-domain/src/coordinator/tests.rs` `captain_mission_mate_and_minion_keep_their_own_threads` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-domain/src/coordinator/tests.rs` `standing_instructions_combine_every_boards_and_its_own` | `prompts/sections_tests.blood` "the user's instructions come last, every board's first" |
| `clawban-domain/src/coordinator/tests.rs` `a_prompt_carries_the_standing_instructions` | `prompts/sections_tests.blood` "the user's instructions come last, every board's first" |
| `clawban-domain/src/coordinator/tests.rs` `version_19_tells_every_role_about_canvases_as_pictures` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-domain/src/coordinator/tests.rs` `a_question_and_its_answer_are_each_told_once` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-domain/src/coordinator/tests.rs` `a_merge_is_told_once_and_a_failure_is_left_to_whoever_knows_why` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-domain/src/coordinator/tests.rs` `waiting_on_ci_is_no_question` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-domain/src/coordinator/tests.rs` `waiting_in_rex_is_a_question` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-domain/src/coordinator/tests.rs` `a_ready_pull_request_is_news_again_only_after_a_reviewer_asked_for_changes` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-domain/src/coordinator/tests.rs` `a_reported_question_is_cut_and_says_whose_it_is_to_answer` | `rules/report_tests.blood` "a line names the card and what happened, and others' words are marked and cut", `rules/report_tests.blood` "only a question and a pull request to review reach the user, on a hands-off card too" |
| `clawban-domain/src/coordinator/tests.rs` `version_9_keeps_chat_replies_to_two_sentences` | later: step 6: `crew`: what coordinators are told of new instructions |
| `clawban-engine/src/command/tests/inbox.rs` `items_are_resolved_once_and_only_the_latest_are_kept` | `rules/inbox_tests.blood` "a board keeps every open item and the fifty settled last" |
| `clawban-engine/src/command/tests/inbox.rs` `a_resolution_says_who_and_what` | `rules/inbox_tests.blood` "an item is settled in the words of whoever did it, and the minion hears what it waits for". Intended: an answer the captain passes on says so; Rust writes it as if the user had pressed it |
| `clawban-engine/src/command/tests/inbox.rs` `a_withdrawal_is_news_only_to_a_captain_that_knew` | `rules/inbox_tests.blood` "a captain hears of a withdrawal only when it knew of the item" |
| `clawban-engine/src/command/tests/inbox.rs` `an_item_the_captain_holds_leaves_the_users_count` | `rules/pages_tests.blood` "an ask stands in for its card, and reaches the user after the captain", `rules/pages_tests.blood` "the sidebar counts what is open, at work and waiting on the user" |
| `clawban-engine/src/command/tests/inbox.rs` `marks_keep_their_first_time_but_a_new_digest_counts_again` | later: step 6: `monitor`: which inbox items the captain and the user were told of |
| `clawban-engine/src/command/tests/canvases.rs` `description_and_favorite_are_kept_when_left_out_and_survive_a_reload` | `rules/canvases_tests.blood` "the next version of a canvas keeps what isn't given" |
| `clawban-engine/src/command/tests/canvases.rs` `a_canvas_takes_a_proper_id_a_mission_and_queries` | `rules/canvases_tests.blood` "the next version of a canvas keeps what isn't given", `rules/canvases_tests.blood` "a mission shows a canvas of its board until that is deleted" |
| `clawban-engine/src/command/tests/canvases.rs` `a_bad_id_and_a_huge_page_are_refused` | `rules/canvases_tests.blood` "a refused canvas command says why and changes nothing" |
| `clawban-engine/src/command/tests/canvases.rs` `no_canvas_takes_the_page_of_another` | `rules/canvases_tests.blood` "a refused canvas command says why and changes nothing" |
| `clawban-engine/src/command/tests/canvases.rs` `a_studio_page_is_linked_once` | `rules/canvases_tests.blood` "a page elsewhere is linked once, and takes a new title" |
| `clawban-engine/src/command/tests/coordinators.rs` `a_new_link_keeps_the_instructions_version_and_a_new_thread_does_not` | `rules/crew_tests.blood` "a thread takes a seat, and leaves it with the digest for the next" |
| `clawban-engine/src/command/tests/coordinators.rs` `a_thread_that_got_new_instructions_is_stamped_wherever_it_sits` | later: step 6: `monitor`: what coordinators are told, and when |
| `clawban-engine/src/command/tests/coordinators.rs` `a_seat_is_emptied_and_leaves_a_digest_for_the_next` | `rules/crew_tests.blood` "a thread takes a seat, and leaves it with the digest for the next" |
| `clawban-engine/src/command/tests/coordinators.rs` `a_message_is_posted_to_the_board` | `rules/crew_tests.blood` "a note says who left it, and the captain hears what a mission's mate posts". Wanted difference: a message to the minion says who wrote it. One from a card's agent, or from an agent of the user on no board, comes as that agent's, fenced and as no order, and settles no inbox item; the Rust app says it is from the captain |

A coordinator that began with older instructions is sent all of the current ones, not a list of what changed. So the rows about
single versions point at one test, and what the instructions say is tested where they are written.
