//! Picking a status's or a column's colour: a few good ones, any colour, a hex value, or back to where it was.

use rune::{El, TextEdit, Tx, col, el, icon, row};
use rune_kit::{ColorPicker, Hsv, headless};

use super::{Button, Field, icons, rule, status_dot, touch_area};
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{TypeRole, radius};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swatch {
    pub name: &'static str,
    pub hex: &'static str,
}

const fn swatch(name: &'static str, hex: &'static str) -> Swatch {
    Swatch { name, hex }
}

/// The colours offered first, six to a row.
pub const PRESETS: [Swatch; 12] = [
    swatch("Slate", "#95A2B3"),
    swatch("Stone", "#8E8E93"),
    swatch("Blue", "#3B82F6"),
    swatch("Cyan", "#26B5CE"),
    swatch("Teal", "#14B8A6"),
    swatch("Green", "#22C55E"),
    swatch("Yellow", "#F2C94C"),
    swatch("Orange", "#F2994A"),
    swatch("Red", "#EB5757"),
    swatch("Pink", "#EC4899"),
    swatch("Purple", "#A855F7"),
    swatch("Indigo", "#5E6AD2"),
];

/// What the picker is for. The colour itself lives in the app's data.
#[derive(Clone, Debug)]
pub struct ColorChoice<'a> {
    /// The status or column.
    pub title: &'a str,
    /// Where its colour comes from, as "Synced from Linear (#F2C94C)".
    pub subtitle: Option<&'a str>,
    /// The colour on screen.
    pub color: ThemeColor,
    /// The colour someone picked, `None` while it has its own.
    pub custom: Option<ThemeColor>,
    /// What Reset goes back to, and what the button says.
    pub fallback: ThemeColor,
    pub reset_label: &'a str,
}

const COLUMNS: usize = 6;
const PADDING: f32 = 12.0;

/// The picker's own state: the hex value being typed.
#[derive(Clone, Debug, Default)]
pub struct ColorPickerState {
    pub hex: TextEdit,
}

impl ColorPickerState {
    /// For opening the picker on this colour.
    pub fn new(color: ThemeColor) -> Self {
        Self {
            hex: TextEdit::new(color.hex()),
        }
    }

    /// The colour typed, once it is a whole one.
    pub fn typed(&self) -> Option<ThemeColor> {
        let text = self.hex.text.trim();
        let digits = text.strip_prefix('#').unwrap_or(text);
        let whole = matches!(digits.len(), 3 | 6) && digits.chars().all(|c| c.is_ascii_hexdigit());
        whole.then(|| ThemeColor::parse(&format!("#{digits}")))?
    }

    fn show(&mut self, color: ThemeColor) {
        self.hex = TextEdit::new(color.hex());
    }
}

