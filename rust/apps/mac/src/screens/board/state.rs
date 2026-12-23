//! What the board keeps for itself: the kit's board and what it was drawn from, the filter, and what is open over it.
//!
//! The engine's data can change between two frames, so the kit's board is brought up to date in two places: where a
//! change is heard, which sends the claw after cards that moved, and before drawing, for whatever nobody told us about.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::board::card_refs;
use clawban_domain::ids::{BoardId, CardId, ColumnId, MissionId};
use clawban_domain::pr::PrDetails;
use clawban_domain::pr::list::PrFilter;
use clawban_engine::command::UiCommand;
use clawban_engine::query::{Seen, View, mission_filter};
use clawban_kit::board::{BoardState, CardFace, ColumnLook, Id};
use clawban_kit::theme::Theme;
use clawban_kit::ui::ColorPickerState;
use clawban_store::settings::Settings;
use rune::{TextEdit, Tx};

use super::columns::{Faces, Filter};
use super::face::Site;
use super::header_drag::{self, HeaderDrag};
use super::words::Now;
use super::{prs, refs};
use crate::shell::scroll;
use crate::shell::state::AppState;

/// Beside the first column, in the kit's board.
const SIDE: f32 = 14.0;

/// What is open over the board. One at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popover {
    /// The other cards that wait.
    More,
    /// The cards behind a count, under the control with this key.
    Refs {
        anchor: &'static str,
        filter: card_refs::Filter,
        mission: Option<MissionId>,
    },
    Color(ColumnId),
    Pulls(PrFilter),
}

#[derive(Default)]
pub struct BoardScreen {
    canvas: RefCell<Canvas>,
    /// The board the search is on, and whether it shows its closed columns. Another board starts without either.
    filter: Option<(BoardId, bool)>,
    pub search: TextEdit,
    pub popover: Option<Popover>,
    pub pulls: prs::Lists,
    pub refs: refs::Lists,
    /// What the arrow keys are on in the open popover.
    pub picked: usize,
    pub picker: ColorPickerState,
    pub header: HeaderDrag,
    /// When something the board says in minutes is next out of date, on Rune's clock.
    next_minute: Option<f64>,
    /// The user wants less motion, as the last frame found the Mac.
    pub still: Cell<bool>,
}

/// The kit's board, and what it was made from.
#[derive(Default)]
pub struct Canvas {
    pub state: BoardState,
    pub looks: Rc<HashMap<Id, ColumnLook>>,
    pub faces: Rc<HashMap<Id, Rc<CardFace>>>,
    kept: Faces,
    stamp: Option<Stamp>,
    /// How far the board that was on show before had been scrolled.
    left: Option<(BoardId, f32)>,
}

/// Everything the board is drawn from. The same stamp means the same board.
#[derive(Clone)]
struct Stamp {
    view: Arc<View>,
    settings: Arc<Settings>,
    theme: Rc<Theme>,
    board: BoardId,
    filter: Filter,
    mission: Option<MissionId>,
    starting: Vec<CardId>,
    pulls: Rc<[PrDetails]>,
    minute: i64,
}

impl Stamp {
    fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.view, &other.view)
            && Arc::ptr_eq(&self.settings, &other.settings)
            && Rc::ptr_eq(&self.theme, &other.theme)
            && (self.board, self.mission) == (other.board, other.mission)
            && self.minute == other.minute
            && Rc::ptr_eq(&self.pulls, &other.pulls)
            && self.filter == other.filter
            && self.starting == other.starting
    }
}

/// How far a board is scrolled sideways. The kit tells where its first column is, which comes to the same.
fn scrolled(state: &BoardState) -> Option<f32> {
    let [left, ..] = state.frames().board()?;
    let first = state.columns().first()?;
    let [x, ..] = state.frames().column(&first.id)?;
    Some((left + SIDE - x).max(0.0))
}

impl BoardScreen {
    pub fn canvas(&self) -> std::cell::Ref<'_, Canvas> {
        self.canvas.borrow()
    }

    pub fn canvas_mut(&mut self) -> &mut Canvas {
        self.canvas.get_mut()
    }

    pub fn filter(&self, board: BoardId) -> Filter {
        match self.filter {
            Some((of, show_done)) if of == board => Filter {
                search: self.search.text.to_string(),
                show_done,
            },
            _ => Filter::default(),
        }
    }

    pub fn set_filter(&mut self, board: BoardId, filter: &Filter) {
        if *self.search.text != *filter.search {
            self.search = TextEdit::new(filter.search.clone());
        }
        self.filter = Some((board, filter.show_done));
    }

    /// Opens a popover, or closes it when it is the one that is open.
    pub fn toggle(&mut self, popover: Popover) {
        self.popover = (self.popover != Some(popover)).then_some(popover);
        self.picked = 0;
    }
}

