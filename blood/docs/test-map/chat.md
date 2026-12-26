# The chat

The rows of `clawban-kit/src/chat/tests.rs` are in `text.md`, where card 2c began them.

## The parts of a transcript

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/chat/media.rs` `a_clock` | later: step 8: a video's length is read with its still |
| `clawban-kit/src/chat/media.rs` `sizes_of_files` | later: step 8: files that go with a message |
| `clawban-kit/src/chat/media.rs` `without_a_lookup_nothing_is_on_its_way_forever` | not covered: the screen has no pictures of its own to wait for. It asks the app and shows a picture's place with its name until the app answers |
| `clawban-kit/src/chat/media.rs` `a_picture_is_never_made_larger` | `chat/chat_tests.blood` "a picture is only ever made smaller, in its own shape" |
| `clawban-kit/src/chat/media.rs` `an_odd_video_keeps_a_sane_shape` | later: step 8: a video's shape is read with its still; until then it has a room of its own |
| `clawban-kit/src/chat/message.rs` `a_long_message_of_the_users_is_cut_short` | `chat/chat_tests.blood` "a long message of the user's is cut short, and code in it is closed" |
| `clawban-kit/src/chat/message.rs` `code_that_is_cut_is_closed` | `chat/chat_tests.blood` "a long message of the user's is cut short, and code in it is closed" |
| `clawban-kit/src/chat/message.rs` `an_agents_message_is_never_cut_and_loses_its_footer` | `chat/chat_tests.blood` "a long message of the user's is cut short, and code in it is closed", "the line that leads back to the app becomes a button" |
| `clawban-kit/src/chat/pr_badge.rs` `finds_each_pull_request_once_in_order` | later: step 8: what is known of a pull request comes from the engine |
| `clawban-kit/src/chat/pr_badge.rs` `ignores_other_links` | later: step 8: what is known of a pull request comes from the engine |
| `clawban-kit/src/chat/pr_badge.rs` `a_short_title_stays` | later: step 8: what is known of a pull request comes from the engine |
| `clawban-kit/src/chat/pr_badge.rs` `a_long_title_is_cut_at_a_word` | later: step 8: what is known of a pull request comes from the engine |
| `clawban-kit/src/chat/pr_badge.rs` `a_title_without_words_is_cut_anyway` | later: step 8: what is known of a pull request comes from the engine |
| `clawban-kit/src/chat/pr_badge.rs` `bare_references_can_be_replaced` | later: step 8: what is known of a pull request comes from the engine |
| `clawban-kit/src/chat/pr_badge.rs` `words_someone_wrote_stay` | later: step 8: what is known of a pull request comes from the engine |

## The thread and its list

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/captain/thread.rs` `items_go_where_they_belong_and_the_same_one_changes_nothing` | `chat/chat_tests.blood` "a step that changes keeps its row" for the same one again. Putting them in order by time is step 8's: the engine gives them in order |
| `mac/src/screens/captain/thread.rs` `what_is_added_leaves_the_rows_before_it_alone` | `chat/chat_tests.blood` "new text keeps the view at the end only if it was there" |
| `mac/src/screens/captain/thread.rs` `work_between_messages_is_one_row_and_a_canvas_stands_alone` | `chat/chat_tests.blood` "a run of work folds into one line, which a screen reader can open and close". A canvas comes with its web view in step 8 |
| `mac/src/screens/captain/thread.rs` `only_the_users_own_words_count_as_sent` | later: step 8: telling the user's words from the app's needs the engine |
| `mac/src/screens/captain/window.rs` `a_short_thread_shows_everything` | `chat/chat_tests.blood` "a short chat is all there, and asks for older messages at once" |
| `mac/src/screens/captain/window.rs` `a_long_thread_shows_its_tail_and_slides` | `chat/chat_tests.blood` "two thousand messages: opened at the end, up to the first and back, with only what is near laid out" |
| `mac/src/screens/captain/window.rs` `a_new_window_builds_only_a_short_tail` | `chat/chat_tests.blood` "two thousand messages: opened at the end, up to the first and back, with only what is near laid out" |
| `mac/src/screens/captain/window.rs` `showing_earlier_goes_on_until_nothing_is_hidden` | `chat/chat_tests.blood` "older messages load above without moving what is on screen, and once each time" |
| `mac/src/screens/captain/window.rs` `a_held_window_keeps_its_first_item_while_the_thread_grows` | `chat/chat_tests.blood` "new text keeps the view at the end only if it was there", "whoever reads further up stays there while an answer above a sent message gets new parts" |
| `mac/src/screens/captain/window.rs` `near_the_top_only_when_the_content_scrolls` | not covered: here it is the other way round. A chat that doesn't fill its view asks for older messages too, as nobody could scroll to them ("a short chat is all there, and asks for older messages at once") |
| `mac/src/screens/captain/window.rs` `only_scrolling_unpins` | `chat/chat_tests.blood` "new text keeps the view at the end only if it was there" |
| `mac/src/screens/captain/link_copy.rs` `a_link_is_listed_once_and_in_order` | not covered: the menu has the one link under the pointer and not a list of all in the message |
| `mac/src/screens/captain/link_copy.rs` `a_tables_cells_are_searched` | not covered: the menu has the one link under the pointer and not a list of all in the message |
| `mac/src/screens/captain/link_copy.rs` `the_menu_names_a_link_only_among_others` | not covered: the menu has the one link under the pointer and not a list of all in the message |
| `mac/src/screens/captain/link_copy.rs` `a_link_keeps_its_name` | `chat/chat_tests.blood` "a click opens a link, and a right click finds it for the menu" |
| `mac/src/screens/captain/link_copy.rs` `a_bare_address_is_found` | `kit/text/inline_tests.blood` "a bare address keeps the brackets it opens" |
| `mac/src/screens/captain/link_copy.rs` `code_is_left_out_but_lists_and_quotes_are_not` | `chat/chat_tests.blood` "a click opens a link, and a right click finds it for the menu" |
| `mac/src/screens/captain/link_copy.rs` `picking_copies_the_link_or_the_message` | `chat/chat_tests.blood` "a click opens a link, and a right click finds it for the menu" |
| `mac/src/screens/captain/pictures.rs` `a_videos_still_shape_length_and_size_are_read` | later: step 8: stills of videos |
| `mac/src/screens/captain/pictures.rs` `a_video_that_is_missing_or_cannot_be_played_says_so` | later: step 8: stills of videos |
| `mac/src/screens/captain/pictures.rs` `a_picture_is_read_again_only_when_its_file_changed` | later: step 8: the shell reads the file anew each time it is asked; whether it changed matters with the engine |
| `mac/src/screens/captain/pictures.rs` `a_picture_whose_decoding_panics_cant_be_shown_and_the_next_one_is_read` | later: step 8: reading pictures is the shell's, and comes with card 2c |
| `mac/src/screens/captain/pictures.rs` `a_path_under_the_users_folder_is_made_whole` | later: step 8: the shell makes the path whole, with card 2c |
| `mac/src/screens/captain/pictures.rs` `of_a_hundred_pictures_the_last_ones_seen_are_held` | `chat/chat_tests.blood` "a chat full of pictures comes to rest, and holds only those near the view". Here a picture is let go as soon as it is far from the view, and not by when it was seen |
| `mac/src/screens/captain/pictures.rs` `a_picture_that_was_let_go_keeps_its_room_and_is_read_again_once_seen` | `chat/chat_tests.blood` "a picture is asked for near the view only, and let go when it leaves or the window hides" |
| `mac/src/screens/captain/pictures.rs` `a_chat_with_more_pictures_than_fit_comes_to_rest` | `chat/chat_tests.blood` "a chat full of pictures comes to rest, and holds only those near the view" |
| `mac/src/screens/captain/pictures.rs` `a_chats_pictures_go_with_it_but_not_those_another_one_names` | `chat/chat_tests.blood` "a picture that two conversations show has its size in both, and only the others go" |
| `mac/src/screens/captain/pictures.rs` `only_the_files_of_the_chat_that_opens_are_looked_at_again` | later: step 8: whether a file changed is looked at with the engine; here a picture is asked for anew once it was let go |

