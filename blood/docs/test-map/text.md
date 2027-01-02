# Text and the message box

Every table in the Blood tests has the Rust cases, so one Blood test often stands for many Rust ones.

## Markdown

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/markdown/tests/blocks.rs` `plain_text_is_one_paragraph` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `paragraphs_split_on_blank_lines` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `headings` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `nested_bullets` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `a_tab_nests` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `numbered_list` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `lines_after_an_item_fold_into_it` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `a_blank_line_between_items_keeps_one_list` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `fenced_code` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `an_unclosed_fence_is_still_code` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `quote` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `rules` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `a_bold_line_is_not_a_list` | `kit/text/blocks_tests.blood` "blocks" |
| `clawban-kit/src/markdown/tests/blocks.rs` `a_realistic_message` | `kit/text/blocks_tests.blood` "a realistic message" |
| `clawban-kit/src/markdown/tests/blocks.rs` `the_start_of_a_message_never_breaks_it` | `kit/text/blocks_tests.blood` "no part of a message breaks it" |
| `clawban-kit/src/markdown/tests/table.rs` `basic_table` | `kit/text/blocks_tests.blood` "tables" |
| `clawban-kit/src/markdown/tests/table.rs` `alignment_and_optional_outer_pipes` | `kit/text/blocks_tests.blood` "tables" |
| `clawban-kit/src/markdown/tests/table.rs` `escaped_pipe` | `kit/text/blocks_tests.blood` "tables" |
| `clawban-kit/src/markdown/tests/table.rs` `ragged_rows_are_padded_or_cut` | `kit/text/blocks_tests.blood` "tables" |
| `clawban-kit/src/markdown/tests/table.rs` `a_paragraph_with_pipes_stays_text` | `kit/text/blocks_tests.blood` "tables" |
| `clawban-kit/src/markdown/tests/table.rs` `a_header_still_arriving_stays_text_until_its_dashes` | `kit/text/blocks_tests.blood` "tables" |
| `clawban-kit/src/markdown/tests/table.rs` `a_table_between_paragraphs` | `kit/text/blocks_tests.blood` "tables" |
| `clawban-kit/src/markdown/tests/table.rs` `widths_of_columns` | `kit/text/blocks_tests.blood` "widths of columns" |
| `clawban-kit/src/markdown/tests/inline.rs` `bold_italics_and_struck_text` | `kit/text/inline_tests.blood` "styles, code, escapes and links" |
| `clawban-kit/src/markdown/tests/inline.rs` `styles_nest` | `kit/text/inline_tests.blood` "styles, code, escapes and links" |
| `clawban-kit/src/markdown/tests/inline.rs` `marks_that_pair_with_nothing_stay` | `kit/text/inline_tests.blood` "marks that pair with nothing stay" |
| `clawban-kit/src/markdown/tests/inline.rs` `code_is_not_read_any_further` | `kit/text/inline_tests.blood` "styles, code, escapes and links" |
| `clawban-kit/src/markdown/tests/inline.rs` `escapes_and_entities` | `kit/text/inline_tests.blood` "styles, code, escapes and links" |
| `clawban-kit/src/markdown/tests/inline.rs` `every_kind_of_link` | `kit/text/inline_tests.blood` "styles, code, escapes and links" |
| `clawban-kit/src/markdown/tests/inline.rs` `line_breaks_are_kept` | `kit/text/inline_tests.blood` "styles, code, escapes and links" |
| `clawban-kit/src/markdown/tests/inline.rs` `a_link_can_get_other_words` | `kit/text/inline_tests.blood` "a link can get other words" |
| `clawban-kit/src/markdown/tests/inline.rs` `twenty_thousand_links_get_other_words_at_once` | not covered: Blood gives a span its new words in place, so nothing behind it moves, which is what made Rust slow |
| `clawban-kit/src/markdown/tests/inline.rs` `no_text_breaks_it` | `kit/text/inline_tests.blood` "no part of a line breaks it" |
| `clawban-kit/src/markdown/tests/inline.rs` `a_bare_address_keeps_the_brackets_it_opens` | `kit/text/inline_tests.blood` "a bare address keeps the brackets it opens" |
| `clawban-kit/src/markdown/tests/inline.rs` `two_hundred_thousand_marks_that_open_nothing_stay` | `kit/text/inline_tests.blood` "very many marks that open nothing stay, soon" |
| `clawban-kit/src/markdown/tests/inline.rs` `addresses_in_each_others_brackets_stay_text` | `kit/text/inline_tests.blood` "very many marks that open nothing stay, soon" |
| `clawban-kit/src/markdown/tests/inline.rs` `a_long_address_is_still_a_link` | `kit/text/inline_tests.blood` "a bare address keeps the brackets it opens" |
| `clawban-kit/src/markdown/tests/links.rs` `an_issue_is_linked` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `an_issue_without_a_card_links_when_its_team_is_known` | `kit/text/inline_tests.blood` "teams known from elsewhere, and an issue that isn't Linear's" |
| `clawban-kit/src/markdown/tests/links.rs` `things_that_only_look_like_issues_are_untouched` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `an_issue_with_another_address_opens_the_card` | `kit/text/inline_tests.blood` "teams known from elsewhere, and an issue that isn't Linear's" |
| `clawban-kit/src/markdown/tests/links.rs` `a_plain_number_links_only_when_it_is_the_only_one` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `short_numbers_need_the_word_pr` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `short_numbers_in_a_list_of_prs` | `kit/text/inline_tests.blood` "a board with one repository" |
| `clawban-kit/src/markdown/tests/links.rs` `an_issue_followed_by_its_own_address_is_one_link` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `a_pr_without_a_card_links_only_in_a_board_with_one_repository` | `kit/text/inline_tests.blood` "a board with one repository" |
| `clawban-kit/src/markdown/tests/links.rs` `bare_addresses_of_issues_and_prs_are_shortened` | `kit/text/inline_tests.blood` "bare addresses get short names without any card" |
| `clawban-kit/src/markdown/tests/links.rs` `a_number_with_its_repository_links_the_right_pr` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `fenced_code_is_untouched` | `kit/text/blocks_tests.blood` "blocks". A fence is a block of its own and never goes through the reader that makes links |
| `clawban-kit/src/markdown/tests/links.rs` `code_links_and_addresses_are_untouched` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `text_with_nothing_to_link_is_the_same` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `bold_is_linked_inside` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `branch_names_and_entities_are_untouched` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `several_mentions_in_tables_and_lists` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `bare_app_links_get_names` | `kit/text/inline_tests.blood` "bare addresses get short names without any card" |
| `clawban-kit/src/markdown/tests/links.rs` `an_app_link_in_markdown_is_left_alone` | `kit/text/inline_tests.blood` "bare addresses get short names without any card" |
| `clawban-kit/src/markdown/tests/links.rs` `an_address_with_brackets_is_left_whole` | `kit/text/inline_tests.blood` "mentions of issues and pull requests become links" |
| `clawban-kit/src/markdown/tests/links.rs` `twenty_thousand_pull_requests_in_one_message_are_all_linked` | `kit/text/inline_tests.blood` "a board with one repository" |
| `clawban-kit/src/markdown/tests/links.rs` `two_hundred_thousand_marks_get_no_link` | `kit/text/inline_tests.blood` "very many marks that open nothing stay, soon" |
| `clawban-kit/src/markdown/tests/media.rs` `pictures_alone_and_next_to_text` | `kit/text/blocks_tests.blood` "pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `every_way_to_write_a_path` | `kit/text/blocks_tests.blood` "pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `remote_linked_and_html_pictures` | `kit/text/blocks_tests.blood` "pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `several_pictures_on_a_line_with_text` | `kit/text/blocks_tests.blood` "pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `other_files_code_and_fences_stay_text` | `kit/text/blocks_tests.blood` "other files, code and escaped marks stay text" |
| `clawban-kit/src/markdown/tests/media.rs` `a_video_written_like_a_picture_is_a_player` | `kit/text/blocks_tests.blood` "pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `a_link_to_a_video_keeps_its_text_and_adds_a_player` | `kit/text/blocks_tests.blood` "pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `list_items_and_html_videos` | `kit/text/blocks_tests.blood` "pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `which_files_are_videos` | `kit/text/blocks_tests.blood` "which files are pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `a_picture_in_a_table_cell_is_only_that` | `kit/text/blocks_tests.blood` "pictures and videos" |
| `clawban-kit/src/markdown/tests/media.rs` `two_hundred_thousand_marks_that_show_nothing_stay_text` | `kit/text/blocks_tests.blood` "very many marks that show nothing stay text, soon" |
| `clawban-kit/src/markdown/tests/media.rs` `links_in_each_others_destinations_show_the_innermost` | not covered: differs on purpose. 10,000 links, each in the address of the last, are text here, without the picture in the middle. Rust keeps two maps of the whole text for this; Blood has one limit on how far all marks together look ahead (`text/scan.blood`), far above any real message |
| `clawban-kit/src/markdown/tests/media.rs` `a_path_longer_than_any_is_not_one` | `kit/text/blocks_tests.blood` "which files are pictures and videos" |
| `clawban-kit/src/markdown/tests/footer.rs` `dropped_when_the_text_links_there_already` | `kit/text/inline_tests.blood` "the footer is dropped or becomes a button" |
| `clawban-kit/src/markdown/tests/footer.rs` `dropped_when_it_leads_to_this_chat` | `kit/text/inline_tests.blood` "the footer is dropped or becomes a button" |
| `clawban-kit/src/markdown/tests/footer.rs` `otherwise_becomes_a_button` | `kit/text/inline_tests.blood` "the footer is dropped or becomes a button" |
| `clawban-kit/src/markdown/tests/footer.rs` `other_text_is_untouched` | `kit/text/inline_tests.blood` "the footer is dropped or becomes a button" |
| `clawban-kit/src/markdown/tests/footer.rs` `an_app_link_reads_back_as_it_was_written` | `kit/text/inline_tests.blood` "an app link reads back as it was written" |
| `clawban-kit/src/markdown/scan.rs` `what_lies_ahead_is_looked_at_once` | not covered: it compares Rust's maps of the text with a plain search, and Blood only has the plain search |
| `clawban-kit/src/markdown/scan.rs` `brackets_are_the_ones_found_one_at_a_time` | not covered: it compares Rust's maps of the text with a plain search, and Blood only has the plain search |
| `clawban-kit/src/markdown/scan.rs` `parentheses_are_the_ones_found_one_at_a_time` | not covered: it compares Rust's maps of the text with a plain search, and Blood only has the plain search |

## Text on screen

Rune selects and lays out text itself, so Rust has no tests of that. Blood has, because it is our code here:
`kit/text/select_tests.blood`, `kit/text/lay_tests.blood`, `kit/text/drag_tests.blood` (drags through Blood's own scene, because an
early replay in a window once selected nothing) and `kit/text/sizes_tests.blood` (a word is measured once for each font).

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/chat/tests.rs` `a_run_of_work_unfolds_with_the_keyboard` | `chat/chat_tests.blood` "what folds does so from the keyboard" |
| `clawban-kit/src/chat/tests.rs` `one_step_is_its_own_line` | `chat/chat_tests.blood` "a step that changes keeps its row", "long output shows its start until it is asked for" |
| `clawban-kit/src/chat/tests.rs` `a_link_opens_with_the_keyboard_and_a_pull_request_says_its_state` | `kit/text/lay_tests.blood` "a screen reader finds whole paragraphs, links and buttons, not the pieces they are drawn in"; opened with a key in `scripts/drive/cases/mac/text.txt`. The state of a pull request is step 8's |
| `clawban-kit/src/chat/tests.rs` `the_pointer_on_a_link_is_told_with_the_links_place` | `kit/text/select_tests.blood` "links are found under the pointer" |
| `clawban-kit/src/chat/tests.rs` `a_pull_request_the_app_does_not_know_has_no_state` | `chat/chat_tests.blood` "a pull request's link tells how it stands once the pointer rests on it", `mac/offers_tests.blood` "an issue and a pull request of the board's cards are links in its chat" |
| `clawban-kit/src/chat/tests.rs` `code_is_copied_and_says_so_for_a_moment` | `chat/chat_tests.blood` "code is copied, and says so for a moment" and `scripts/drive/cases/mac/text.txt` |
| `clawban-kit/src/chat/tests.rs` `a_long_message_of_the_users_is_cut_until_asked` | `chat/chat_tests.blood` "a long message of the user's is cut short, and code in it is closed" |
| `clawban-kit/src/chat/tests.rs` `a_transcript_names_its_parts_to_a_screen_reader` | `chat/chat_tests.blood` "a transcript says who spoke, what was said with its links, and what a call did" |
| `clawban-kit/src/chat/tests.rs` `questions_are_answered_with_the_keyboard` | `chat/chat_tests.blood` "a question is answered, or set aside, from the keyboard". Several questions at once, and several choices, are step 8's |
| `clawban-kit/src/chat/tests.rs` `a_typed_answer_takes_the_place_of_a_single_choice` | `chat/chat_tests.blood` "a question is answered with a choice, with words of one's own, or set aside", "a question is answered, or set aside, from the keyboard" |
| `clawban-kit/src/chat/tests.rs` `a_note_goes_with_a_decline_and_not_with_an_approval` | `kit/forms/form_tests.blood` "a reason goes out with the option that is pressed, and never by itself", `chat/sync_tests.blood` "an approval is answered by what is picked alone, and what is typed goes with it as the reason". `t3/answers.blood` sends it only with a decline |
| `clawban-kit/src/chat/tests.rs` `the_main_approval_is_the_last_button` | `t3/answers_tests.blood` "what can be picked, with those that accept first". It is a list here, not a row of buttons |
| `clawban-kit/src/chat/tests.rs` `a_secret_is_never_shown_and_is_gone_once_sent` | `chat/sync_tests.blood` "the answer to a secret is never shown, said or put back", `scripts/parts/parts_tests.blood` "a secret is typed in full and never drawn or said" |
| `clawban-kit/src/chat/tests.rs` `a_secret_can_be_declined_and_its_page_opened` | later: step 8: open. shown in part. That a secret can be declined is: `kit/forms/form_tests.blood` "a secret is declined by its own button alone, with or without words in the field, which are gone then", `mac/chats_tests.blood` "a secret that is declined in a chat reaches the engine without a word of what was typed". That its page opens isn't: the button is in `chat/view.blood`, and no test names it |
| `clawban-kit/src/chat/tests.rs` `what_only_t3_can_answer_leads_there` | `screens/bridge/forms_tests.blood` "what can't be answered here says where, and never that nothing waits" |
| `clawban-kit/src/chat/tests.rs` `a_form_can_be_set_aside_for_a_message` | `chat/chat_tests.blood` "a question is answered, or set aside, from the keyboard" |
| `clawban-kit/src/chat/tests.rs` `a_rows_version_changes_with_what_of_the_state_it_shows` | `chat/chat_tests.blood` "a step that changes keeps its row" for what is in it. What is folded or was copied isn't in a row's version here: "what folds does so from the keyboard" and "code is copied, and says so for a moment" look at what is shown |

