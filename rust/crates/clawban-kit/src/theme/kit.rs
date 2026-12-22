//! What a component is built with: the palette, the tokens, and both as a `rune_kit::Kit`.

use rune::{Color, El, TextStyle, text};
use rune_kit::{Kit, PaletteFocus, PaletteSeed};

use super::{Palette, ThemeColor};
use crate::tokens::{SEMIBOLD, Tokens, TypeRole, radius};

/// A palette and a type scale, resolved. Build one when either changes and hand it to every component.
#[derive(Clone)]
pub struct Theme {
    /// The colours.
    pub p: Palette,
    /// The sizes.
    pub t: Tokens,
    /// The same theme for the Rune components this kit builds on.
    pub kit: Kit,
}

impl Default for Theme {
    fn default() -> Self {
        Self::new(Palette::CLASSIC, Tokens::MAC)
    }
}

impl Theme {
    pub fn new(p: Palette, t: Tokens) -> Self {
        let kit = rune_kit(&p, t);
        Self { p, t, kit }
    }

    /// Text in one of the type roles, on one line. Add `.wrap()` for a sentence.
    pub fn text(&self, content: impl Into<String>, role: TypeRole, color: ThemeColor) -> El {
        self.styled(content, self.t.font(role), color)
    }

    /// Text in a role, semibold.
    pub fn strong(&self, content: impl Into<String>, role: TypeRole, color: ThemeColor) -> El {
        self.styled(content, self.t.font_weight(role, SEMIBOLD), color)
    }

    pub fn styled(&self, content: impl Into<String>, style: TextStyle, color: ThemeColor) -> El {
        text(content.into()).font(style).color(color.color())
    }

    /// Text in a colour that is already Rune's.
    pub(crate) fn styled_ink(&self, content: String, style: TextStyle, ink: Color) -> El {
        text(content).font(style).color(ink)
    }

    /// The keyboard focus ring every control draws.
    pub(crate) fn ring(&self, el: El) -> El {
        el.focus_ring(2.0, 1.0, self.p.accent.color())
    }
}

fn rune_kit(p: &Palette, t: Tokens) -> Kit {
    // Rune derives its colours from opaque ones, and the classic theme's text is translucent white.
    let over = |color: ThemeColor| p.card.blended(color.with_alpha(1.0), color.a).color();
    let mut kit = Kit::from_palette_focus(
        PaletteSeed {
            bg: p.canvas.color(),
            fg: over(p.text),
            accent: p.accent.color(),
        },
        PaletteFocus::Custom(p.accent.color()),
    );
    let ink = |alpha: f64| p.ink().with_alpha(alpha).color();
    let c = &mut kit.c;
    c.bg_deep = p.sidebar.color();
    c.layer_01 = p.column.color();
    c.layer_02 = p.card.color();
    c.layer_03 = p.card_hover.color();
    c.bg_accent = p.accent.color();
    c.surface_float = p.card.color();
    (c.text_base, c.text_muted, c.text_faint) =
        (over(p.text), over(p.text_dim), over(p.text_faint));
    c.text_accent = p.accent.color();
    (c.icon_base, c.icon_muted, c.icon_faint) = (c.text_base, c.text_muted, c.text_faint);
    c.icon_accent = p.accent.color();
    c.border_muted = p.hairline.color();
    c.border_base = p.hairline_strong.color();
    c.border_strong = p.selection_border.color();
    c.hover = ink(0.06);
    c.pressed = ink(0.12);
    let state = |state: &mut rune_kit::StateColors, color: ThemeColor| {
        state.fg = color.color();
        state.bg = color.faded(0.12);
        state.border = color.faded(0.3);
    };
    state(&mut c.success, p.green);
    state(&mut c.warning, p.amber_text);
    state(&mut c.danger, p.red_text);
    state(&mut c.info, p.blue);

    let ty = &mut kit.ty;
    let body = t.font(TypeRole::Body);
    let meta = t.font(TypeRole::Meta);
    (ty.ui, ty.ui_compact, ty.body, ty.text_small) = (body, body, body, body);
    let strong = t.font_weight(TypeRole::Body, SEMIBOLD);
    (ty.ui_medium, ty.body_medium, ty.text_small_medium) = (strong, strong, strong);
    (ty.small, ty.text_xsmall) = (meta, meta);
    (ty.small_medium, ty.text_xsmall_medium) = (meta, meta);
    ty.mono = t.font(TypeRole::Mono);

    let r = &mut kit.radius;
    (r.xs, r.sm, r.md, r.lg, r.xl) = (radius::SM, radius::SM, radius::MD, radius::LG, radius::LG);
    kit.popover_escape = true;
    kit
}

/// Nothing drawn: for a border or fill that only shows while hovered.
pub(crate) const CLEAR: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};
