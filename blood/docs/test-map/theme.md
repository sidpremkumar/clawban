# Theme and sizes

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/tokens.rs` `radius_and_type_scale_tokens` | `kit/theme/theme_tests.blood` "text sizes are the Rust kit's, larger on an iPhone, and follow the zoom" |
| `clawban-kit/src/tokens.rs` `iphone_text_is_never_smaller_than_the_macs` | `kit/theme/theme_tests.blood` "text sizes are the Rust kit's, larger on an iPhone, and follow the zoom", "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `a_finger_has_its_44_points_at_every_zoom_and_a_pointer_no_least_size` | `kit/theme/theme_tests.blood` "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `bar_heights_scale_with_the_zoom` | `kit/theme/theme_tests.blood` "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `the_strip_and_the_footer_rail_scale_with_the_zoom` | `kit/theme/theme_tests.blood` "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `zoom_steps_and_limits` | `kit/theme/theme_tests.blood` "text sizes are the Rust kit's, larger on an iPhone, and follow the zoom", "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `repeated_steps_dont_drift` | `kit/theme/theme_tests.blood` "text sizes are the Rust kit's, larger on an iPhone, and follow the zoom" |
| `clawban-kit/src/tokens.rs` `every_role_grows_with_the_zoom` | `kit/theme/theme_tests.blood` "text sizes are the Rust kit's, larger on an iPhone, and follow the zoom" |
| `clawban-kit/src/tokens.rs` `a_weight_still_applies_when_zoomed` | not covered: it measures drawn text, which Blood does with its own fonts; `font_in` passes the face on unchanged |
| `clawban-kit/src/theme/color.rs` `css_is_hex_when_opaque_and_rgba_when_not` | later: step 8: only web pages use it, and canvases are the first of them |
| `clawban-kit/src/theme/color.rs` `a_drawn_colour_is_the_one_written` | `kit/theme/theme_tests.blood` "every tone has one row, and the drawn colour is the one written" |
| `clawban-kit/src/theme/tests.rs` `appearance_mode_follows_the_system_or_overrides_it` | `kit/theme/theme_tests.blood` "the look follows the system or overrides it" |
| `clawban-kit/src/theme/tests.rs` `the_classic_palette_is_intact` | `kit/theme/theme_tests.blood` "surfaces differ and text is readable in both looks", "contrast is WCAG's, and a colour moves until it reads" |
| `clawban-kit/src/theme/tests.rs` `selection_and_focus_are_neutral_never_amber` | `kit/theme/theme_tests.blood` "surfaces differ and text is readable in both looks" |
| `clawban-kit/src/theme/tests.rs` `charts_have_their_own_colours_in_each_theme` | later: step 8: only web pages use it, and canvases are the first of them |
| `clawban-kit/src/theme/tests.rs` `built_in_themes_have_distinct_surfaces_and_readable_text` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `a_minimal_custom_theme_gets_the_whole_hierarchy` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `old_theme_ids_still_work` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `iris_resolves_to_t3s_own_accents` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `a_theme_with_one_appearance_uses_it_for_both` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `amber_and_red_text_is_readable_in_every_theme` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `a_theme_that_names_no_border_has_faint_lines` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `a_border_keeps_its_own_strength_in_every_line` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `light_is_the_theme_without_colours_of_its_own` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/tests.rs` `a_theme_can_put_nothing_but_numbers_into_css` | later: step 6: theme files and T3's themes, in `kit`. That only what could be a colour is read from T3 is in `themes/themes_tests.blood` "only what could be a colour gets through" |
| `clawban-kit/src/theme/css.rs` `parses_hex_and_functions` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/css.rs` `oklch_matches_t3s_iris_exactly` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/css.rs` `angles_come_in_every_css_unit` | later: step 6: theme files and T3's themes |
| `clawban-kit/src/theme/css.rs` `what_only_looks_like_a_colour_is_refused` | later: step 6: theme files and T3's themes, in `kit`. That only what could be a colour is read from T3 is in `themes/themes_tests.blood` "only what could be a colour gets through" |
