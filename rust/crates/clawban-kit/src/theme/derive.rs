//! Fills in a whole palette from the colours a T3 Code theme names, however few they are.

use std::borrow::Cow;

use super::{Appearance, Palette, ThemeColor};

const WHITE: ThemeColor = ThemeColor::WHITE;
const BLACK: ThemeColor = ThemeColor::BLACK;

/// The surfaces and lines everything else is checked against.
struct Surfaces {
    column: ThemeColor,
    card: ThemeColor,
    card_hover: ThemeColor,
    card_border: ThemeColor,
    hairline: ThemeColor,
    hairline_strong: ThemeColor,
}

impl Palette {
    /// Builds a palette from a T3 Code theme's colour roles (`canvas`, `sidebar`, `text`, `accent`, …): all of them, or
    /// the two or three a small custom theme sets. `color` looks one up by name; a value that isn't a CSS colour counts
    /// as missing. Text is moved until it is readable, and surfaces until they differ.
    pub fn from_t3_colors<'a>(
        id: impl Into<Cow<'static, str>>,
        name: impl Into<Cow<'static, str>>,
        appearance: Appearance,
        color: impl Fn(&str) -> Option<&'a str>,
    ) -> Self {
        let c = |key: &str| ThemeColor::parse(color(key)?);
        let dark = appearance == Appearance::Dark;
        let pick =
            |on_dark: ThemeColor, on_light: ThemeColor| if dark { on_dark } else { on_light };
        let pick_t = |on_dark: f64, on_light: f64| if dark { on_dark } else { on_light };
        // The end of the scale that text moves towards to stand out.
        let ink = pick(WHITE, BLACK);

        let canvas = c("canvas").or_else(|| c("surface")).unwrap_or(pick(
            ThemeColor::rgb(0.04, 0.04, 0.05),
            ThemeColor::rgb(0.98, 0.98, 0.99),
        ));
        let toolbar = c("toolbar").or_else(|| c("chrome")).unwrap_or(canvas);
        let sidebar = c("sidebar").unwrap_or(canvas.blended(ink, 0.04));
        let surfaces = if dark {
            dark_surfaces(canvas, c)
        } else {
            light_surfaces(canvas, c)
        };
        let Surfaces {
            column,
            card,
            hairline,
            ..
        } = surfaces;

        let text = c("text")
            .unwrap_or(pick(
                ThemeColor::rgb(0.96, 0.96, 0.98),
                ThemeColor::rgb(0.15, 0.15, 0.17),
            ))
            .ensuring_contrast(card, 7.0, ink);
        let text_dim = c("textMuted")
            .unwrap_or(text.blended(card, 0.38))
            .ensuring_contrast(card, 4.5, text);
        let text_faint = text_dim.blended(card, pick_t(0.34, 0.30));

        let accent = c("accent").or_else(|| c("focus")).unwrap_or(pick(
            ThemeColor::rgb(0.20, 0.42, 0.95),
            ThemeColor::rgb(0.11, 0.31, 0.85),
        ));
        let accent_foreground = c("accentForeground")
            .filter(|foreground| foreground.contrast_ratio(accent) >= 3.5)
            .unwrap_or(accent.contrasting_foreground());

        let row = c("sidebarRowSelected")
            .or_else(|| c("accentSurface"))
            .unwrap_or(sidebar.blended(accent, pick_t(0.22, 0.16)));
        let sidebar_row_selected = if row.distance(sidebar) < 0.04 {
            sidebar.blended(accent, pick_t(0.24, 0.18))
        } else {
            row
        };
        let hover = c("sidebarRowHover").unwrap_or(sidebar.blended(sidebar_row_selected, 0.55));
        let sidebar_row_hover = if hover.distance(sidebar) < 0.025 {
            sidebar.blended(ink, 0.055)
        } else {
            hover
        };
        let sidebar_text = c("sidebarForeground").unwrap_or(text).ensuring_contrast(
            sidebar_row_selected,
            5.5,
            ink,
        );
        let sidebar_muted = c("sidebarMutedForeground")
            .unwrap_or(text_dim)
            .ensuring_contrast(sidebar, 4.0, sidebar_text);
        let line = |key: &str, alpha: f64| match c(key).or_else(|| c("border")) {
            Some(border) => border.with_alpha(alpha),
            None if dark => hairline.with_alpha(alpha),
            None => surfaces.card_border.thinned(alpha),
        };

        let code = c("codeBackground").unwrap_or(pick(canvas.blended(BLACK, 0.20), column));
        let code_background = if code.distance(card) < 0.025 {
            pick(canvas.blended(BLACK, 0.22), column.blended(BLACK, 0.03))
        } else {
            code
        };
        let code_foreground = c("codeForeground")
            .unwrap_or_else(|| accent.ensuring_contrast(code_background, 5.5, text));

        // Red and amber are also small text, so both must be readable on every surface they can sit on.
        let red_target = pick(WHITE, ThemeColor::rgb(0.45, 0.04, 0.06));
        let amber_target = pick(WHITE, ThemeColor::rgb(0.35, 0.18, 0.0));
        let red = c("error")
            .unwrap_or(pick(
                ThemeColor::rgb(0.96, 0.38, 0.38),
                ThemeColor::rgb(0.82, 0.16, 0.20),
            ))
            .ensuring_contrast(card, 4.5, red_target);
        let amber = c("warning")
            .unwrap_or(pick(
                ThemeColor::rgb(0.98, 0.72, 0.22),
                ThemeColor::rgb(0.76, 0.45, 0.02),
            ))
            .ensuring_contrast(card, 4.5, amber_target);
        let as_text = |color: ThemeColor, target| {
            color
                .ensuring_contrast(canvas, 4.5, target)
                .ensuring_contrast(column, 4.5, target)
        };

        Self {
            id: id.into(),
            name: name.into(),
            dark,
            canvas,
            toolbar,
            toolbar_border: line("toolbarBorder", pick_t(0.38, 0.75)),
            sidebar,
            sidebar_text,
            sidebar_muted,
            sidebar_row_hover,
            sidebar_row_selected,
            sidebar_border: line("sidebarBorder", pick_t(0.35, 0.70)),
            column,
            card,
            card_hover: surfaces.card_hover,
            card_border: surfaces.card_border,
            hairline,
            hairline_strong: surfaces.hairline_strong,
            text,
            text_dim,
            text_faint,
            accent,
            accent_foreground,
            code_background,
            code_foreground,
            blue: pick(
                ThemeColor::rgb(0.36, 0.56, 1.0),
                ThemeColor::rgb(0.14, 0.38, 0.86),
            ),
            indigo: pick(
                ThemeColor::rgb(0.48, 0.50, 0.98),
                ThemeColor::rgb(0.32, 0.34, 0.82),
            ),
            amber,
            green: pick(
                ThemeColor::rgb(0.30, 0.80, 0.52),
                ThemeColor::rgb(0.10, 0.54, 0.33),
            ),
            // Text too, on cards an agent works on, which have a wash of it: hence more contrast.
            purple: pick(
                ThemeColor::rgb(0.70, 0.48, 0.98),
                ThemeColor::rgb(0.48, 0.27, 0.82),
            )
            .ensuring_contrast(card, 5.5, ink),
            red,
            cyan: pick(
                ThemeColor::rgb(0.25, 0.78, 0.88),
                ThemeColor::rgb(0.06, 0.50, 0.62),
            ),
            amber_text: as_text(amber, amber_target),
            red_text: as_text(red, red_target),
            selection_fill: ink.with_alpha(pick_t(0.12, 0.10)),
            selection_border: ink.with_alpha(0.24),
            focus_ring: ink.with_alpha(pick_t(0.32, 0.30)),
        }
    }
}

