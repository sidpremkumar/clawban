//! `T3ThemeTests` and the palette parts of `DesignSystemTests`, over every built-in theme.

use super::*;

/// Every built-in theme in both appearances, with a name for messages.
fn palettes() -> Vec<(String, Palette)> {
    ThemeDefinition::built_in()
        .iter()
        .flat_map(|theme| {
            Appearance::ALL.map(|appearance| {
                let palette = theme.palette(appearance);
                assert_eq!(palette.appearance(), appearance);
                (format!("{} {}", theme.id, appearance.label()), palette)
            })
        })
        .collect()
}

#[track_caller]
fn at_least(value: f64, limit: f64, what: &str) {
    assert!(value >= limit, "{what}: {value} is under {limit}");
}

#[test]
fn built_in_themes_have_distinct_surfaces_and_readable_text() {
    assert_eq!(palettes().len(), 12);
    for (name, p) in palettes() {
        let apart = |a: ThemeColor, b: ThemeColor, limit, what: &str| {
            at_least(a.distance(b), limit, &format!("{name} {what}"));
        };
        apart(p.column, p.card, 0.035, "card and column");
        apart(p.card, p.card_hover, 0.015, "card and its hover");
        apart(p.sidebar, p.sidebar_row_selected, 0.035, "selected row");
        let reads = |text: ThemeColor, on, limit, what: &str| {
            at_least(text.contrast_ratio(on), limit, &format!("{name} {what}"));
        };
        reads(p.text, p.card, 6.9, "text");
        reads(p.text_dim, p.card, 4.4, "dim text");
        reads(p.sidebar_text, p.sidebar_row_selected, 5.4, "sidebar text");
        reads(p.accent_foreground, p.accent, 3.4, "accent button");
    }
}

#[test]
fn a_minimal_custom_theme_gets_the_whole_hierarchy() {
    let colors = |role: &str| match role {
        "canvas" => Some("#161026"),
        "accent" => Some("#a855f7"),
        _ => None,
    };
    let p = Palette::from_t3_colors("purple-minimal", "Purple Minimal", Appearance::Dark, colors);
    assert_eq!(
        (p.canvas.css(), p.accent.css()),
        ("#161026".into(), "#A855F7".into())
    );
    at_least(p.column.distance(p.canvas), 0.02, "column");
    at_least(p.card.distance(p.column), 0.02, "card");
    at_least(p.text.contrast_ratio(p.card), 7.0, "text");
}

#[test]
fn old_theme_ids_still_work() {
    for (old, new) in [
        ("t3-iris", "iris"),
        ("t3-chat-dark", "t3-chat"),
        ("t3-grove", "grove"),
        ("t3-ocean", "ocean"),
        ("t3-ember", "ember"),
        ("t3-code", DEFAULT_ID),
        ("system", DEFAULT_ID),
        ("my-custom", "my-custom"),
    ] {
        assert_eq!(normalize_id(old), new);
    }
    assert_eq!(ThemeDefinition::find("t3-iris").unwrap().name, "Iris");
}

#[test]
fn iris_resolves_to_t3s_own_accents() {
    let iris = ThemeDefinition::find("iris").unwrap();
    assert_eq!(iris.palette(Appearance::Dark).accent.css(), "#9D7DF2");
    assert_eq!(iris.palette(Appearance::Light).accent.css(), "#7253B9");
}

#[test]
fn a_theme_with_one_appearance_uses_it_for_both() {
    let ultraviolet = ThemeDefinition {
        id: "ultraviolet".into(),
        name: "Ultraviolet".into(),
        default_appearance: Appearance::Dark,
        light: None,
        dark: Some([("accent".into(), "#c084fc".into())].into()),
        is_custom: true,
    };
    let palette = ultraviolet.palette(Appearance::Light);
    assert!(palette.dark);
    assert_eq!(palette.accent.css(), "#C084FC");
}

#[test]
fn appearance_mode_follows_the_system_or_overrides_it() {
    assert_eq!(AppearanceMode::System.resolve(true), Appearance::Dark);
    assert_eq!(AppearanceMode::System.resolve(false), Appearance::Light);
    assert_eq!(AppearanceMode::Light.resolve(true), Appearance::Light);
}

#[test]
fn the_classic_palette_is_intact() {
    let classic = Palette::CLASSIC;
    assert_eq!((&*classic.id, classic.dark), (CLASSIC_ID, true));
    assert_eq!(ThemeDefinition::find("maple-warm-dark"), None);
    for text in [classic.amber_text, classic.red_text] {
        at_least(text.contrast_ratio(classic.card), 4.5, "on a card");
        at_least(text.contrast_ratio(classic.canvas), 4.5, "on the canvas");
    }
    // Amber buttons have dark ink.
    let ink = classic.amber.contrasting_foreground();
    assert!(ink.relative_luminance() < 0.05);
    at_least(ink.contrast_ratio(classic.amber), 4.5, "amber button");
}

#[test]
fn amber_and_red_text_is_readable_in_every_theme() {
    for (name, p) in palettes() {
        for (color, on) in [
            (p.amber, p.card),
            (p.red, p.card),
            (p.amber_text, p.card),
            (p.amber_text, p.canvas),
            (p.red_text, p.card),
            (p.red_text, p.canvas),
        ] {
            at_least(color.contrast_ratio(on), 4.5, &name);
        }
    }
}

