# Scrolling and the basic parts

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/ui/tests.rs` `buttons_are_reached_with_tab_and_pressed_with_space_or_return` | `kit/parts/parts_tests.blood` "Return and Space press a button once, and a disabled or busy one not at all", `kit/parts/parts_tests.blood` "Tab reaches every control of every part, and each has a role, a name and a state"; played in `scripts/drive/cases/windows/parts.txt` |
| `clawban-kit/src/ui/tests.rs` `a_disabled_button_does_nothing_when_clicked` | `kit/parts/parts_tests.blood` "Return and Space press a button once, and a disabled or busy one not at all" |
| `clawban-kit/src/ui/tests.rs` `a_screen_reader_hears_every_buttons_name` | `kit/parts/parts_tests.blood` "what a screen reader hears of each part: its name, its role, and its value and state where it has them" |
| `clawban-kit/src/ui/tests.rs` `zoom_makes_text_larger_and_leaves_the_window_its_size` | `kit/parts/parts_tests.blood` "larger text makes controls taller and leaves the window its size" |
| `clawban-kit/src/ui/tests.rs` `arrows_move_a_segmented_control` | `kit/parts/parts_tests.blood` "the arrow keys move a segmented choice, and stop at its ends"; played in `scripts/drive/cases/windows/parts.txt` |
| `clawban-kit/src/ui/tests.rs` `a_field_is_typed_into_and_submitted` | `kit/parts/parts_tests.blood` "a field is typed into and sent with Return" |
| `clawban-kit/src/ui/tests.rs` `an_inline_name_saves_on_return_and_when_focus_leaves` | `kit/parts/parts_tests.blood` "a name edited in place" |
| `clawban-kit/src/ui/tests.rs` `escape_or_no_change_leaves_a_name_alone` | `kit/parts/parts_tests.blood` "a name edited in place" |
| `clawban-kit/src/ui/tests.rs` `the_color_popover_opens_and_escape_closes_it` | `kit/parts/parts_tests.blood` "the colour popover by keyboard", `kit/parts/parts_tests.blood` "what a screen reader hears of each part: its name, its role, and its value and state where it has them"; played in `scripts/drive/cases/windows/parts.txt` |
| `clawban-kit/src/ui/tests.rs` `only_a_whole_hex_value_is_a_color` | `kit/parts/parts_tests.blood` "only a whole hex value is a colour, and colours survive the way there and back" |
| `clawban-kit/src/ui/tests.rs` `a_toasts_buttons_work_and_a_second_press_is_ignored` | `kit/parts/parts_tests.blood` "a toast's buttons work, a second press is ignored, and Escape on it dismisses it" |
| `clawban-kit/src/ui/tests.rs` `a_dry_run_says_what_would_have_happened_in_both_forms` | `kit/parts/toast_tests.blood` "a dry run says what would have happened, once". Its other form, a badge, is used by no screen and isn't ported |
| `clawban-kit/src/ui/tests.rs` `everything_tapped_on_an_iphone_is_44_points_or_more_each_way` | `kit/parts/parts_tests.blood` "sizes on a Mac are the Rust app's, and on an iPhone everything pressed is 44 points or more" |
| `clawban-kit/src/ui/tests.rs` `a_tap_at_the_corner_of_a_control_counts` | `kit/parts/parts_tests.blood` "sizes on a Mac are the Rust app's, and on an iPhone everything pressed is 44 points or more". It taps a colour, the smallest thing drawn; the rest fill their area |
| `clawban-kit/src/ui/tests.rs` `a_mac_keeps_its_sizes` | `kit/parts/parts_tests.blood` "sizes on a Mac are the Rust app's, and on an iPhone everything pressed is 44 points or more". Heights and square sizes; widths come from the font and aren't pinned |
| `clawban-kit/src/ui/tests.rs` `a_skeleton_is_no_wider_than_its_room` | `kit/parts/parts_tests.blood` "a skeleton is no wider than its room" |
| `clawban-kit/src/ui/toast.rs` `a_toast_leaves_after_its_time` | `kit/parts/toast_tests.blood` "a toast leaves after its time, and one that stays only when it is told to" |
| `clawban-kit/src/ui/toast.rs` `the_same_key_updates_in_place` | `kit/parts/toast_tests.blood` "the same key updates in place and has its whole time again" |
| `clawban-kit/src/ui/toast.rs` `a_fourth_toast_pushes_out_the_oldest_idle_one` | `kit/parts/toast_tests.blood` "a fourth toast pushes out the oldest idle one" |
| `clawban-kit/src/ui/toast.rs` `hovering_holds_a_toast_and_leaving_restarts_its_time` | `kit/parts/toast_tests.blood` "the pointer holds a toast, and leaving starts its time again" |
| `clawban-kit/src/ui/toast.rs` `one_action_runs_at_a_time_and_can_keep_the_toast` | `kit/parts/toast_tests.blood` "one action runs at a time and can keep the toast" |
| `clawban-kit/src/ui/toast.rs` `only_problems_offer_their_error_to_copy` | `kit/parts/toast_tests.blood` "only problems offer their error to copy, and say for a moment that they did" |
| `clawban-kit/src/ui/icons.rs` `every_board_symbol_is_drawn_and_names_are_unique` | not covered: Rust draws its own copies of SF Symbols from a table. Blood draws the system's by the name a board saves, so there is no table |
| `clawban-kit/src/ui/icons.rs` `a_missing_form_falls_back_to_the_other_one` | not covered: the same; the system has every form |

Most of `kit/parts/parts_tests.blood` works the scene viewer, `windows parts`, as a person with a keyboard would.

New here, without a Rust test:

- `kit/scroll/scroll_tests.blood`: Rune scrolls by itself, Blood 0.0.19 has only the rows of a long list. The bar, the pull past
  an end, momentum, keys, and the reading place when rows above change height.
- Secrets, menus, a card moved without a mouse, where popovers and the focus go, tooltips, Increase Contrast.
- `kit/parts/toast_tests.blood` "a new toast stays though every other one has an action running" and "a new message under the
  same key starts afresh, and the old one's action can't end it": here Rust loses the new toast, or keeps the old action's
  spinner on it. "each toast is handed over once to be said, and only an error interrupts" and `scripts/drive/windows/parts_tests.blood` stand
  for Rust's live regions.
- `kit/parts/parts_tests.blood`: a cancelled drag in the colour picker, a secret's caret with letters of several bytes, and
  the focus after a drag of the bar.
