# The web view

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/webview/canvas_html.rs` `the_policy_is_there_once_and_first_whatever_the_page` | `kit/webview/document_tests.blood` "the policy is there once and first, whatever the page" |
| `clawban-kit/src/webview/canvas_html.rs` `helpers_use_theme_colors` | `kit/webview/themed_tests.blood` "a page has the look's colours, and one that only reads has no script but the one for its text" |
| `clawban-kit/src/webview/canvas_html.rs` `a_page_has_the_design_tokens_and_the_themes_charts` | `kit/webview/themed_tests.blood` "a page has the look's colours, and one that only reads has no script but the one for its text" |
| `clawban-kit/src/webview/canvas_html.rs` `a_page_is_drawn_in_the_active_theme` | `kit/webview/themed_tests.blood` "a page has the look's colours, and one that only reads has no script but the one for its text". The colours of each theme are tested in `kit/theme/derive_tests.blood` |
| `clawban-kit/src/webview/canvas_html.rs` `a_theme_cannot_put_its_own_css_or_script_into_a_page` | by the types: a palette holds numbers alone, and `Srgb.css` writes them; `kit/webview/themed_tests.blood` "CSS has a colour in hex when it is opaque, and with its opacity when it isn't" |
| `clawban-kit/src/webview/canvas_html.rs` `no_placeholder_is_left_in` | `kit/webview/themed_tests.blood` "a page has the look's colours, and one that only reads has no script but the one for its text" |
| `clawban-kit/src/webview/canvas_html.rs` `the_runtime_offers_what_pages_are_told_to_use` | `kit/webview/themed_tests.blood` "a page has the look's colours, and one that only reads has no script but the one for its text" |
| `clawban-kit/src/webview/gate.rs` `only_the_apps_own_load_goes_through_and_only_once` | `shell/page_tests.blood` "a page can't go anywhere, and a script's click on a link opens nothing" |
| `clawban-kit/src/webview/gate.rs` `the_page_shown_before_cannot_use_the_next_ones_load` | `shell/page_tests.blood` "a page can't go anywhere, and a script's click on a link opens nothing", "loading again shows the last page, and a zoomed page keeps its height" |
| `clawban-kit/src/webview/gate.rs` `two_loads_in_a_row_both_go_through` | `shell/page_tests.blood` "loading again shows the last page, and a zoomed page keeps its height" |
| `clawban-kit/src/webview/gate.rs` `a_frame_may_be_empty_and_nothing_else` | `shell/page_tests.blood` "a page can't load anything into a frame, and an empty one can't speak for it" |
| `clawban-kit/src/webview/json.rs` `reads_what_scripts_post` | not covered: a page posts text, so nothing turns AppKit's objects into JSON. `shell/page_tests.blood` "the app and a page talk, also before the page is there, and a page can't speak for the app's own scripts" has what else it may try |
| `clawban-kit/src/webview/json.rs` `refuses_what_json_cannot_hold` | not covered: a page posts text, so there is no object to refuse, however deep; `shell/page_tests.blood` "the app and a page talk, also before the page is there, and a page can't speak for the app's own scripts" refuses all of them |
| `clawban-kit/src/webview/message.rs` `decodes_what_the_runtime_posts` | `screens/page/page_tests.blood` "a page's link and the part the user picked go to the app, and nothing else it says or tries" |
| `clawban-kit/src/webview/message.rs` `a_message_from_another_frame_is_refused_whatever_it_says` | `shell/page_tests.blood` "a page can't load anything into a frame, and an empty one can't speak for it" |
| `clawban-kit/src/webview/message.rs` `messages_of_the_wrong_shape_are_refused` | `shell/page_tests.blood` "the app and a page talk, also before the page is there, and a page can't speak for the app's own scripts". What the text says is read in step 8 |
| `clawban-kit/src/webview/message.rs` `pick_from_message` | `kit/webview/themed_tests.blood` "a quote names its page, what the part says or is, and where" |
| `clawban-kit/src/webview/picker.rs` `quote_names_the_source_text_and_selector` | `kit/webview/themed_tests.blood` "a quote names its page, what the part says or is, and where" |
| `clawban-kit/src/webview/picker.rs` `reference_names_the_canvas_by_title_version_and_id` | `screens/canvases/canvases_tests.blood` "a tab is named in the chat with ⌘ held, and its menu opens by right click and by ⇧F10" |
| `clawban-kit/src/webview/picker.rs` `insert_puts_the_quote_on_its_own_line_and_leaves_room_for_the_question` | `kit/webview/themed_tests.blood` "a quote names its page, what the part says or is, and where", `mac/canvases_tests.blood` "a quote goes into the captain's box and sends nothing, and a page's link opens as every other" |
| `clawban-kit/src/webview/picker.rs` `script_carries_the_accent_and_posts_to_the_handler` | `shell/page_tests.blood` "a real click with ⌘ held picks the part it is on, and a script's never does". The colour is the page's own `--accent` |
| `clawban-kit/src/webview/wheel.rs` `a_page_keeps_the_wheel_until_it_has_no_room_that_way` | `shell/page_tests.blood` "a page keeps the wheel until it has no room that way" |
| `clawban-kit/src/webview/wheel.rs` `what_cannot_be_read_leaves_the_wheel_to_the_page` | not covered: only our own script can post to it, from a world the page can't reach; `shell/page_tests.blood` "the app and a page talk, also before the page is there, and a page can't speak for the app's own scripts" checks that |
| `clawban-kit/src/webview/tests.rs` `a_page_lies_on_the_window_or_on_white` | `scripts/drive/cases/windows/canvas.txt`: `pixel` |
| `clawban-kit/src/webview/tests.rs` `board_data_reaches_the_page_and_its_messages_come_back` | `shell/page_tests.blood` "the app and a page talk, also before the page is there, and a page can't speak for the app's own scripts"; `scripts/drive/cases/windows/canvas.txt` |
| `clawban-kit/src/webview/tests.rs` `a_board_pushed_while_the_page_loads_is_there_when_it_has` | `shell/page_tests.blood` "the app and a page talk, also before the page is there, and a page can't speak for the app's own scripts" |
| `clawban-kit/src/webview/tests.rs` `the_page_cannot_reach_the_network_or_leave` | `shell/page_tests.blood` "a page can't load anything from the network", "a page can't load a file", "a page can't load anything into a frame, and an empty one can't speak for it", "a page can't go anywhere, and a script's click on a link opens nothing" |
| `clawban-kit/src/webview/tests.rs` `the_policy_holds_however_the_page_is_written` | `shell/page_tests.blood` "the policy holds however the page is written, and the page keeps what is its own" |
| `clawban-kit/src/webview/tests.rs` `a_whole_document_keeps_its_styles_title_and_attributes` | `shell/page_tests.blood` "the policy holds however the page is written, and the page keeps what is its own" |
| `clawban-kit/src/webview/tests.rs` `a_script_without_a_body_around_it_still_finds_one` | `shell/page_tests.blood` "the policy holds however the page is written, and the page keeps what is its own" |
| `clawban-kit/src/webview/tests.rs` `a_diagram_can_be_walked_and_its_parts_looked_at` | `shell/page_tests.blood` "a diagram is walked, and its parts are looked into" |
| `clawban-kit/src/webview/tests.rs` `a_line_chart_is_as_wide_as_its_card_and_says_what_is_under_the_pointer` | `shell/page_tests.blood` "a chart is as wide as its card and says what is under the pointer" |
| `clawban-kit/src/webview/tests.rs` `a_page_shows_that_it_waits_until_its_queries_are_answered` | `shell/page_tests.blood` "a canvas hears its board and what its queries found, and shows that it waits" |
| `clawban-kit/src/webview/tests.rs` `loading_again_at_once_shows_the_second_page` | `shell/page_tests.blood` "loading again shows the last page, and a zoomed page keeps its height" |
| `clawban-kit/src/webview/tests.rs` `command_click_picks_the_part_under_it` | `shell/page_tests.blood` "a real click with ⌘ held picks the part it is on, and a script's never does" |
| `clawban-kit/src/webview/tests.rs` `holding_command_outlines_what_a_click_would_pick` | later: step 8: open. not shown: that holding ⌘ outlines what a click would pick |
| `clawban-kit/src/webview/tests.rs` `a_page_cannot_post_a_pick_of_its_own` | `shell/page_tests.blood` "the app and a page talk, also before the page is there, and a page can't speak for the app's own scripts". The picker's own name comes in step 8, in the same world |
| `clawban-kit/src/webview/tests.rs` `the_wheel_goes_on_at_the_pages_end` | `shell/page_tests.blood` "a page keeps the wheel until it has no room that way"; played in `scripts/drive/cases/windows/canvas.txt` |
| `clawban-kit/src/webview/tests.rs` `a_page_without_anything_to_scroll_passes_the_wheel_on` | `shell/page_tests.blood` "a page keeps the wheel until it has no room that way"; played in `scripts/drive/cases/windows/canvas.txt` |
| `clawban-kit/src/webview/tests.rs` `a_zoomed_page_keeps_its_own_height` | `shell/page_tests.blood` "loading again shows the last page, and a zoomed page keeps its height" |
| `clawban-kit/src/webview/tests.rs` `a_waiting_thread_gets_its_picture_with_the_queries_answered` | `shell/shots_tests.blood` "a page that waits for an answer isn't drawn before it has it, but none is waited for without end", `engine/drawn_tests.blood` "whoever asks for a picture is answered once it is there, and nobody else waits for it", `mac/drawings_tests.blood` "the page hears of its own board and gets answers to its own queries only" |
| `clawban-kit/src/webview/tests.rs` `renders_the_whole_page_at_the_asked_width_and_scale` | `shell/shots_tests.blood` "pages are drawn into files without a window, at once and each as it is in the end" |
| `clawban-kit/src/webview/tests.rs` `a_short_page_has_no_blank_space_under_it` | later: step 8: open. not shown: that a short page's picture has nothing empty under it. `shell/native/shot.m` measures the body for it |
| `clawban-kit/src/webview/tests.rs` `a_page_with_no_background_is_not_see_through` | `shell/shots_tests.blood` "pages are drawn into files without a window, at once and each as it is in the end" |
| `clawban-kit/src/webview/tests.rs` `renders_only_the_selected_part` | `shell/shots_tests.blood` "pages are drawn into files without a window, at once and each as it is in the end", `shell/shots_tests.blood` "a long page is cut off, and a part is drawn where it ends up" |
| `clawban-kit/src/webview/tests.rs` `a_selector_that_matches_nothing_is_an_error` | `shell/shots_tests.blood` "pages are drawn into files without a window, at once and each as it is in the end", `shell/shots_tests.blood` "a long page is cut off, and a part is drawn where it ends up" |
| `clawban-kit/src/webview/tests.rs` `the_board_is_there_when_the_page_draws` | `mac/drawings_tests.blood` "the page hears of its own board and gets answers to its own queries only" |
| `clawban-kit/src/webview/tests.rs` `waits_for_queries_and_caps_the_height` | `shell/shots_tests.blood` "a page that waits for an answer isn't drawn before it has it, but none is waited for without end", `shell/shots_tests.blood` "a long page is cut off, and a part is drawn where it ends up" |
| `clawban-kit/src/webview/tests.rs` `white_text_on_the_light_theme_becomes_readable` | `shell/page_tests.blood` "text for the other look becomes readable, also when it comes later, and what can be read stays" |
| `clawban-kit/src/webview/tests.rs` `readable_colors_are_left_alone` | `shell/page_tests.blood` "text for the other look becomes readable, also when it comes later, and what can be read stays" |
| `clawban-kit/src/webview/tests.rs` `text_added_later_is_fixed_too` | `shell/page_tests.blood` "text for the other look becomes readable, also when it comes later, and what can be read stays" |
| `clawban-kit/src/webview/tests.rs` `a_page_opens_no_connection_ahead_of_a_request` | `shell/page_tests.blood` "a page connects to nothing ahead of a click", "a page's rule alone keeps it from connecting ahead of a click" |
| `clawban-kit/src/webview/tests.rs` `a_page_sends_no_packets` | `shell/page_tests.blood` "a page can't load anything from the network" |
| `clawban-kit/src/webview/tests.rs` `a_page_opens_nothing_by_itself` | `shell/page_tests.blood` "a page can't go anywhere, and a script's click on a link opens nothing", "a link opens only just after a press, and only on the web or in Clawban" |
| `clawban-kit/src/webview/tests.rs` `a_press_opens_one_link` | `shell/page_tests.blood` "a real click opens one link, whatever the page does with the event, and nothing from a frame", "Return in a page opens one link, and holding it opens no more" |
| `clawban-kit/src/webview/tests.rs` `a_page_cannot_swallow_or_undo_what_tells_of_a_press` | `shell/page_tests.blood` "a real click opens one link, whatever the page does with the event, and nothing from a frame" |
| `clawban-kit/src/webview/tests.rs` `the_menu_of_a_page_only_copies_and_looks_up` | `shell/page_tests.blood` "a page's right-click menu keeps only what it knows, and nothing that opens or downloads" |
| `clawban-kit/src/webview/tests.rs` `what_no_policy_covers_is_off` | `shell/page_tests.blood` "a page connects to nothing ahead of a click", "a page can't load anything from the network" |
| `clawban-kit/src/webview/tests.rs` `a_made_up_command_click_picks_nothing` | `shell/page_tests.blood` "a real click with ⌘ held picks the part it is on, and a script's never does" |
| `clawban-kit/src/webview/tests.rs` `what_the_app_runs_in_a_page_is_not_the_users_doing` | `shell/page_tests.blood` "what the app calls in a page is no press of the user's, so the page may copy only after a real one" |
| `clawban-kit/src/webview/snapshot/step.rs` `draws_the_whole_page_once_it_stops_changing` | `shell/shots_tests.blood` "a page is drawn once it has been as high as before three times in a row, at that height" |
| `clawban-kit/src/webview/snapshot/step.rs` `cuts_a_page_at_the_cap` | `shell/shots_tests.blood` "a long page is cut off, and a part is drawn where it ends up"; that the answer says so in `engine/drawing_tests.blood` "a picture goes to its file and onto the pull request, and nothing stays among ours" |
| `clawban-kit/src/webview/snapshot/step.rs` `a_fixed_height_wins_over_the_pages_own` | not covered: no caller in Rust asks for a fixed height, so Blood has none |
| `clawban-kit/src/webview/snapshot/step.rs` `a_selector_draws_its_part_where_it_ends_up` | `shell/shots_tests.blood` "a long page is cut off, and a part is drawn where it ends up" |
| `clawban-kit/src/webview/snapshot/step.rs` `waits_for_queries_but_not_forever` | `shell/shots_tests.blood` "a page that waits for an answer isn't drawn before it has it, but none is waited for without end" |
| `clawban-kit/src/webview/snapshot/step.rs` `a_page_that_hangs_ends_the_job_once` | `shell/shots_tests.blood` "what fails or hangs ends with a reason", and once in `mac/drawings_tests.blood` "a canvas is drawn as it is now, and the engine hears of it once the file is there" |

`shell/page_tests.blood` loads real pages in WebKit without a window, so `check.sh` runs it, also with the sanitizers. A page that
never scrolls needs no setting: drawn as tall as `Loaded` says, it has no room, and so passes the wheel on.

Canvas pages stay offline: `shell/page_tests.blood` "a page can't load anything from the network", "a page can't load a file", "a page
can't load anything into a frame, and an empty one can't speak for it" and "a page can't go anywhere, and a script's click on a link opens nothing".

Pages close when the app no longer lists them: `shell/page_tests.blood` "only the pages the app no longer lists are closed" and "a closed page is gone,
and its process with it, however often one is opened".

A link goes to the app only after a real press, once: `shell/page_tests.blood` "a link opens only just after a press, and only on the web or
in Clawban" and "a real click opens one link, whatever the page does with the event, and nothing from a frame", and "Return in a page opens one
link, and holding it opens no more"; a click and Return in
`scripts/drive/cases/windows/canvas.txt`. The menu of a right click: "a page's right-click menu keeps only what it knows, and nothing that
opens or downloads". No case opens it, as it would show on the user's screen.

A popover over a page takes the clicks, and Escape while the page has the keyboard: `scripts/drive/cases/windows/canvas.txt`. The page gets
the keyboard back after it: `shell/page_tests.blood` "a page that has the keyboard gets no keys under a popover, and gets them back after it".
