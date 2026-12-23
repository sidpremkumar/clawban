//! The parts every screen is made of.
//!
//! A component is a small builder: plain values in, and `build(&theme)` returns an `El`. Each control names itself to
//! a screen reader, takes keyboard focus and is pressed with Space or Return.

use rune::{El, el};

use crate::theme::Theme;

mod badge;
mod board_icon;
mod button;
mod color_picker;
mod field;
pub mod icons;
mod inline_name;
mod overlay;
mod sheet;
mod states;
mod toast;

#[cfg(test)]
mod tests;

pub use badge::{Chip, Pill, mono_badge, status_dot};
pub use board_icon::{BoardIcon, board_icon};
pub use button::{Button, Tier};
pub use color_picker::{ColorChoice, ColorPickerState, PRESETS, Swatch, status_color_picker};
pub use field::Field;
pub(crate) use inline_name::name_field;
pub use inline_name::{InlineName, inline_name};
pub use overlay::{PopoverTrigger, help_card, popover, segmented};
pub use sheet::{SheetChrome, panel_row, panel_section, rule, workspace_header};
pub use states::{DryRunNotice, EmptyState, ErrorState, LoadingState};
pub use toast::{Toast, ToastAction, ToastCenter, ToastId, ToastTone, toasts};

/// "1 PR", "3 PRs": how every count is written and spoken.
pub fn counted(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

/// Room for a finger around something drawn smaller: `face` stands in the middle of a square of
/// [`Tokens::touch_target`](crate::tokens::Tokens::touch_target), and what is pressed is the square. On a Mac it is
/// `face` itself.
fn touch_area(theme: &Theme, face: El) -> El {
    let side = theme.t.touch_target();
    if side <= 0.0 {
        return face;
    }
    el().min_w(side)
        .min_h(side)
        .center()
        .shrink_by(0.0)
        .child(face)
}

/// Handlers a component was given, to be put on the element that needs them.
type Wire = Box<dyn FnOnce(rune::El) -> rune::El>;