/// Columns stay deep and calm, only just lifted from the canvas, so cards stand out on them.
fn dark_surfaces(canvas: ThemeColor, c: impl Fn(&str) -> Option<ThemeColor>) -> Surfaces {
    let muted = c("muted")
        .or_else(|| c("surface"))
        .unwrap_or(canvas.blended(WHITE, 0.05));
    let lifted = canvas.blended(muted, 0.32);
    let column = if lifted.distance(canvas) < 0.022 {
        canvas.blended(WHITE, 0.032)
    } else {
        lifted
    };
    let raised = c("secondary")
        .or_else(|| c("surfaceRaised"))
        .unwrap_or(column.blended(WHITE, 0.08));
    let card = if raised.distance(column) < 0.06 {
        column.blended(WHITE, 0.075)
    } else {
        raised
    };
    let hover = c("accentSurface")
        .or_else(|| c("surfaceOverlay"))
        .unwrap_or(card.blended(WHITE, 0.06));
    let card_hover = if hover.distance(card) < 0.035 {
        card.blended(WHITE, 0.055)
    } else {
        hover
    };
    let (hairline, card_border, hairline_strong) = match c("border") {
        // A border too close to what it lies on would vanish: a white line stands in for it.
        Some(border) => {
            let line = |color: ThemeColor, on: ThemeColor, near: f64, white: f64, alpha: f64| {
                if color.distance(on) < near {
                    WHITE.with_alpha(white)
                } else {
                    color.with_alpha(alpha)
                }
            };
            (
                line(border, column, 0.06, 0.08, 0.38),
                line(border, card, 0.06, 0.13, 0.62),
                line(c("input").unwrap_or(border), card, 0.09, 0.20, 0.88),
            )
        }
        None => (
            WHITE.with_alpha(0.07),
            WHITE.with_alpha(0.12),
            WHITE.with_alpha(0.18),
        ),
    };
    Surfaces {
        column,
        card,
        card_hover,
        card_border,
        hairline,
        hairline_strong,
    }
}

fn light_surfaces(canvas: ThemeColor, c: impl Fn(&str) -> Option<ThemeColor>) -> Surfaces {
    let raw = c("muted")
        .or_else(|| c("secondary"))
        .unwrap_or(canvas.blended(BLACK, 0.04));
    let column = if raw.relative_luminance() > 0.94 {
        raw.blended(c("border").unwrap_or(BLACK), 0.25)
    } else {
        raw
    };
    let card = WHITE.blended(canvas, 0.10);
    let named = c("border");
    let border = named.unwrap_or(BLACK.with_alpha(0.10));
    Surfaces {
        column,
        card,
        card_hover: card.blended(c("accentSurface").unwrap_or(column), 0.42),
        card_border: border,
        // Black that stands in for a border is faint, and stays so.
        hairline: named.map_or(border.thinned(0.75), |border| border.with_alpha(0.75)),
        hairline_strong: c("input").unwrap_or(border.blended(BLACK, 0.14)),
    }
}
