//! A name edited where it stands.

use rune::{El, TextEdit, Tx};

use super::Field;
use crate::theme::Theme;

/// A name's editor. Return, a click elsewhere or losing focus saves; Escape cancels.
#[derive(Clone, Debug, Default)]
pub enum InlineName {
    #[default]
    Idle,
    Editing {
        original: String,
        edit: Box<TextEdit>,
    },
}

/// The key of the field while it is being edited.
const KEY: &str = "inline-name";

impl InlineName {
    /// Opens the field on `name`, all of it selected, and puts the focus there.
    pub fn begin(&mut self, name: &str, tx: &mut Tx) {
        let mut edit = TextEdit::new(name);
        edit.set_selection(0, name.len());
        *self = Self::Editing {
            original: name.to_owned(),
            edit: Box::new(edit),
        };
        tx.focus(KEY, false);
    }

    pub const fn is_editing(&self) -> bool {
        matches!(self, Self::Editing { .. })
    }

    /// Closes the field. The new name, or `None` when it was cancelled, closed already or left as it was, so an
    /// untouched draft never overwrites a name that synced in meanwhile.
    pub fn end(&mut self, save: bool) -> Option<String> {
        match std::mem::take(self) {
            Self::Editing { original, edit } if save && edit.text != original => {
                Some(edit.text.to_string())
            }
            _ => None,
        }
    }
}

/// The field for a name being edited, or `shown` when it isn't. `on_name` gets the new name, once.
pub fn inline_name<S: 'static>(
    theme: &Theme,
    state: &InlineName,
    label: &str,
    lines: usize,
    shown: impl FnOnce() -> El,
    access: fn(&mut S) -> &mut InlineName,
    on_name: impl Fn(&mut S, String, &mut Tx) + Clone + 'static,
) -> El {
    let InlineName::Editing { edit, .. } = state else {
        return shown();
    };
    let end = move |save: bool| {
        let on_name = on_name.clone();
        move |s: &mut S, tx: &mut Tx| {
            if let Some(name) = access(s).end(save) {
                on_name(s, name, tx);
            }
        }
    };
    Field::new(label, edit)
        .placeholder(label)
        .key(KEY)
        .lines(1, lines)
        .padding(5.0, 3.0)
        .fill(theme.p.ink().with_alpha(0.06))
        .on_optional_edit(move |s: &mut S| match access(s) {
            InlineName::Editing { edit, .. } => Some(edit),
            InlineName::Idle => None,
        })
        .on_submit(end(true))
        .on_escape(end(false))
        .on_focus_lost(end(true))
        .build(theme)
}
