//! Buttons in three tiers.

use rune::{Color, El, Icon, Spring, Tx, icon, row};

use super::Wire;
use crate::effects::spinner;
use crate::theme::{CLEAR, Theme, ThemeColor};
use crate::tokens::{SEMIBOLD, TypeRole, radius};

/// SwiftUI's `.snappy(duration: 0.22)`.
const SNAPPY: Spring = Spring::from_response(0.22, 0.85);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Filled with the accent: the one thing this view is for. One per view.
    Primary,
    /// A hairline border and a quiet fill.
    Secondary,
    /// A bare icon that lights up under the pointer.
    Icon,
}

/// `Button::primary("Save").on_press(|s: &mut App, _| s.save()).build(&theme)`.
pub struct Button {
    tier: Tier,
    label: String,
    icon: Option<&'static Icon>,
    tint: Option<ThemeColor>,
    selected: Option<bool>,
    disabled: bool,
    busy: bool,
    help: Option<String>,
    shortcut: Option<&'static str>,
    key: Option<String>,
    press: Option<Wire>,
}

impl Button {
    fn new(tier: Tier, label: impl Into<String>) -> Self {
        Self {
            tier,
            label: label.into(),
            icon: None,
            tint: None,
            selected: None,
            disabled: false,
            busy: false,
            help: None,
            shortcut: None,
            key: None,
            press: None,
        }
    }

    pub fn primary(label: impl Into<String>) -> Self {
        Self::new(Tier::Primary, label)
    }

    pub fn secondary(label: impl Into<String>) -> Self {
        Self::new(Tier::Secondary, label)
    }

    /// An icon alone. The label is its tooltip and what a screen reader says.
    pub fn icon(icon: &'static Icon, label: impl Into<String>) -> Self {
        let label = label.into();
        Self {
            icon: Some(icon),
            help: Some(label.clone()),
            ..Self::new(Tier::Icon, label)
        }
    }

    pub fn tier(mut self, tier: Tier) -> Self {
        self.tier = tier;
        self
    }