/// The body of the colour popover. `on_pick` gets the new colour, or `None` to go back to `fallback`.
pub fn status_color_picker<S: 'static>(
    theme: &Theme,
    state: &ColorPickerState,
    choice: &ColorChoice<'_>,
    access: fn(&mut S) -> &mut ColorPickerState,
    on_pick: impl Fn(&mut S, Option<ThemeColor>, &mut Tx) + Clone + 'static,
) -> El {
    let p = &theme.p;
    let side = theme.t.touch_target();
    let reset = choice.custom.map(|_| {
        let (on_pick, fallback) = (on_pick.clone(), choice.fallback);
        theme
            .ring(row())
            .w_full()
            .center_y()
            .gap(6.0)
            .py(2.0)
            .min_h(side)
            .radius(radius::SM)
            .hover_fill(p.ink().faded(0.06))
            .role("button")
            .label(choice.reset_label)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut S, tx: &mut Tx| {
                access(s).show(fallback);
                on_pick(s, None, tx);
            })
            .child(status_dot(fallback, 9.0))
            .child(theme.text(choice.reset_label, TypeRole::Meta, p.text_dim))
    });
    let pick = move |s: &mut S, color: ThemeColor, tx: &mut Tx| {
        access(s).show(color);
        on_pick(s, Some(color), tx);
    };
    // A swatch's room for a finger is the gap to the next one.
    let gap = if side > 0.0 { 0.0 } else { 6.0 };
    let width = (side * COLUMNS as f32).max(190.0);
    let swatches = PRESETS.chunks(COLUMNS).map(|line| {
        row().gap(gap).children(line.iter().filter_map(|preset| {
            let color = ThemeColor::parse(preset.hex)?;
            let on = choice
                .custom
                .is_some_and(|custom| custom.hex() == preset.hex);
            let pick = pick.clone();
            Some(
                swatch_button(theme, preset, color, on)
                    .on_press(move |s: &mut S, tx: &mut Tx| pick(s, color, tx)),
            )
        }))
    });
    let (typed, commit) = (state.typed(), pick.clone());
    let unchanged = typed.map(ThemeColor::hex) == choice.custom.map(ThemeColor::hex);
    let apply = {
        let pick = pick.clone();
        move |s: &mut S, tx: &mut Tx| {
            if let Some(color) = access(s).typed() {
                pick(s, color, tx);
            }
        }
    };
    let ThemeColor { r, g, b, .. } = choice.color;
    let hsv = Hsv::from_srgb([r as f32, g as f32, b as f32]);
    let commit = move |s: &mut S, hsv: Hsv, tx: &mut Tx| {
        let [r, g, b] = hsv.to_srgb().map(f64::from);
        commit(s, ThemeColor::rgb(r, g, b), tx);
    };
    let any = ColorPicker::new(hsv)
        .label("Any color")
        .size(width, 96.0)
        .on_commit(commit.clone())
        .build(&theme.kit);
    let any = hue_touch_area(any, hsv, side, commit);
    let hex = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            el().w(theme.t.scaled(100.0)).child(
                Field::new("Hex color", &state.hex)
                    .placeholder("#RRGGBB")
                    .role(TypeRole::Mono)
                    .padding(8.0, 4.0)
                    .invalid(typed.is_none() && !state.hex.text.is_empty() && !state.hex.focused)
                    .on_edit(move |s: &mut S| &mut access(s).hex)
                    .on_submit(apply.clone())
                    .build(theme),
            ),
        )
        .child(
            Button::secondary("Apply")
                .disabled(typed.is_none() || unchanged)
                .on_press(apply)
                .build(theme),
        );
    col()
        .w(theme.t.scaled(214.0).max(width + 2.0 * PADDING))
        .gap(10.0)
        .padding(PADDING)
        .child(
            col()
                .gap(2.0)
                .child(theme.strong(choice.title, TypeRole::Body, p.text))
                .children(
                    choice
                        .subtitle
                        .map(|text| theme.text(text, TypeRole::Meta, p.text_dim)),
                ),
        )
        .child(
            col()
                .gap(gap)
                .role("group")
                .label("Presets")
                .children(swatches),
        )
        .child(rule(theme))
        .child(any)
        .child(hex)
        .children(reset.map(|reset| col().w_full().gap(10.0).child(rule(theme)).child(reset)))
}

/// Rune draws the hue strip 12 points tall, at the foot of its picker. For a finger, a clear strip of `side` lies over
/// it, from the square above it down. The keyboard and a screen reader use the one that is drawn.
fn hue_touch_area<S: 'static>(
    picker: El,
    hsv: Hsv,
    side: f32,
    on_commit: impl Fn(&mut S, Hsv, &mut Tx) + 'static,
) -> El {
    /// Under the square: Rune's gap, and the strip with the room for its thumb.
    const DRAWN: f32 = 10.0 + 14.0;
    if side <= DRAWN {
        return picker;
    }
    let strip = headless::ColorPicker::new(hsv)
        .on_commit(on_commit)
        .wire_hue(el().key("hue-touch"))
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(side)
        .focusable(false)
        .a11y_hidden();
    col().pb(side - DRAWN).child(picker).child(strip)
}

fn swatch_button(theme: &Theme, preset: &Swatch, color: ThemeColor, on: bool) -> El {
    let p = &theme.p;
    let (width, edge) = if on {
        (1.25, p.text.faded(0.65))
    } else {
        (0.5, p.hairline_strong.faded(0.5))
    };
    let check = on.then(|| {
        icon(&icons::CHECKMARK, theme.t.icon_size(TypeRole::Micro))
            .color(color.contrasting_foreground().color())
            .a11y_hidden()
    });
    let face = el()
        .size(24.0, 24.0)
        .center()
        .radius(radius::MD)
        .fill(color.color())
        .border(width, edge)
        .hover_border(p.focus_ring.color())
        .children(check);
    theme
        .ring(touch_area(theme, face))
        .role("button")
        .label(preset.name)
        .help(format!("{} ({})", preset.name, preset.hex))
        .checked(on)
        .focusable(true)
        .press_on_return()
}