#[test]
fn selection_and_focus_are_neutral_never_amber() {
    let spread = |c: ThemeColor| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
    let classic = ("classic".to_owned(), Palette::CLASSIC);
    for (name, p) in palettes().into_iter().chain([classic]) {
        assert!((0.09..=0.15).contains(&p.selection_fill.a), "{name}");
        assert!((p.selection_border.a - 0.24).abs() <= 0.02, "{name}");
        for color in [p.selection_fill, p.selection_border, p.focus_ring] {
            assert!(spread(color) < 0.05, "{name}");
        }
    }
}

/// The strength of a theme's thin lines, in thousandths: the hairline, then the toolbar's, the sidebar's and a card's.
fn lines(appearance: Appearance, border: Option<&str>) -> [f64; 4] {
    let color = |key: &str| border.filter(|_| key == "border");
    let p = Palette::from_t3_colors("l", "L", appearance, color);
    let lines = [
        p.hairline,
        p.toolbar_border,
        p.sidebar_border,
        p.card_border,
    ];
    lines.map(|line| (line.a * 1000.0).round())
}

#[test]
fn a_theme_that_names_no_border_has_faint_lines() {
    assert_eq!(lines(Appearance::Light, None), [75.0, 75.0, 70.0, 100.0]);
    assert_eq!(lines(Appearance::Dark, None), [70.0, 70.0, 70.0, 120.0]);
}

#[test]
fn a_border_keeps_its_own_strength_in_every_line() {
    let light = |border| lines(Appearance::Light, Some(border));
    assert_eq!(light("#cccccc"), [750.0, 750.0, 700.0, 1000.0]);
    assert_eq!(light("rgba(0, 0, 0, 0.10)"), [75.0, 75.0, 70.0, 100.0]);
    assert_eq!(light("oklch(0 0 0 / 10%)"), [75.0, 75.0, 70.0, 100.0]);
    let dark = |border| lines(Appearance::Dark, Some(border));
    assert_eq!(dark("#888888"), [380.0, 380.0, 350.0, 620.0]);
    assert_eq!(
        dark("rgba(255, 255, 255, 0.50)"),
        [190.0, 190.0, 175.0, 310.0]
    );
}

#[test]
fn light_is_the_theme_without_colours_of_its_own() {
    let derived = Palette::from_t3_colors("light", "Light", Appearance::Light, |_| None);
    let near = |a: ThemeColor, b: ThemeColor| a.distance(b) < 0.0001 && (a.a - b.a).abs() < 0.0001;
    let light = Palette::LIGHT;
    let mut wrong = Vec::new();
    for (name, a, b) in [
        ("canvas", derived.canvas, light.canvas),
        ("toolbar", derived.toolbar, light.toolbar),
        (
            "toolbar_border",
            derived.toolbar_border,
            light.toolbar_border,
        ),
        ("sidebar", derived.sidebar, light.sidebar),
        ("sidebar_text", derived.sidebar_text, light.sidebar_text),
        ("sidebar_muted", derived.sidebar_muted, light.sidebar_muted),
        (
            "row_hover",
            derived.sidebar_row_hover,
            light.sidebar_row_hover,
        ),
        (
            "row_selected",
            derived.sidebar_row_selected,
            light.sidebar_row_selected,
        ),
        (
            "sidebar_border",
            derived.sidebar_border,
            light.sidebar_border,
        ),
        ("column", derived.column, light.column),
        ("card", derived.card, light.card),
        ("card_hover", derived.card_hover, light.card_hover),
        ("card_border", derived.card_border, light.card_border),
        ("hairline", derived.hairline, light.hairline),
        (
            "hairline_strong",
            derived.hairline_strong,
            light.hairline_strong,
        ),
        ("text", derived.text, light.text),
        ("text_dim", derived.text_dim, light.text_dim),
        ("text_faint", derived.text_faint, light.text_faint),
        ("accent", derived.accent, light.accent),
        (
            "accent_foreground",
            derived.accent_foreground,
            light.accent_foreground,
        ),
        (
            "code_background",
            derived.code_background,
            light.code_background,
        ),
        (
            "code_foreground",
            derived.code_foreground,
            light.code_foreground,
        ),
        ("blue", derived.blue, light.blue),
        ("indigo", derived.indigo, light.indigo),
        ("amber", derived.amber, light.amber),
        ("green", derived.green, light.green),
        ("purple", derived.purple, light.purple),
        ("red", derived.red, light.red),
        ("cyan", derived.cyan, light.cyan),
        ("amber_text", derived.amber_text, light.amber_text),
        ("red_text", derived.red_text, light.red_text),
        (
            "selection_fill",
            derived.selection_fill,
            light.selection_fill,
        ),
        (
            "selection_border",
            derived.selection_border,
            light.selection_border,
        ),
        ("focus_ring", derived.focus_ring, light.focus_ring),
    ] {
        if !near(a, b) {
            wrong.push(format!("{name}: {a:?} is not {b:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn charts_have_their_own_colours_in_each_theme() {
    assert_ne!(Palette::CLASSIC.chart(), Palette::LIGHT.chart());
    assert_eq!(Palette::CLASSIC.chart()[0], Palette::CLASSIC.blue.css());
}

#[test]
fn a_theme_can_put_nothing_but_numbers_into_css() {
    let hostile = |role: &str| match role {
        "canvas" => Some("#111;}</style><script>alert(1)</script>"),
        "accent" => Some("'];alert(1);//"),
        "error" => Some("red'\"<script>"),
        "warning" => Some("orange);evil("),
        _ => None,
    };
    let palette = Palette::from_t3_colors("hostile", "Hostile", Appearance::Dark, hostile);
    for css in palette.chart() {
        assert!(
            css.chars()
                .all(|c| c.is_ascii_alphanumeric() || "#(),.".contains(c)),
            "{css}"
        );
    }
}