## The chat's screen

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/captain/goldens.rs` `a_board_without_a_captain` | `screens/captain/panel_tests.blood` "a board without a captain says what one is, and starts it, and no minion without it" |
| `mac/src/screens/captain/goldens.rs` `an_agent_that_failed` | later: step 8: needs the engine and its threads |
| `mac/src/screens/captain/goldens.rs` `a_conversation` | `scripts/drive/cases/chat/select.txt`, `scripts/drive/cases/chat/looks.txt` |
| `mac/src/screens/captain/goldens.rs` `a_chat_loading` | later: step 8: needs the engine and its threads |
| `mac/src/screens/captain/goldens.rs` `a_chat_without_messages` | `chat/chat_tests.blood` "a chat without messages says so" |
| `mac/src/screens/captain/goldens.rs` `a_thread_that_is_gone` | later: step 8: needs the engine and its threads |
| `mac/src/screens/captain/goldens.rs` `a_chat_that_cant_be_loaded` | later: step 8: needs the engine and its threads |
| `mac/src/screens/captain/goldens.rs` `a_message_not_sent` | later: step 8: needs the engine and its threads |
| `mac/src/screens/captain/goldens.rs` `messages_in_the_queue` | later: step 8: needs the engine and its threads |
| `mac/src/screens/captain/goldens.rs` `a_mistake_with_a_way_out` | later: step 8: needs the engine and its threads |
| `mac/src/screens/captain/goldens.rs` `a_question` | `scripts/drive/cases/chat/looks.txt` |
| `mac/src/screens/captain/goldens.rs` `an_approval` | later: step 8: approvals |
| `mac/src/screens/captain/goldens.rs` `a_secret` | later: step 8: secrets |
| `mac/src/screens/captain/goldens.rs` `a_question_set_aside` | `chat/chat_tests.blood` "a question is answered with a choice, with words of one's own, or set aside" |
| `mac/src/screens/captain/goldens.rs` `a_nearly_full_conversation` | later: step 8: the panel round the chat isn't in this screen |
| `mac/src/screens/captain/goldens.rs` `a_nearly_full_conversation_with_its_digest` | later: step 8: the panel round the chat isn't in this screen |
| `mac/src/screens/captain/goldens.rs` `the_card_over_a_pull_requests_link` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/tests.rs` `a_chat_opens_at_its_end_and_follows_it` | `chat/chat_tests.blood` "two thousand messages: opened at the end, up to the first and back, with only what is near laid out", "new text keeps the view at the end only if it was there" |
| `mac/src/screens/captain/tests.rs` `a_reader_away_from_the_end_stays_where_they_are` | `chat/chat_tests.blood` "new text keeps the view at the end only if it was there", "whoever reads further up stays there while an answer above a sent message gets new parts" |
| `mac/src/screens/captain/tests.rs` `scrolling_to_the_top_builds_earlier_messages_and_keeps_the_place` | `chat/chat_tests.blood` "older messages load above without moving what is on screen, and once each time" |
| `mac/src/screens/captain/tests.rs` `two_chats_with_the_same_ids_share_no_row` | `chat/chat_tests.blood` "two chats with items of the same names share nothing" |
| `mac/src/screens/captain/tests.rs` `a_tick_with_nothing_new_builds_nothing` | `chat/chat_tests.blood` "nothing is drawn while nothing happens, and a hidden window lays out nothing" |
| `mac/src/screens/captain/tests.rs` `two_thousand_messages_open_without_a_hitch` | `chat/chat_tests.blood` "two thousand messages: opened at the end, up to the first and back, with only what is near laid out". Its times are measured by card 3c |
| `mac/src/screens/captain/tests.rs` `long_chats_keep_up_with_what_is_written` | `chat/chat_tests.blood` "a word costs the same at the end of a long answer as at its start" |
| `mac/src/screens/captain/tests.rs` `a_message_says_that_it_was_not_sent` | `mac/chats_tests.blood` "a message with a picture comes back whole when it can't go, and an answer to a secret is sent hidden", `engine/doing_tests.blood` "whatever the user asks for that ends as a dry run is refused, unless the board has changed" |
| `mac/src/screens/captain/tests.rs` `stopping_and_the_queue_say_that_nothing_happened` | not covered: no engine of ours only says what it would do. What the buttons do: `chat/queued_tests.blood` "Steer, Send now and Take back are reached with Tab, once each, and only for the user's own message" |
| `mac/src/screens/captain/tests.rs` `a_model_that_was_not_changed_goes_back` | `mac/models_tests.blood` "a picked model and level show at once, go to the engine once, and go back when T3 Code won't have them" |
| `mac/src/screens/captain/tests.rs` `each_kind_of_request_is_answered_by_keyboard_and_not_sent` | `chat/chat_tests.blood` "a question is answered, or set aside, from the keyboard". That a dry run sends nothing, approvals and secrets are step 8's |
| `mac/src/screens/captain/tests.rs` `a_captain_starts_a_minion_starts_and_a_lost_chat_starts_again_only_when_live` | `screens/captain/panel_tests.blood` "a board with no project leads to its settings, and one in Rex gets new panes only", `screens/captain/panel_tests.blood` "why no captain started stands at the button, and one that may have started is looked for first", `engine/doing_tests.blood` "whatever the user asks for that ends as a dry run is refused, unless the board has changed" |
| `mac/src/screens/captain/tests.rs` `a_captain_and_a_minion_are_removed_and_a_dry_run_says_the_pane_stays` | `engine/seats_tests.blood` "a pane whose captain is taken off the board goes on without Clawban, and its token ends", `engine/doing_tests.blood` "taking the agent off a card lets go of a pane and leaves a thread be" |
| `mac/src/screens/captain/tests.rs` `a_draft_goes_to_the_new_thread_unless_something_is_there` | `mac/panel_tests.blood` "whoever comes to a seat or a card has in the box what was half written to the one before, and nothing goes out by itself". Where something is in the box already the words are added to it |
| `mac/src/screens/captain/tests.rs` `a_draft_outlives_another_tab_and_another_theme` | `chat/chat_tests.blood` "Return sends, a line break doesn't, and each conversation keeps its own draft" |
| `mac/src/screens/captain/tests.rs` `an_agents_chat_opens_in_the_panel_and_the_captain_comes_back` | `chat/chat_tests.blood` "Return sends, a line break doesn't, and each conversation keeps its own draft". The panel is step 8's |
| `mac/src/screens/captain/tests.rs` `a_failed_reading_keeps_what_was_read_and_a_lost_thread_says_so` | `mac/panel_tests.blood` "a chat that can't be read says why, and is read again when the user asks", `screens/captain/seat_tests.blood` "whoever is gone is replaced without notes, at the user's press and only while they are gone" |
| `mac/src/screens/captain/tests.rs` `a_sent_message_goes_once_the_thread_has_it` | `chat/sync_tests.blood` "a message that was sent shows once, whether the page has it before the answer or after" |
| `mac/src/screens/captain/tests.rs` `a_queued_message_goes_from_the_chat_once_t3_lists_it` | `chat/sync_tests.blood` "a message that was sent shows once, whether the page has it before the answer or after", `mac/chats_tests.blood` "a message that waits for the end of the turn shows once and says so, and the same again is another one" |
| `mac/src/screens/captain/tests.rs` `escape_closes_the_panel_and_dragging_its_edge_is_remembered` | `screens/captain/panel_tests.blood` "its edge makes it wider to the left, from 300 points to three quarters of the room". Escape in the chat's box is step 8's, in `mac` |
| `mac/src/screens/captain/tests.rs` `every_control_of_the_panel_has_a_name_and_the_keyboard_gets_to_it` | `screens/captain/panel_tests.blood` "the bar has the captain's state, the tabs with what waits, and Close, and all is reached with Tab" |
| `mac/src/screens/captain/tests.rs` `a_card_named_from_elsewhere_goes_in_at_the_caret` | later: step 8: cards are named from the board, which is another screen |
| `mac/src/screens/captain/tests.rs` `a_ticket_no_card_has_is_linked_when_linear_lists_its_team` | later: step 8: Linear's teams |
| `mac/src/screens/captain/tests.rs` `command_return_steers_only_while_a_turn_runs` | later: step 8: steering a turn needs the engine |
| `mac/src/screens/captain/tests/mentions.rs` `an_at_and_a_slash_list_these_in_this_order` | `chat/chat_tests.blood` "an @ lists cards over the box, and puts in a link" and "a / lists the skills where the agent works, and each conversation its own" |
| `mac/src/screens/captain/tests/mentions.rs` `a_redraw_looks_for_no_card_again` | not covered: there is nothing kept that could be stale. Cards are looked for when something is typed (`Screen.update`), and a frame has no way to do it |
| `mac/src/screens/captain/tests/mentions.rs` `a_redraw_looks_for_no_skill_again` | `kit/composer/offers_tests.blood` "the light goes round, and stays with its skill when others come": what is listed is kept, and only typing, a key or other skills look again |
| `mac/src/screens/captain/tests/panels.rs` `an_agents_chat_takes_the_place_of_its_card` | `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate". Which board and card show is step 8's, in `mac` |
| `mac/src/screens/captain/tests/panels.rs` `the_captain_comes_back_whatever_ends_the_agents_chat` | `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate" |
| `mac/src/screens/captain/tests/panels.rs` `a_card_without_a_thread_has_no_chat` | `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate" |
| `mac/src/screens/captain/tests/panels.rs` `a_panel_is_open_for_each_board_by_itself` | `mac/panel_tests.blood` "each board has its panel as it was left, also the next time, and shows none before its page came" |
| `mac/src/screens/captain/tests/panels.rs` `an_at_sign_finds_a_card_by_whatever_it_is_known_by` | `chat/chat_tests.blood` "an @ lists cards over the box, and puts in a link" for its number and its title in any order. By branch or pull request is step 8's |
| `mac/src/screens/captain/tests/panels.rs` `an_at_sign_finds_a_card_by_its_pull_requests_title` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/tests/panels.rs` `a_picture_and_files_are_attached_and_words_are_not` | `mac/chats_tests.blood` "files that were picked, dropped or pasted are copied for the chat that asked, and come back with a message that was refused". For a pasted picture: `chat/chat_tests.blood` "a pasted picture shows over the box, and its file goes when it is taken off" |
| `mac/src/screens/captain/tests/panels.rs` `a_message_that_failed_comes_back_each_time_and_says_why` | `mac/chats_tests.blood` "a message with a picture comes back whole when it can't go, and an answer to a secret is sent hidden", `mac/panel_tests.blood` "an agent whose thread is gone is replaced from its chat, and the new one hears what the box had" |
| `mac/src/screens/captain/tests/panels.rs` `a_new_captain_gets_what_the_lost_one_did_not` | `mac/panel_tests.blood` "whoever comes to a seat or a card has in the box what was half written to the one before, and nothing goes out by itself", `screens/captain/seat_tests.blood` "whoever is gone is replaced without notes, at the user's press and only while they are gone". Nothing goes out by itself: the user sends the words |
| `mac/src/screens/captain/tests/panels.rs` `a_pull_request_in_a_message_says_its_state` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/tests/panels.rs` `a_video_in_a_message_shows_its_still_length_and_size_once_it_was_read` | later: step 8: stills of videos |
| `mac/src/screens/captain/tests/panels.rs` `a_picture_is_read_when_it_comes_on_screen_and_goes_with_its_chat` | `chat/chat_tests.blood` "a picture is asked for near the view only, and let go when it leaves or the window hides" |
| `mac/src/screens/captain/tests/panels.rs` `pressing_a_video_opens_its_file_or_its_page` | `chat/chat_tests.blood` "a picture or a video opens with a press" |
| `mac/src/screens/captain/tests/panels.rs` `in_the_shipping_yard_the_chat_leaves_its_bar_to_the_yard` | `mac/yard_tests.blood` "the list switches the chat: a mission's, an agent's, the message board's, and the board's own again" |
| `mac/src/screens/captain/tests/panels.rs` `whatever_unfolds_does_from_the_keyboard` | `chat/chat_tests.blood` "what folds does so from the keyboard" |
| `mac/src/screens/captain/tests/panels.rs` `a_chat_offers_the_skills_and_the_threads_that_t3_has` | `mac/offers_tests.blood` "a / lists what the agent of the open chat has where it works, read once for each place". later: step 8: a thread to pick |
| `mac/src/screens/captain/tests/panels.rs` `clicking_chat_from_a_card_opens_the_chat_even_after_inbox_or_canvas` | `mac/panel_tests.blood` "the way back from an agent's chat leads to the captain, whichever tab was open, and the yard leaves the tab as it was"; `screens/captain/panel_tests.blood` "a card's agent takes the captain's place until the user goes back or it is gone, and so does a mission's mate" |
| `mac/src/screens/captain/header.rs` `the_status_line_shows_only_when_there_is_more_than_a_healthy_captain` | `screens/captain/panel_tests.blood` "the bar has the captain's state, the tabs with what waits, and Close, and all is reached with Tab" for the minion. How full the chat is comes with the rest of step 8 |
| `mac/src/screens/captain/header.rs` `the_inbox_tab_counts_what_waits` | `screens/captain/panel_tests.blood` "the bar has the captain's state, the tabs with what waits, and Close, and all is reached with Tab" |
| `mac/src/screens/captain/composer.rs` `a_long_form_and_an_open_inbox_fit_in_the_panel` | later: step 8: the panel round the chat isn't in this screen |

## What needs the engine

| Rust test | Blood |
| --- | --- |
| `mac/src/screens/captain/debug.rs` `the_inboxs_state_is_in_it_and_that_it_was_never_digested` | `engine/debug_tests.blood` "a debug text has the coordinators, the inbox and what waits, and no secret, also not in a message that wasn't sent" |
| `mac/src/screens/captain/debug.rs` `it_says_how_full_the_captains_session_is_and_who_wrote_its_digest` | `mac/panel_tests.blood` "the board's debug text is read once, copied with the end of the open chat, and one that can't be read is said"; `engine/debug_tests.blood` "a debug text has the coordinators, the inbox and what waits, and no secret, also not in a message that wasn't sent" |
| `mac/src/screens/captain/debug.rs` `a_board_in_rex_says_how_clawban_hears_of_it` | not covered: the text says how each service does, Rex too, and not by which way its news come |
| `mac/src/screens/captain/debug.rs` `it_says_how_full_the_mates_of_open_missions_are` | `mac/panel_tests.blood` "the board's debug text is read once, copied with the end of the open chat, and one that can't be read is said" |
| `mac/src/screens/captain/debug.rs` `it_lists_the_pull_request_events_it_is_given` | `engine/debug_tests.blood` "the log says of each event about a pull request how its message stands, and a line that was taken back never arrived" |
| `mac/src/screens/captain/debug.rs` `the_log_keeps_the_newest_events` | `engine/debug_tests.blood` "the newest 300 events are kept, and no secret of theirs is in the text" |
| `mac/src/screens/captain/debug.rs` `a_long_text_is_one_short_line` | `engine/debug_tests.blood` "a debug text has the coordinators, the inbox and what waits, and no secret, also not in a message that wasn't sent" |
| `mac/src/screens/captain/debug.rs` `it_lists_what_is_owed_and_what_was_given_up_on` | `engine/debug_tests.blood` "a debug text has the coordinators, the inbox and what waits, and no secret, also not in a message that wasn't sent"; `engine/debug_tests.blood` "the log says of each event about a pull request how its message stands, and a line that was taken back never arrived" |
| `mac/src/screens/captain/debug.rs` `it_says_when_nothing_is_owed` | `engine/debug_tests.blood` "the log says of each event about a pull request how its message stands, and a line that was taken back never arrived" |
| `mac/src/screens/captain/model.rs` `a_hidden_model_is_listed_only_while_it_is_used` | `screens/pick/models_tests.blood` "every model has a row, and a chosen one that T3 doesn't list any more comes first" |
| `mac/src/screens/captain/model.rs` `a_model_t3_no_longer_lists_is_named_on_top` | `screens/pick/models_tests.blood` "every model has a row, and a chosen one that T3 doesn't list any more comes first" |
| `mac/src/screens/captain/model.rs` `picking_a_level_changes_only_that` | `screens/pick/models_tests.blood` "how hard a model thinks is what was set, else its own default, and only that changes" |
| `mac/src/screens/captain/picker.rs` `a_project_t3_cant_list_says_why` | `screens/captain/seat_tests.blood` "a captain is picked from the project's threads, unless the board got another one meanwhile" |
| `mac/src/screens/captain/pressure.rs` `the_ratio_says_how_it_was_counted` | `screens/captain/seat_tests.blood` "how full a chat is, in words" |
| `mac/src/screens/captain/pressure.rs` `a_digest_says_who_wrote_it_when_and_where` | not covered: the panel doesn't show the handoff. Whether it will do is the engine's to say, when the user presses Replace: `crew/handoff_tests.blood` |
| `mac/src/screens/captain/pressure.rs` `a_new_session_is_told_of_with_what_became_of_the_old_one` | later: step 8: how full a conversation is |
| `mac/src/screens/captain/pull_card.rs` `it_opens_once_the_pointer_rested_on_a_link` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/pull_card.rs` `another_links_card_opens_sooner` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/pull_card.rs` `it_closes_a_moment_after_the_pointer_left` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/pull_card.rs` `it_stays_while_the_pointer_is_on_it` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/recovery.rs` `a_missing_workspace_says_which_branch_and_path` | `mac/panel_tests.blood` "an agent whose thread is gone is replaced from its chat, and the new one hears what the box had", `screens/captain/seat_tests.blood` "whoever is gone is replaced without notes, at the user's press and only while they are gone". T3 Code's own words, with branch and path, are quoted as they are |
| `mac/src/screens/captain/recovery.rs` `a_missing_thread_is_told_from_the_rest` | `engine/reviewing_tests.blood` "a lost chat starts again only when T3 itself says that its thread is gone", `crew/upkeep_tests.blood` "a thread is gone once T3 said so twice, later when it knows none of them, and nobody new is started" |
| `mac/src/screens/captain/recovery.rs` `the_words_fit_the_role_and_the_draft` | `mac/panel_tests.blood` "an agent whose thread is gone is replaced from its chat, and the new one hears what the box had", `screens/captain/seat_tests.blood` "whoever is gone is replaced without notes, at the user's press and only while they are gone". T3 Code's own words, with branch and path, are quoted as they are |
| `mac/src/screens/captain/source.rs` `a_t3_that_isnt_here_is_told_once` | later: step 8: reading a thread is the engine's |
| `mac/src/screens/captain/source.rs` `what_was_said_is_still_there_after_a_read_that_failed_halfway` | later: step 8: reading a thread is the engine's |
| `mac/src/screens/captain/source.rs` `a_registered_token_in_a_t3_thread_is_shown_masked` | `t3/chat_tests.blood` "what an agent is given and gives is cut, and secrets go before that" |
| `mac/src/screens/captain/source.rs` `a_registered_token_in_a_rex_pane_is_shown_masked` | `rex/chat_tests.blood` "a transcript is read as it grows, without secrets, and afresh when it was written anew" |
| `mac/src/screens/captain/source.rs` `a_look_that_finds_nothing_new_tells_the_window_nothing` | later: step 8: reading a thread is the engine's |
| `mac/src/screens/captain/source.rs` `a_look_that_panics_is_told_once_and_the_next_one_reads_the_chat` | later: step 8: reading a thread is the engine's |
| `mac/src/screens/captain/source.rs` `a_window_that_cannot_be_seen_reads_nothing_and_once_when_it_can` | later: step 8: reading a thread is the engine's |
| `mac/src/screens/captain/tests/drafts.rs` `a_message_to_the_captain_of_a_deleted_board_holds_no_update_back` | not covered: an update goes in only when the user presses for it, and what is typed outlives that: `mac/panel_tests.blood` "after a restart, too, what was written to a captain goes along to the next one" |
| `mac/src/screens/captain/tests/drafts.rs` `a_message_to_the_captain_of_a_living_board_holds_an_update_back` | not covered: an update goes in only when the user presses for it, and what is typed outlives that: `mac/panel_tests.blood` "after a restart, too, what was written to a captain goes along to the next one" |
| `mac/src/screens/captain/tests/drafts.rs` `a_message_to_a_captain_who_was_removed_holds_no_update_back` | not covered: an update goes in only when the user presses for it, and what is typed outlives that: `mac/panel_tests.blood` "after a restart, too, what was written to a captain goes along to the next one" |
| `mac/src/screens/captain/tests/drafts.rs` `a_message_holds_an_update_back_all_the_while_its_captain_is_replaced` | not covered: an update goes in only when the user presses for it, and what is typed outlives that: `mac/panel_tests.blood` "after a restart, too, what was written to a captain goes along to the next one" |
| `mac/src/screens/captain/tests/drafts.rs` `a_message_in_a_review_goes_with_its_thread_or_the_review_mode` | not covered: an update goes in only when the user presses for it, and what is typed outlives that: `mac/panel_tests.blood` "after a restart, too, what was written to a captain goes along to the next one" |
| `mac/src/screens/captain/tests/drafts.rs` `a_message_to_an_agent_lives_as_long_as_its_card_has_it` | not covered: an update goes in only when the user presses for it, and what is typed outlives that: `mac/panel_tests.blood` "after a restart, too, what was written to a captain goes along to the next one" |
| `mac/src/screens/captain/tests/note.rs` `the_captain_hears_the_missions_open_decisions_with_or_without_a_minion` | `engine/real_missions_tests.blood` "what goes along with the user's words is told apart from them, holds no secret, and settles nothing by itself" |
| `mac/src/screens/captain/tests/pressure.rs` `the_gauge_shows_only_when_a_conversation_is_nearly_full` | `screens/captain/seat_tests.blood` "how full a chat is, in words" |
| `mac/src/screens/captain/tests/pressure.rs` `the_panel_is_used_from_the_keyboard_and_a_dry_run_says_what_it_would_do` | later: step 8: how full a conversation is |
| `mac/src/screens/captain/tests/pressure.rs` `a_session_that_was_asked_is_waited_for_until_its_digest_is_there` | `screens/captain/seat_tests.blood` "a full chat warns in the line, and its captain is replaced once, by whoever is there then". The engine says that it asked, and the user tries again |
| `mac/src/screens/captain/tests/pressure.rs` `what_came_of_it_is_said_and_a_draft_goes_to_the_new_session` | later: step 8: how full a conversation is |
| `mac/src/screens/captain/tests/pull_card.rs` `a_card_opens_over_a_link_and_closes_after_the_pointer_left` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/tests/pull_card.rs` `it_stays_while_the_pointer_is_on_it` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/tests/pull_card.rs` `it_goes_with_the_link_and_with_the_chat` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/tests/pull_card.rs` `the_scene_has_its_card_where_the_pointer_opens_it` | later: step 8: what is known of a pull request comes from the engine |
| `mac/src/screens/captain/tests/readers.rs` `a_message_reaches_its_own_chat_and_closing_one_ends_only_its_reader` | `mac/panel_tests.blood` "a message goes to whoever the panel shows, and what was typed stays with its chat" |
| `mac/src/screens/captain/tests/readers.rs` `a_chat_that_comes_on_show_in_a_hidden_window_is_read_once_it_can_be_seen` | later: step 8: reading a thread is the engine's |
| `mac/src/screens/captain/tests/readers.rs` `each_chat_on_show_starts_a_reader_of_its_own` | later: step 8: reading a thread is the engine's |
| `mac/src/screens/captain/tests/review.rs` `a_pull_requests_chat_and_a_buddys_are_found_on_their_board` | later: step 8: the chat of a review |
| `mac/src/screens/captain/tests/review.rs` `a_review_boards_chat_starts_again_as_its_screen_says` | `screens/review/beside_tests.blood` "a chat whose thread is gone starts again at the user's press, with the message that couldn't be sent", `mac/pulls_tests.blood` "a chat whose thread is gone starts again with what is in its box, and the rest goes along" |
| `mac/src/screens/captain/tests/review.rs` `why_a_chat_cannot_start_again_is_told_and_nothing_is_lost` | `engine/reviewing_tests.blood` "a lost chat starts again only when T3 itself says that its thread is gone", `mac/pulls_tests.blood` "a question of the user's whose chat starts while they are elsewhere goes out once or is there again, and never both" |
| `mac/src/screens/captain/tests/review.rs` `words_can_be_put_in_the_message_of_any_chat` | later: step 8: the chat of a review |
| `mac/src/screens/captain/tests/review.rs` `a_dry_run_lists_what_the_chat_would_have_done` | later: step 8: the chat of a review |