/// Finds the kit's board in the app.
pub fn access(app: &mut AppState) -> Option<&mut BoardState> {
    Some(&mut app.board_screen_mut()?.canvas_mut().state)
}

/// The same for a field, which always has a text to edit.
pub fn board_or_new(app: &mut AppState) -> &mut BoardScreen {
    if app.board_screen().is_none() {
        app.screens.insert(BoardScreen::default());
    }
    match app.board_screen_mut() {
        Some(screen) => screen,
        // It was just put there.
        None => Box::leak(Box::default()),
    }
}

impl AppState {
    pub fn board_screen(&self) -> Option<&BoardScreen> {
        self.screens.get::<BoardScreen>()
    }

    pub fn board_screen_mut(&mut self) -> Option<&mut BoardScreen> {
        self.screens.get_mut::<BoardScreen>()
    }

    /// The time, and what else the engine's questions about cards need.
    pub fn seen_here(&self) -> Seen<'_> {
        let agents = self.agents();
        Seen {
            now: self.now(),
            pulls: agents.map_or(&[], |a| &a.pulls),
            starting: agents.map_or(&[], |a| &a.starting),
        }
    }

    fn stamp(&self) -> Option<Stamp> {
        let (view, board) = (self.view()?, self.selected?);
        view.board(board)?;
        let seen = self.seen_here();
        Some(Stamp {
            mission: mission_filter(&self.ui(), &view, board),
            view,
            settings: self.settings(),
            theme: self.theme(),
            board,
            filter: self.board_screen()?.filter(board),
            starting: seen.starting.to_vec(),
            pulls: self.agents()?.pulls.clone(),
            minute: seen.now.unix_millis() / 60_000,
        })
    }

    /// Brings the kit's board up to date. With a `tx`, the claw goes after cards that changed column.
    pub fn sync_board(&self, tx: Option<&mut Tx>) {
        let (Some(new), Some(screen)) = (self.stamp(), self.board_screen()) else {
            return;
        };
        let canvas = &mut *screen.canvas.borrow_mut();
        if canvas.stamp.as_ref().is_some_and(|old| old.is(&new)) {
            return;
        }
        let Some(board) = new.view.board(new.board) else {
            return;
        };
        let old = canvas.stamp.take();
        if old
            .as_ref()
            .is_none_or(|o| !Rc::ptr_eq(&o.theme, &new.theme))
        {
            canvas.kept.forget();
        }
        let seen = self.seen_here();
        let facts = new.view.facts(board, seen);
        let site = Site {
            on: board.with(&facts),
            now: Now::of(self),
            pulls: seen.pulls,
            starting: seen.starting,
        };
        let drawn = canvas.kept.draw(
            &new.view,
            site,
            (&new.filter, new.mission),
            &new.settings.appearance,
            &new.theme,
        );
        // Another board, or another look at this one, is simply there.
        let is_same = old
            .as_ref()
            .filter(|o| o.board == new.board && o.filter == new.filter && o.mission == new.mission);
        let (columns, collapsed) = (drawn.columns, drawn.collapsed);
        let ids: Vec<Id> = columns.iter().map(|c| c.id.clone()).collect();
        match (tx, is_same) {
            (Some(tx), Some(old)) => {
                let travellers = travellers(old, &new);
                let still = screen.still.get();
                canvas.state.update_columns(columns, &travellers, still, tx);
            }
            (_, Some(_)) => canvas.state.set_columns(columns),
            (_, None) => {
                if let Some(old) = old.filter(|o| o.board != new.board) {
                    canvas.left = scrolled(&canvas.state).map(|x| (old.board, x));
                    canvas.state = BoardState::default();
                }
                canvas.state.set_columns(columns);
            }
        }
        for (id, collapsed) in ids.iter().zip(collapsed) {
            canvas.state.set_collapsed(id, collapsed);
        }
        canvas.faces = drawn.faces;
        canvas.looks = drawn.looks;
        canvas.stamp = Some(new);
    }

    /// Draws the board from the engine's data again even if that is as it was: a move it refused has to go back.
    pub fn redraw_board(&mut self, tx: &mut Tx) {
        if let Some(screen) = self.board_screen_mut()
            && let Some(stamp) = &mut screen.canvas_mut().stamp
        {
            stamp.minute = i64::MIN;
        }
        self.sync_board(Some(tx));
    }

    /// Remembers how far the board on show, or the one before it, was scrolled.
    pub fn save_scroll(&mut self, tx: &mut Tx) {
        let shown = self.selected;
        let Some(screen) = self.board_screen_mut() else {
            return;
        };
        let canvas = screen.canvas_mut();
        let left = canvas.left.take();
        let here = shown.zip(scrolled(&canvas.state));
        let is_here = canvas.stamp.as_ref().map(|s| s.board) == shown;
        for (board, x) in left.into_iter().chain(here.filter(|_| is_here)) {
            if let Some(command) = scroll::moved(&self.ui(), board, f64::from(x)) {
                self.apply(command, tx);
            }
        }
    }

    /// The board came on show: it goes back to where the user left it, and to the card a notification was about.
    pub fn board_appeared(&mut self, tx: &mut Tx) {
        let left = self
            .board_screen_mut()
            .and_then(|s| s.canvas_mut().left.take());
        if let Some((board, x)) = left
            && let Some(UiCommand::ScrollX { board, x }) =
                scroll::moved(&self.ui(), board, f64::from(x))
        {
            self.apply(UiCommand::ScrollX { board, x }, tx);
        }
        let Some(board) = self.selected else { return };
        if let Some(screen) = self.board_screen_mut() {
            // One that was set to show a card on this board stays.
            if screen.filter.is_some_and(|(of, _)| of != board) {
                screen.popover = None;
            }
            let filter = screen.filter(board);
            screen.set_filter(board, &filter);
        }
        let x = scroll::offset(&self.ui(), board);
        if x > 0.0 {
            #[expect(clippy::cast_possible_truncation, reason = "a width in points")]
            tx.scroll_to_x("board-scroll", x as f32);
        }
        self.arm_minute(tx);
        self.refresh_agents(board, tx);
    }

    /// Something the board shows may have changed.
    pub fn board_changed(&mut self, tx: &mut Tx) {
        self.read_monitor();
        self.sync_board(Some(tx));
    }

    /// Has the board drawn again in a minute: it says how long agents have worked.
    pub fn arm_minute(&mut self, tx: &mut Tx) {
        let due = tx.clock() + 60.0;
        if let Some(screen) = self.board_screen_mut() {
            screen.next_minute = Some(due);
            tx.wake_at(due);
        }
    }

    /// Moves the claw on, and the minutes. Called when either is due.
    pub fn poll_board(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(screen) = self.board_screen_mut() else {
            return false;
        };
        let has_moved = screen.canvas_mut().state.poll(now);
        screen.canvas_mut().state.arm(tx);
        let has_landed = header_drag::poll(&mut screen.header, now, tx);
        has_moved | has_landed | self.poll_minute(now, tx)
    }

    /// A minute that ends while nobody can see the window waits until somebody can.
    fn poll_minute(&mut self, now: f64, tx: &mut Tx) -> bool {
        let due = self.board_screen_mut().and_then(|s| s.next_minute);
        let is_due = self.is_visible && due.is_some_and(|due| now >= due);
        if is_due {
            self.read_monitor();
            self.arm_minute(tx);
        }
        is_due
    }

    /// The window can be seen again: the minute that ended meanwhile is made up for.
    pub fn board_shown(&mut self, tx: &mut Tx) {
        self.poll_minute(tx.clock(), tx);
    }
}

/// Cards that came from another board or went to one.
fn travellers(old: &Stamp, new: &Stamp) -> Vec<Id> {
    let board = |view: &View, id: CardId| view.card(id).map(|card| card.board_id);
    let came = new.view.cards_on(new.board).filter(|card| {
        let from = board(&old.view, card.id);
        from.is_some_and(|from| from != new.board)
    });
    let went = old.view.cards_on(old.board).filter(|card| {
        let to = board(&new.view, card.id);
        to.is_some_and(|to| to != old.board)
    });
    came.chain(went).map(|c| c.id.to_string().into()).collect()
}
