# What the Rust tests of text and the message box check, and where Blood checks it

Rust paths are from `rust/crates/clawban-kit/src/`, Blood ones from `blood/kit/`. Every table in the Blood tests has the
Rust cases, so one Blood test often stands for a whole Rust file.

## Markdown

| Rust test | Blood |
| --- | --- |
| `markdown/tests/blocks.rs`, all 15 | `text/blocks_tests.blood` "blocks", "a realistic message", "no part of a message breaks it" |
| `markdown/tests/table.rs`, all 8 | "tables", "widths of columns" |
| `markdown/tests/inline.rs`: styles, code, escapes, links, line breaks, marks without a pair | `text/inline_tests.blood` "styles, code, escapes and links", "marks that pair with nothing stay" |
| … `a_link_can_get_other_words`, `twenty_thousand_links_get_other_words_at_once` | "a link can get other words". The many-links case has no test of its own: Blood gives a span its new words in place, so nothing moves the ones after it, which is what made Rust slow |
| … `no_text_breaks_it`, `a_bare_address_keeps_the_brackets_it_opens`, `a_long_address_is_still_a_link` | "no part of a line breaks it", "a bare address keeps the brackets it opens" |
| … `two_hundred_thousand_marks_that_open_nothing_stay`, `addresses_in_each_others_brackets_stay_text` | "very many marks that open nothing stay, soon" |
| `markdown/tests/links.rs`, all 22 | "mentions of issues and pull requests become links", "a board with one repository", "teams known from elsewhere, and an issue that isn't Linear's", "bare addresses get short names without any card". Rust rewrote the Markdown and read it again; Blood links while it reads, so the tests look at the links and not at new Markdown |
| … `fenced_code_is_untouched` | A fence is a block of its own (`text/blocks_tests.blood`) and never goes through the reader that makes links |
| `markdown/tests/media.rs`, all but the next one | `text/blocks_tests.blood` "pictures and videos", "other files, code and escaped marks stay text", "which files are pictures and videos", "very many marks that show nothing stay text, soon" |
| … `links_in_each_others_destinations_show_the_innermost` | **Differs on purpose.** 10,000 links, each in the address of the last, are text here, without the picture in the middle. Rust keeps two maps of the whole text for this; Blood has one limit on how far all marks together look ahead (`text/scan.blood`), far above any real message |
| `markdown/tests/footer.rs`, all 5 | `text/inline_tests.blood` "the footer is dropped or becomes a button", "an app link reads back as it was written" |
| `markdown/scan.rs`, all 3 | They compare Rust's maps with a plain search. Blood only has the plain search, which the tests above cover |

## Text on screen

| Rust test | Blood |
| --- | --- |
| `chat/tests.rs` `a_link_opens_with_the_keyboard_and_a_pull_request_says_its_state` | A link is a button to Tab and to a screen reader: `text/lay_tests.blood` "a screen reader finds whole paragraphs, links and buttons, not the pieces they are drawn in". The state of a pull request is the chat's card |
| `the_pointer_on_a_link_is_told_with_the_links_place` | `text/select_tests.blood` "links are found under the pointer" |
| `code_is_copied_and_says_so_for_a_moment` | `Paint.copied` draws "Copied"; how long is the chat's card |
| The other 14 | The chat screen's and its forms': step 8 |

Rune selects and lays out text itself, so Rust has no tests of that. Blood has them because it is our code here:
`text/select_tests.blood` (drags, clicks, shift-click, select all, a right click, sideways scrolling, emoji) and
`text/lay_tests.blood` (text that runs from right to left).

## The message box

| Rust test in `composer/tests.rs` | Blood |
| --- | --- |
| The 7 about new lines, `a_fence_opens_…` to `a_plain_line_has_nothing_special` | `composer/draft_tests.blood` "what a new line does". The case "inside a character" can't happen: AppKit's caret is between characters |
| `a_draft_with_every_look_comes_back_as_it_was`, `a_code_block_is_one_box`, `only_the_marker_of_a_first_line_has_the_accent` | "looks and code blocks" |
| `links_to_cards_missions_and_captains_are_pills_…`, `a_long_label_is_cut_and_its_link_is_not` | the tests of the same names |
| `the_caret_is_told_in_markdown`, `what_was_typed_after_an_at_sign_becomes_the_mention` | `composer/box_tests.blood` "the caret is told in markdown", "pills: pasted, completed, deleted and sent as links" |
| `return_sends_…`, `command_shift_return_steers` | "return sends, with shift it starts a line, and command-shift-return steers". Which key is which is in `shell/native/composer.m` |
| `a_list_over_the_box_has_its_keys_first` | "a list over the box has its keys first" |
| `a_pill_goes_in_one_press_and_pasted_links_become_pills` | "pills: …". A pill is one character to AppKit, so one press deletes it |
| `every_part_of_the_box_is_reached_with_the_keyboard` | "Tab goes from the box over its buttons and back" |
| `files_are_shown_opened_and_removed`, `files_dropped_on_the_box_go_to_the_app` | Attachments: step 8. `Draft.dropping` already draws the frame |

New, because the text is AppKit's and the draft Blood's: "what the box said before an edit reached it is old", and "a new
line in place of what is selected, and undo has nothing after a send".

Not from Rust: `text/drag_tests.blood` drags through Blood's own scene twelve times, also after the message moved and with no
frame between the press and the release, because an early replay in a window once selected nothing.
`text/sizes_tests.blood` is new too: a word is measured once for each font, not again each time a message is laid out.
