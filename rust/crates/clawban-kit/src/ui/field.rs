//! Text fields, drawn as a flat well sunk into the panel.

use rune::{Color, El, TextEdit, Tx, el, text_input};
use rune_kit::headless;

use super::Wire;
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{TypeRole, radius};

/// `Field::new("Name", &s.name).on_edit(|s: &mut App| &mut s.name).build(&theme)`.
pub struct Field<'a> {
    label: String,
    edit: &'a TextEdit,
    placeholder: String,
    role: TypeRole,
    weight: Option<f32>,
    lines: (usize, usize),
    fill: Option<ThemeColor>,
    pad: (f32, f32),
    disabled: bool,
    invalid: bool,
    autofocus: bool,
    secure: bool,
    key: String,
    wires: Vec<Wire>,
}

impl<'a> Field<'a> {
    /// The label is what a screen reader calls it; nothing draws it.
    pub fn new(label: impl Into<String>, edit: &'a TextEdit) -> Self {
        let label = label.into();
        Self {
            key: format!("field-{label}"),
            label,
            edit,
            placeholder: String::new(),
            role: TypeRole::Body,
            weight: None,
            lines: (1, 1),
            fill: None,
            pad: (8.0, 6.0),
            disabled: false,
            invalid: false,
            autofocus: false,
            secure: false,
            wires: Vec::new(),
        }
    }

    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn role(mut self, role: TypeRole) -> Self {
        self.role = role;
        self
    }

    /// Another weight than the role's own, for a name edited where it stands.
    pub fn weight(mut self, weight: f32) -> Self {
        self.weight = Some(weight);
        self
    }

    /// Grows with its text from `min` lines to `max`, then scrolls. Return still submits.
    pub fn lines(mut self, min: usize, max: usize) -> Self {
        self.lines = (min.max(1), max.max(min).max(1));
        self
    }

    pub fn fill(mut self, fill: ThemeColor) -> Self {
        self.fill = Some(fill);
        self
    }

    pub fn padding(mut self, x: f32, y: f32) -> Self {
        self.pad = (x, y);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Shows dots for what is typed, and never puts it on the clipboard.
    pub fn secure(mut self) -> Self {
        self.secure = true;
        self
    }

    /// The key of the text itself, for `Tx::focus`.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

    fn wire(mut self, f: impl FnOnce(El) -> El + 'static) -> Self {
        self.wires.push(Box::new(f));
        self
    }

    pub fn on_edit<S: 'static>(
        self,
        f: impl for<'s> Fn(&'s mut S) -> &'s mut TextEdit + 'static,
    ) -> Self {
        self.wire(|el| el.on_edit(f))
    }

    /// For a field whose text is gone once it closes.
    pub(crate) fn on_optional_edit<S: 'static>(
        self,
        f: impl for<'s> Fn(&'s mut S) -> Option<&'s mut TextEdit> + 'static,
    ) -> Self {
        self.wire(|el| el.on_edit_opt(f))
    }

    pub fn on_submit<S: 'static>(self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.wire(|el| el.on_submit(f))
    }

    pub fn on_escape<S: 'static>(self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.wire(|el| el.on_escape(f))
    }

    pub fn on_focus_lost<S: 'static>(self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.wire(|el| el.on_focus_lost(f))
    }

    pub fn build(self, theme: &Theme) -> El {
        let p = &theme.p;
        let style = match self.weight {
            Some(weight) => theme.t.font_weight(self.role, weight),
            None => theme.t.font(self.role),
        };
        let line = style.line_px();
        let (min, max) = self.lines;
        let mut input = text_input(self.edit, style)
            .key(self.key)
            .label(self.label)
            .color(p.text.color())
            .placeholder(self.placeholder, p.text_faint.color())
            .caret(p.accent.color(), p.accent.faded(0.35))
            .w_full()
            .min_w(0.0)
            .no_focus_ring()
            .invalid(self.invalid)
            .disabled(self.disabled);
        input = if max == 1 {
            input.single_line()
        } else {
            input
                .min_h(line * min as f32)
                .max_h(line * max as f32)
                .return_inserts_newline(false)
        };
        if self.secure {
            input = input.secure();
        }
        if self.autofocus {
            input = input.autofocus();
        }
        if !self.disabled {
            input = self.wires.into_iter().fold(input, |el, wire| wire(el));
        }
        let border: Color = if self.invalid {
            p.red_text.color()
        } else if self.edit.focused {
            p.focus_ring.color()
        } else {
            p.hairline_strong.color()
        };
        let (x, y) = self.pad;
        headless::TextField::textbox_container(el())
            .w_full()
            .px(x)
            .py(y)
            .min_h(theme.t.control_height())
            .center_y()
            .radius(radius::MD)
            .fill(self.fill.unwrap_or(p.canvas).color())
            .border(1.0, border)
            .opacity(if self.disabled { 0.45 } else { 1.0 })
            .child(input)
    }
}
