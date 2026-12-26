# Theme and sizes

| Rust test | Blood |
| --- | --- |
| `clawban-kit/src/tokens.rs` `radius_and_type_scale_tokens` | `kit/theme/theme_tests.blood` "text sizes are one scale, larger on an iPhone, and follow the zoom" |
| `clawban-kit/src/tokens.rs` `iphone_text_is_never_smaller_than_the_macs` | `kit/theme/theme_tests.blood` "text sizes are one scale, larger on an iPhone, and follow the zoom", "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `a_finger_has_its_44_points_at_every_zoom_and_a_pointer_no_least_size` | `kit/theme/theme_tests.blood` "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `bar_heights_scale_with_the_zoom` | `kit/theme/theme_tests.blood` "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `the_strip_and_the_footer_rail_scale_with_the_zoom` | `kit/theme/theme_tests.blood` "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `zoom_steps_and_limits` | `kit/theme/theme_tests.blood` "text sizes are one scale, larger on an iPhone, and follow the zoom", "buttons and bars follow the zoom, and a finger keeps its 44 points" |
| `clawban-kit/src/tokens.rs` `repeated_steps_dont_drift` | `kit/theme/theme_tests.blood` "text sizes are one scale, larger on an iPhone, and follow the zoom" |
| `clawban-kit/src/tokens.rs` `every_role_grows_with_the_zoom` | `kit/theme/theme_tests.blood` "text sizes are one scale, larger on an iPhone, and follow the zoom" |
| `clawban-kit/src/tokens.rs` `a_weight_still_applies_when_zoomed` | not covered: it measures drawn text, which Blood does with its own fonts; `font_in` passes the face on unchanged |
| `clawban-kit/src/theme/color.rs` `css_is_hex_when_opaque_and_rgba_when_not` | `kit/webview/themed_tests.blood` "CSS has a colour in hex when it is opaque, and with its opacity when it isn't" |
| `clawban-kit/src/theme/color.rs` `a_drawn_colour_is_the_one_written` | `kit/theme/theme_tests.blood` "every tone has one row, and the drawn colour is the one written" |
| `clawban-kit/src/theme/tests.rs` `appearance_mode_follows_the_system_or_overrides_it` | `kit/theme/theme_tests.blood` "the look follows the system or overrides it" |
| `clawban-kit/src/theme/tests.rs` `the_classic_palette_is_intact` | `kit/theme/theme_tests.blood` "surfaces differ and text is readable in both looks", "contrast is WCAG's, and a colour moves until it reads" |
| `clawban-kit/src/theme/tests.rs` `selection_and_focus_are_neutral_never_amber` | `kit/theme/theme_tests.blood` "surfaces differ and text is readable in both looks", `kit/theme/derive_tests.blood` "the built-in themes have surfaces that differ and text that reads" |
| `clawban-kit/src/theme/tests.rs` `charts_have_their_own_colours_in_each_theme` | later: step 8: open. not shown: that a chart's lines have their own colours in each look |
| `clawban-kit/src/theme/tests.rs` `built_in_themes_have_distinct_surfaces_and_readable_text` | `kit/theme/derive_tests.blood` "the built-in themes have surfaces that differ and text that reads" |
| `clawban-kit/src/theme/tests.rs` `a_minimal_custom_theme_gets_the_whole_hierarchy` | `kit/theme/derive_tests.blood` "two colours make a whole theme, and one look serves for both" |
| `clawban-kit/src/theme/tests.rs` `old_theme_ids_still_work` | `kit/theme/derive_tests.blood` "old theme ids still work, and an unknown one is no theme" |
| `clawban-kit/src/theme/tests.rs` `iris_resolves_to_t3s_own_accents` | `kit/theme/derive_tests.blood` "every role of every built-in theme has a colour, and Iris has T3's own accents" |
| `clawban-kit/src/theme/tests.rs` `a_theme_with_one_appearance_uses_it_for_both` | `kit/theme/derive_tests.blood` "two colours make a whole theme, and one look serves for both" |
| `clawban-kit/src/theme/tests.rs` `amber_and_red_text_is_readable_in_every_theme` | `kit/theme/derive_tests.blood` "the built-in themes have surfaces that differ and text that reads" |
| `clawban-kit/src/theme/tests.rs` `a_theme_that_names_no_border_has_faint_lines` | `kit/theme/derive_tests.blood` "a card's edge keeps the border's strength, and a line between things is as faint in every theme" |
| `clawban-kit/src/theme/tests.rs` `a_border_keeps_its_own_strength_in_every_line` | `kit/theme/derive_tests.blood` "a card's edge keeps the border's strength, and a line between things is as faint in every theme" |
| `clawban-kit/src/theme/tests.rs` `light_is_the_theme_without_colours_of_its_own` | `kit/theme/derive_tests.blood` "the light look is the theme without colours, and what isn't a colour costs only itself" |
| `clawban-kit/src/theme/tests.rs` `a_theme_can_put_nothing_but_numbers_into_css` | `kit/theme/derive_tests.blood` "the light look is the theme without colours, and what isn't a colour costs only itself" |
| `clawban-kit/src/theme/css.rs` `parses_hex_and_functions` | `kit/theme/derive_tests.blood` "CSS colours are read in every form themes use, and nothing else is" |
| `clawban-kit/src/theme/css.rs` `oklch_matches_t3s_iris_exactly` | `kit/theme/derive_tests.blood` "CSS colours are read in every form themes use, and nothing else is" |
| `clawban-kit/src/theme/css.rs` `angles_come_in_every_css_unit` | `kit/theme/derive_tests.blood` "CSS colours are read in every form themes use, and nothing else is" |
| `clawban-kit/src/theme/css.rs` `what_only_looks_like_a_colour_is_refused` | `kit/theme/derive_tests.blood` "CSS colours are read in every form themes use, and nothing else is" |
| `mac/src/screens/settings/followed.rs` `a_theme_the_user_made_keeps_the_side_it_has` | `screens/theme/theme_tests.blood` "a theme that T3 Code shows by day or by night comes before the whole, if it has that look" |
| `mac/src/screens/settings/followed.rs` `a_theme_picked_for_one_side_comes_before_the_whole` | `screens/theme/theme_tests.blood` "a theme that T3 Code shows by day or by night comes before the whole, if it has that look" |
| `mac/src/screens/settings/followed.rs` `a_theme_that_is_gone_is_t3s_own` | `screens/theme/theme_tests.blood` "a picked theme is the one drawn, and one that is gone or lacks a look falls back", "a theme that T3 Code shows by day or by night comes before the whole, if it has that look" |
