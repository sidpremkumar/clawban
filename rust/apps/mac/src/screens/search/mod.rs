//! Find Agent (⌘K): any card with an agent, by its title, issue, board or pull request. Below them, the cards without
//! an agent and the boards that match too.

mod find;

#[cfg(test)]
mod goldens;
mod results;
mod scenes;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use clawban_domain::ids::BoardId;
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, Field, SheetChrome, icons};
use rune::{Cx, El, Key, KeyEvent, TextEdit, Tx, col, el, row};

use super::Screen;
use crate::shell::command::Command;
use crate::shell::route::{About, Route};
use crate::shell::state::AppState;
use find::Found;

const FIELD: &str = "search-field";
/// How many more agents each "Show more" brings.
const STEP: usize = 60;

pub struct Search {
    query: TextEdit,
    /// The result the arrows are on; the first when it is gone.
    picked: Option<Found>,
    limit: usize,
    last: RefCell<Option<Searched>>,
}

/// The last search and what it was made from. The order of the agents is as old as that: it settles while the window is
/// open.
struct Searched {
    query: String,
    /// The boards and cards as they were. Kept alive by the engine only, for as long as they are the newest.
    view: Weak<View>,
    /// The board on show, which comes first.
    board: Option<BoardId>,
    found: Rc<[Found]>,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            query: TextEdit::default(),
            picked: None,
            limit: STEP,
            last: RefCell::default(),
        }
    }
}

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(Search::default()),
    scenes: scenes::ALL,
    ..Screen::new(Route::Search, ("search", "Find an Agent"), view)
};

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let blank = Search::default();
    let search = app.search().unwrap_or(&blank);
    let found = app.found();
    let picked = search.current(&found);
    let is_agent = matches!(picked, Some(Found::Agent(_)));

    let clear = (!search.query.text.is_empty()).then(|| {
        Button::icon(&icons::XMARK_CIRCLE_FILL, "Clear")
            .key("search-clear")
            .on_press(|app: &mut AppState, tx: &mut Tx| {
                app.search_for(String::new());
                tx.focus(FIELD, false);
            })
            .build(&theme)
    });
    let field = Field::new("Find an agent", &search.query)
        .placeholder("Find an agent by title, Linear id, board, PR number or PR URL")
        .key(FIELD)
        .autofocus()
        .on_edit(|app: &mut AppState| &mut app.search_mut().query)
        .on_submit(|app: &mut AppState, tx| app.open_found(tx))
        .on_escape(|app: &mut AppState, _| app.sheet = None)
        .build(&theme);
    let body = col()
        .w_full()
        .h_full()
        .gap(10.0)
        .padding(16.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(el().grow(1.0).min_w(0.0).child(field))
                .children(clear),
        )
        .child(results::list(
            app,
            &theme,
            &found,
            picked.as_ref(),
            search.limit,
        ));
    let label = match picked {
        Some(Found::Card(_)) => "Open Card",
        Some(Found::Board(_)) => "Open Board",
        _ => "Open Chat",
    };
    let open = Button::primary(label)
        .key("search-open")
        .disabled(picked.is_none())
        .on_press(|app: &mut AppState, tx| app.open_found(tx));
    let close = Button::secondary("Close")
        .key("close-sheet")
        .on_press(|app: &mut AppState, _: &mut Tx| app.sheet = None);
    let sheet = SheetChrome::new("Find an Agent", open)
        .icon(&icons::SEARCH)
        .subtitle("Jump to any card with an agent, on any board.")
        .cancel(close)
        .footer(footer(&theme, picked.is_some(), is_agent))
        .build(&theme, body);
    el().key("search")
        .w_full()
        .h_full()
        .on_mount(|app: &mut AppState, tx: &mut Tx| {
            let text = match app.sheet.as_ref().map(|sheet| &sheet.about) {
                Some(About::Text(text)) => text.clone(),
                _ => String::new(),
            };
            app.search_for(text);
            tx.focus_when_shown(FIELD, false);
        })
        .on_key_preview(|app: &mut AppState, ev: &KeyEvent, tx| match ev.key {
            Key::Down => app.step_found(true, tx),
            Key::Up => app.step_found(false, tx),
            Key::Enter if ev.mods.cmd => {
                app.show_found_on_board(tx);
                true
            }
            _ => false,
        })
        .child(sheet)
}