## The message box

Blood has two tests that Rust needs none of, because the text is AppKit's and the draft Blood's: "what the box said before an
edit reached it is old", and "a new line in place of what is selected, and undo has nothing after a send".

The case `scripts/drive/cases/mac/write.txt` plays the box in a window that only believes it has the keyboard. It shows what
the box does once a key has reached it, and that no key is lost when the focus moves into the box. It doesn't prove real focus,
plain keys on their way through AppKit, or macOS's text input (dead keys, input methods). `accent.txt` and `accent-long.txt`
beside it are for those, except for input methods. `accent-long` was played once and passed; `accent` has not been.

`scripts/drive/box_tests.sh` runs the box (`shell/native/composer.m`) and the event queue (`shell/native/app.m`) without a
window on the screen, with keys that wait together: Return, Shift-Return, Tab, pasting, and letters behind a press that moves
the keyboard into the box. It also covers signs in dropped text, and a theme change under a half-written draft. The loop and
Blood's answers are played there, so "a click on Send in the same turn as a letter comes after the letter" in
`shell/boxes_tests.blood` covers the loop's own order.

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/composer/tests.rs` `a_fence_opens_a_block_with_its_closing_fence` | `kit/composer/draft_tests.blood` "what a new line does" |
| `clawban-kit/src/composer/tests.rs` `a_fence_may_have_a_language_and_text_before_it` | `kit/composer/draft_tests.blood` "what a new line does" |
| `clawban-kit/src/composer/tests.rs` `a_closing_fence_is_not_opened_again` | `kit/composer/draft_tests.blood` "what a new line does" |
| `clawban-kit/src/composer/tests.rs` `nothing_special_happens_inside_a_code_block` | `kit/composer/draft_tests.blood` "what a new line does" |
| `clawban-kit/src/composer/tests.rs` `a_bullet_goes_on_and_an_empty_one_ends_the_list` | `kit/composer/draft_tests.blood` "what a new line does" |
| `clawban-kit/src/composer/tests.rs` `a_numbered_list_counts` | `kit/composer/draft_tests.blood` "what a new line does" |
| `clawban-kit/src/composer/tests.rs` `a_plain_line_has_nothing_special` | `kit/composer/draft_tests.blood` "what a new line does" |
| `clawban-kit/src/composer/tests.rs` `a_draft_with_every_look_comes_back_as_it_was` | `kit/composer/draft_tests.blood` "looks and code blocks" |
| `clawban-kit/src/composer/tests.rs` `a_code_block_is_one_box` | `kit/composer/draft_tests.blood` "looks and code blocks" |
| `clawban-kit/src/composer/tests.rs` `only_the_marker_of_a_first_line_has_the_accent` | `kit/composer/draft_tests.blood` "looks and code blocks" |
| `clawban-kit/src/composer/tests.rs` `links_to_cards_missions_and_captains_are_pills_and_others_are_text` | `kit/composer/draft_tests.blood` "links to cards, missions and captains are pills, and others are text" |
| `clawban-kit/src/composer/tests.rs` `a_long_label_is_cut_and_its_link_is_not` | `kit/composer/draft_tests.blood` "a long label is cut and its link is not" |
| `clawban-kit/src/composer/tests.rs` `the_caret_is_told_in_markdown` | `kit/composer/box_tests.blood` "the caret is told in markdown" |
| `clawban-kit/src/composer/tests.rs` `what_was_typed_after_an_at_sign_becomes_the_mention` | `kit/composer/box_tests.blood` "pills: pasted, completed, deleted and sent as links" |
| `clawban-kit/src/composer/tests.rs` `return_sends_and_with_shift_starts_a_line` | `kit/composer/box_tests.blood` "return sends, with shift it starts a line, and command-shift-return steers". Which key is which is in `shell/native/composer.m` |
| `clawban-kit/src/composer/tests.rs` `command_shift_return_steers` | `kit/composer/box_tests.blood` "return sends, with shift it starts a line, and command-shift-return steers". Which key is which is in `shell/native/composer.m` |
| `clawban-kit/src/composer/tests.rs` `a_list_over_the_box_has_its_keys_first` | `kit/composer/box_tests.blood` "a list over the box has its keys first" |
| `clawban-kit/src/composer/tests.rs` `a_pill_goes_in_one_press_and_pasted_links_become_pills` | `kit/composer/box_tests.blood` "pills: pasted, completed, deleted and sent as links". A pill is one character to AppKit, so one press deletes it |
| `clawban-kit/src/composer/tests.rs` `files_are_shown_opened_and_removed` | `chat/chat_tests.blood` "attached files show by name while they are copied and after, and go with the message once all are there" and "a file that is taken out isn't sent, one that can't be copied is said, and there are ten at most". They have buttons by name and nothing opens them |
| `clawban-kit/src/composer/tests.rs` `files_dropped_on_the_box_go_to_the_app` | `scripts/drive/box_tests.m` "files that are dropped come as paths, and not as text", `kit/composer/box_tests.blood` "files over the box light it up, and a plain box gets their paths as text" |
| `clawban-kit/src/composer/tests.rs` `every_part_of_the_box_is_reached_with_the_keyboard` | `kit/composer/box_tests.blood` "Tab goes from the box over its buttons and back" |
