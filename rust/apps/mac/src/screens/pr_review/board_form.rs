//! What is filled in in a review board's settings.

use rune::TextEdit;

/// A button of the review bar as it is edited.
pub struct ActionRow {
    pub id: String,
    pub symbol: Option<String>,
    pub title: TextEdit,
    pub command: TextEdit,
}

pub struct BoardForm {
    pub searches: TextEdit,
    pub shows_own: bool,
    pub actions: Vec<ActionRow>,
    /// "Stop Using as a Review Board…" was pressed.
    pub asks_to_stop: bool,
    /// What it had when it opened.
    first: Filled,
}

/// What the user can change in the form.
#[derive(PartialEq, Eq, Default)]
struct Filled {
    searches: String,
    shows_own: bool,
    actions: Vec<(String, Option<String>, String, String)>,
}

impl BoardForm {
    pub fn new(searches: String, shows_own: bool, actions: Vec<ActionRow>) -> Self {
        let mut form = Self {
            searches: TextEdit::new(searches),
            shows_own,
            actions,
            asks_to_stop: false,
            first: Filled::default(),
        };
        form.first = form.filled();
        form
    }

    /// Whether something in it isn't as it was when it opened.
    pub fn is_changed(&self) -> bool {
        self.filled() != self.first
    }

    fn filled(&self) -> Filled {
        let actions = self.actions.iter().map(|row| {
            (
                row.id.clone(),
                row.symbol.clone(),
                row.title.text.to_string(),
                row.command.text.to_string(),
            )
        });
        Filled {
            searches: self.searches.text.to_string(),
            shows_own: self.shows_own,
            actions: actions.collect(),
        }
    }
}