fn footer(theme: &Theme, is_something: bool, is_agent: bool) -> El {
    let keys = "↩ open · ⌘↩ board · esc close";
    row()
        .center_y()
        .gap(8.0)
        .child(theme.text(keys, TypeRole::Meta, theme.p.text_faint))
        .child(
            Button::secondary("Show on Board")
                .key("search-board")
                .disabled(!is_something)
                .on_press(|app: &mut AppState, tx| app.show_found_on_board(tx))
                .build(theme),
        )
        .child(
            Button::icon(&icons::OPEN_OUT, "Open the agent in the app it runs in")
                .key("search-app")
                .disabled(!is_agent)
                .on_press(|app: &mut AppState, tx| app.open_found_in_its_app(tx))
                .build(theme),
        )
}

impl Search {
    /// The result Return opens.
    fn current(&self, found: &[Found]) -> Option<Found> {
        let picked = self.picked.filter(|picked| found.contains(picked));
        picked.or_else(|| found.first().copied())
    }
}

impl AppState {
    fn search(&self) -> Option<&Search> {
        self.screens.get()
    }

    fn search_mut(&mut self) -> &mut Search {
        let Some(search) = self.screens.get_mut() else {
            unreachable!("the screen's `init` put it there");
        };
        search
    }

    /// Starts over with this text.
    fn search_for(&mut self, text: String) {
        *self.search_mut() = Search {
            query: TextEdit::new(&text),
            ..Search::default()
        };
    }

    /// What the query finds. It is only searched for again when the query or the boards changed.
    fn found(&self) -> Rc<[Found]> {
        let (Some(search), Some(view)) = (self.search(), self.view()) else {
            return Rc::default();
        };
        let mut last = search.last.borrow_mut();
        let is_same = |last: &&Searched| {
            search.query.text == last.query
                && last.board == self.selected
                && std::ptr::eq(last.view.as_ptr(), Arc::as_ptr(&view))
        };
        if let Some(last) = last.as_ref().filter(is_same) {
            return Rc::clone(&last.found);
        }
        let query = search.query.text.to_string();
        let found: Rc<[Found]> = find::find(self, &view, &query).into();
        *last = Some(Searched {
            query,
            view: Arc::downgrade(&view),
            board: self.selected,
            found: Rc::clone(&found),
        });
        found
    }

    fn pick_found(&mut self, found: Found) {
        self.search_mut().picked = Some(found);
    }

    fn step_found(&mut self, forward: bool, tx: &mut Tx) -> bool {
        let all = self.found();
        let current = self.search().and_then(|search| search.current(&all));
        let Some(at) = all.iter().position(|each| Some(*each) == current) else {
            return false;
        };
        let next = if forward {
            (at + 1).min(all.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        let search = self.search_mut();
        search.picked = Some(all[next]);
        let agents = all.iter().filter(|f| matches!(f, Found::Agent(_))).count();
        if next < agents {
            search.limit = search.limit.max(next + 1);
        }
        tx.scroll_into_view(all[next].key());
        true
    }

    fn current_found(&self) -> Option<Found> {
        self.search()?.current(&self.found())
    }

    /// An agent's chat, a card or a board.
    fn open_found(&mut self, tx: &mut Tx) {
        let Some(found) = self.current_found() else {
            return;
        };
        self.sheet = None;
        let command = match found {
            Found::Agent(card) => Command::OpenAgent(card),
            Found::Card(card) => Command::OpenCard(card),
            Found::Board(board) => Command::OpenBoard(board),
        };
        self.run(command, tx);
    }

    fn show_found_on_board(&mut self, tx: &mut Tx) {
        let Some(found) = self.current_found() else {
            return;
        };
        self.sheet = None;
        let command = match found {
            Found::Agent(card) | Found::Card(card) => Command::OpenCard(card),
            Found::Board(board) => Command::OpenBoard(board),
        };
        self.run(command, tx);
    }

    fn open_found_in_its_app(&mut self, tx: &mut Tx) {
        if let Some(Found::Agent(card)) = self.current_found() {
            self.sheet = None;
            self.run(Command::OpenAgentApp(card), tx);
        }
    }
}