    /// An icon before the label.
    pub fn leading(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A colour with a meaning (red to delete, amber to warn) in place of the theme's own.
    pub fn tint(mut self, tint: ThemeColor) -> Self {
        self.tint = Some(tint);
        self
    }

    /// Makes it a button that stays on or off.
    pub fn selected(mut self, on: bool) -> Self {
        self.selected = Some(on);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Its work is running: a spinner in place of the icon, and no second press.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// The keys that do the same, written after the label.
    pub fn shortcut(mut self, keys: &'static str) -> Self {
        self.shortcut = Some(keys);
        self
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn on_press<S: 'static>(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.press = Some(Box::new(move |el| el.on_press(f)));
        self
    }

    pub fn build(self, theme: &Theme) -> El {
        let look = Look::of(self.tier, self.tint, self.selected == Some(true), theme);
        let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
        let glyph = theme.t.icon_size(TypeRole::Meta);
        let ink = |el: El| match look.hover_ink {
            Some(hover) => el.color(look.ink).group_color(hover),
            None => el.color(look.ink),
        };
        let lead = if self.busy {
            Some(spinner(look.ink, glyph * 0.8, 1.4))
        } else {
            self.icon.map(|each| ink(icon(each, glyph)).a11y_hidden())
        };
        let mut button = row()
            .role("button")
            .label(self.label.clone())
            .center()
            .gap(5.0)
            .shrink_by(0.0)
            .radius(look.radius)
            .fill(look.fill)
            .border(1.0, look.border)
            .hover_group()
            .children(lead);
        button = match self.tier {
            Tier::Icon => button.size(theme.t.icon_button(), theme.t.icon_button()),
            tier => button
                .px(if tier == Tier::Primary { 10.0 } else { 9.0 })
                .py(4.5)
                .min_h(theme.t.control_height())
                .child(theme.styled_ink(self.label, style, look.ink).max_lines(1))
                .children(self.shortcut.map(|keys| {
                    let keys =
                        theme.styled_ink(keys.to_owned(), theme.t.font(TypeRole::Micro), look.ink);
                    keys.opacity(0.78).a11y_hidden()
                })),
        };
        let least = theme.t.touch_target();
        if least > 0.0 {
            button = button.min_w(least);
        }
        if let Some(key) = self.key {
            button = button.key(key);
        }
        if let Some(help) = self.help {
            button = button.help(help);
        }
        if let Some(on) = self.selected {
            button = button.checked(on);
        }
        if self.disabled || self.busy {
            let dimmed = if self.tier == Tier::Icon { 0.4 } else { 0.45 };
            return button.disabled(true).busy(self.busy).opacity(if self.busy {
                0.75
            } else {
                dimmed
            });
        }
        button = theme
            .ring(button)
            .focusable(true)
            .press_on_return()
            .hover_fill(look.hover)
            .press_fill(look.pressed)
            .hover_border(look.hover_border)
            .hover_motion(SNAPPY, SNAPPY);
        if self.tier != Tier::Icon {
            button = button.press_scale(0.97);
        }
        match self.press {
            Some(press) => press(button),
            None => button,
        }
    }
}

/// The colours of `ActionButtonStyle`.
struct Look {
    radius: f32,
    ink: Color,
    hover_ink: Option<Color>,
    fill: Color,
    hover: Color,
    pressed: Color,
    border: Color,
    hover_border: Color,
}

impl Look {
    fn of(tier: Tier, tint: Option<ThemeColor>, on: bool, theme: &Theme) -> Self {
        let p = &theme.p;
        let ink = p.ink();
        match tier {
            Tier::Primary => {
                let fill = tint.unwrap_or(p.accent);
                let on_fill = tint.map_or(p.accent_foreground, ThemeColor::contrasting_foreground);
                Self {
                    radius: radius::MD,
                    ink: on_fill.color(),
                    hover_ink: None,
                    fill: fill.faded(0.9),
                    hover: fill.color(),
                    pressed: fill.faded(0.78),
                    border: CLEAR,
                    hover_border: CLEAR,
                }
            }
            Tier::Secondary => {
                let (fill, hover, pressed) = match tint {
                    Some(tint) => (
                        tint.faded(if on { 0.10 } else { 0.05 }),
                        tint.faded(0.10),
                        tint.faded(0.16),
                    ),
                    None if on => (
                        p.selection_fill.color(),
                        p.selection_fill.color(),
                        ink.faded(0.12),
                    ),
                    None => (ink.faded(0.03), ink.faded(0.08), ink.faded(0.12)),
                };
                let hover_border = tint.map_or(p.selection_border.color(), |tint| tint.faded(0.48));
                let border = tint.map_or(p.hairline_strong.color(), |tint| tint.faded(0.30));
                Self {
                    radius: radius::MD,
                    ink: tint.unwrap_or(p.text).color(),
                    hover_ink: None,
                    fill,
                    hover,
                    pressed,
                    border: if on { hover_border } else { border },
                    hover_border,
                }
            }
            Tier::Icon => {
                let bright = tint.unwrap_or(p.text).color();
                let quiet = tint.map_or(p.text_dim.color(), |tint| tint.faded(0.85));
                let base = tint.unwrap_or(ink);
                let (fill, hover, pressed) = match (on, tint) {
                    (true, Some(tint)) => (tint.faded(0.14), tint.faded(0.18), tint.faded(0.22)),
                    (true, None) => (
                        p.selection_fill.color(),
                        p.selection_fill.color(),
                        ink.faded(0.16),
                    ),
                    (false, _) => (CLEAR, base.faded(0.09), base.faded(0.14)),
                };
                let border = if on {
                    tint.map_or(p.selection_border.color(), |tint| tint.faded(0.45))
                } else {
                    CLEAR
                };
                Self {
                    radius: radius::SM,
                    ink: if on { bright } else { quiet },
                    hover_ink: Some(bright),
                    fill,
                    hover,
                    pressed,
                    border,
                    hover_border: border,
                }
            }
        }
    }
}
