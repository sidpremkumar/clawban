//! The one thing on a board that is being typed: a card's title, a column's name or a new card.

use rune::{TextEdit, Tx};

use super::model::Id;
use super::state::BoardState;
use crate::ui::InlineName;

/// The key of the new card's text.
pub(crate) const NEW_CARD_KEY: &str = "new-card";

#[derive(Clone, Debug, Default)]
pub(crate) enum Editing {
    #[default]
    Nothing,
    Title {
        card: Id,
        name: InlineName,
    },
    Column {
        column: Id,
        name: InlineName,
    },
    NewCard {
        column: Id,
        title: Box<TextEdit>,
    },
}

impl Editing {
    /// The title of `card`, while it is edited.
    pub fn title(&self, id: &str) -> Option<&InlineName> {
        match self {
            Self::Title { card, name } if **card == *id && name.is_editing() => Some(name),
            _ => None,
        }
    }

    /// The name of `column`, while it is edited.
    pub fn column(&self, id: &str) -> Option<&InlineName> {
        match self {
            Self::Column { column, name } if **column == *id && name.is_editing() => Some(name),
            _ => None,
        }
    }

    pub fn new_card(&self, id: &str) -> Option<&TextEdit> {
        match self {
            Self::NewCard { column, title } if **column == *id => Some(title),
            _ => None,
        }
    }

    pub fn name_mut(&mut self) -> Option<&mut InlineName> {
        match self {
            Self::Title { name, .. } | Self::Column { name, .. } => Some(name),
            _ => None,
        }
    }

    pub fn new_card_mut(&mut self) -> Option<&mut TextEdit> {
        match self {
            Self::NewCard { title, .. } => Some(title),
            _ => None,
        }
    }
}

impl BoardState {
    /// Edits a card's title where it stands. The new one comes back as `BoardEvent::CardNamed`.
    pub fn begin_title(&mut self, card: &str, title: &str, tx: &mut Tx) {
        let mut name = InlineName::Idle;
        name.begin(title, tx);
        let card = card.into();
        self.editing = Editing::Title { card, name };
    }

    /// Edits a column's name. The new one comes back as `BoardEvent::ColumnNamed`.
    pub fn begin_column_name(&mut self, column: &str, tx: &mut Tx) {
        let Some(shown) = self.columns.iter().find(|each| *each.id == *column) else {
            return;
        };
        let mut name = InlineName::Idle;
        name.begin(&shown.title, tx);
        let column = shown.id.clone();
        self.editing = Editing::Column { column, name };
    }

    /// Opens a field for a new card at the end of `column`. Each title comes back as `BoardEvent::CardAdded`; the
    /// field stays for the next one until Escape.
    pub fn begin_new_card(&mut self, column: &str, tx: &mut Tx) {
        self.editing = Editing::NewCard {
            column: column.into(),
            title: Box::default(),
        };
        tx.focus(NEW_CARD_KEY, false);
    }

    /// The typed title, when there is one, and empties the field for the next.
    pub(crate) fn take_new_card(&mut self) -> Option<(Id, String)> {
        let Editing::NewCard { column, title } = &mut self.editing else {
            return None;
        };
        let text = title.text.trim().to_owned();
        if text.is_empty() {
            return None;
        }
        // Emptied rather than replaced: it keeps the focus for the next one.
        title.set_selection(0, title.text.len());
        title.insert("");
        Some((column.clone(), text))
    }

    /// The new card's field lost the focus: it goes, unless something is typed in it.
    pub(crate) fn leave_new_card(&mut self) {
        if let Editing::NewCard { title, .. } = &self.editing
            && title.text.trim().is_empty()
        {
            self.editing = Editing::Nothing;
        }
    }

    /// Closes whatever is being typed, unsaved. For Escape, and for a board that goes off screen.
    pub fn cancel_editing(&mut self) {
        self.editing = Editing::Nothing;
    }
}
