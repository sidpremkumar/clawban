//! The iPhone app's look: Clawban Classic, dark and a little lighter than on the Mac.

use std::rc::Rc;

use clawban_kit::theme::{Palette, Theme, ThemeColor};
use clawban_kit::tokens::{Tokens, Zoom};
use rune::Cx;

const WHITE: ThemeColor = ThemeColor::WHITE;

const fn hex(rgb: u32) -> ThemeColor {
    ThemeColor::rgb(part(rgb, 16), part(rgb, 8), part(rgb, 0))
}

const fn part(rgb: u32, shift: u32) -> f64 {
    ((rgb >> shift) & 0xFF) as f64 / 255.0
}

/// The accent, purple and green, light enough for small text.
pub const ACCENT_TEXT: ThemeColor = hex(0x7D_9DFF);
pub const WORKING_TEXT: ThemeColor = hex(0xB8_97FF);
/// Studio Workflows' colour, the one board whose colour the palette hasn't got.
pub const SKY: ThemeColor = hex(0x4D_B8E6);

/// The colours of the app's screens. `canvas` is behind everything, `toolbar` is a bar, `sidebar` is a sheet.
pub const PALETTE: Palette = Palette {
    canvas: hex(0x0E_0E11),
    toolbar: hex(0x12_1215),
    sidebar: hex(0x14_1418),
    column: hex(0x14_1418),
    card: hex(0x1A_1A1F),
    card_hover: hex(0x21_2127),
    card_border: WHITE.with_alpha(0.10),
    hairline: WHITE.with_alpha(0.10),
    text: WHITE.with_alpha(0.92),
    text_dim: WHITE.with_alpha(0.60),
    text_faint: WHITE.with_alpha(0.50),
    accent: hex(0x5C_85FF),
    blue: hex(0x5C_85FF),
    purple: hex(0xA8_7BFF),
    amber: hex(0xFA_B838),
    amber_text: hex(0xFA_B838),
    green: hex(0x4D_CC85),
    red: hex(0xFF_7A7A),
    red_text: hex(0xFF_7A7A),
    ..Palette::CLASSIC
};

/// The theme at the text size set in the phone's Settings.
pub fn theme<S>(cx: &Cx<S>) -> Rc<Theme> {
    at_zoom(Zoom::new(cx.system_text_scale()))
}

pub fn at_zoom(zoom: Zoom) -> Rc<Theme> {
    Rc::new(Theme::new(PALETTE, Tokens::IPHONE.zoomed(zoom)))
}
