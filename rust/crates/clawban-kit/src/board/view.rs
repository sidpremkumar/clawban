//! The board's elements, and the handlers that feed [`BoardState`].
//!
//! Each card hears its own drag. Rune keeps a held drag going while its card is scrolled out of a virtual column, as
//! long as the card's key is still in the list.
//!
//! The board takes keyboard focus, not the cards, so focus outlives a card's row. It names the focused card as its
//! active descendant.

use std::rc::Rc;

use rune::{Cx, DragAutoScroll, El, Key, KeyEvent, ScrollPos, ScrollSnapType, Tx, el, row};

use super::card_view::OnCard;
use super::column::column;
use super::drag::DragState;
use super::face::{CardFace, CardPress};
use super::floating::{in_flight, in_hand};
use super::frames::Scroll;
use super::height::column_width;
use super::metrics::COLUMN_GAP;
use super::model::{BoardCard, BoardEvent, CardMove, ColumnLook, ColumnPress, Id, MovingColumn};
use super::moving::make_room;
use super::state::{BOARD_SCROLL_KEY, BoardKey, BoardState};
use crate::theme::Theme;
use crate::tokens::Platform;

/// Beside the first and the last column.
pub(super) const SIDE: f32 = 14.0;
/// Over and under the columns.
pub(super) const PAD: f32 = 12.0;

type OnMove<S> = Rc<dyn Fn(&mut S, &CardMove, &mut Tx)>;
type OnEvent<S> = Rc<dyn Fn(&mut S, &BoardEvent, &mut Tx)>;
type Faces = Rc<dyn Fn(&str) -> Option<Rc<CardFace>>>;

/// Shows a [`BoardState`] kept somewhere in the app's state `S`.
pub struct Board<S: 'static> {
    wiring: Wiring<S>,
    moving: Option<MovingColumn>,
}

pub(super) struct Wiring<S: 'static> {
    /// Finds the board in the app's state; `None` ignores the event.
    pub access: fn(&mut S) -> Option<&mut BoardState>,
    on_move: OnMove<S>,
    /// `None` leaves out every control but the cards themselves.
    pub on_event: Option<OnEvent<S>>,
    faces: Faces,
    pub looks: Rc<dyn Fn(&str) -> ColumnLook>,
    pub selected: Option<Id>,
    pub lively: bool,
    /// The column in hand, which is drawn larger.
    pub enlarged: Option<Id>,
    /// Another width than the theme's, for every column.
    column_width: Option<f32>,
    /// Whether columns have their buttons. Cards can be pressed either way.
    controls: bool,
    /// What an empty column says.
    pub empty: Rc<str>,
    pub theme: Rc<Theme>,
}

impl<S: 'static> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Self {
            access: self.access,
            on_move: self.on_move.clone(),
            on_event: self.on_event.clone(),
            faces: self.faces.clone(),
            looks: self.looks.clone(),
            selected: self.selected.clone(),
            lively: self.lively,
            enlarged: self.enlarged.clone(),
            column_width: self.column_width,
            controls: self.controls,
            empty: self.empty.clone(),
            theme: self.theme.clone(),
        }
    }
}

impl<S: 'static> Wiring<S> {
    /// Runs a handler on the board and tells the app about a finished move.
    pub fn run(
        &self,
        s: &mut S,
        tx: &mut Tx,
        f: impl FnOnce(&mut BoardState, &mut Tx) -> Option<CardMove>,
    ) {
        let Some(board) = (self.access)(s) else {
            return;
        };
        if let Some(mv) = f(board, tx) {
            (self.on_move)(s, &mv, tx);
        }
    }

    pub fn column_width(&self) -> f32 {
        self.column_width
            .unwrap_or_else(|| column_width(self.theme.t))
    }

    /// Whether columns can be coloured, added to and collapsed: someone has to hear about it.
    pub fn has_controls(&self) -> bool {
        self.controls && self.on_event.is_some()
    }

    pub fn send(&self, s: &mut S, event: BoardEvent, tx: &mut Tx) {
        if let Some(on_event) = &self.on_event {
            on_event(s, &event, tx);
        }
    }

    pub fn open(&self, s: &mut S, card: &Id, tx: &mut Tx) {
        let (card, press) = (card.clone(), CardPress::Open);
        self.send(s, BoardEvent::Card { card, press }, tx);
    }

    /// What `card` says. Just its title, when the app has nothing more on it.
    pub fn face(&self, card: &BoardCard) -> Rc<CardFace> {
        (self.faces)(&card.id).unwrap_or_else(|| Rc::new(CardFace::new(card.title.clone())))
    }

    /// What a card's controls do. The board opens the title's field itself.
    pub fn card_press(&self) -> Option<OnCard<S>> {
        self.on_event.as_ref()?;
        let wiring = self.clone();
        Some(Rc::new(move |s, card, press, tx| {
            if press != CardPress::EditTitle {
                let card = card.clone();
                return wiring.send(s, BoardEvent::Card { card, press }, tx);
            }
            wiring.run(s, tx, |board, tx| {
                let shown = board.shown(card)?;
                let title = wiring.face(shown).title.clone();
                board.begin_title(card, &title, tx);
                None
            });
        }))
    }

    pub fn column_press(
        &self,
        column: &Id,
        press: ColumnPress,
    ) -> impl Fn(&mut S, &mut Tx) + 'static {
        let (wiring, column) = (self.clone(), column.clone());
        move |s, tx| {
            if let (ColumnPress::Collapse(on), Some(board)) = (press, (wiring.access)(s)) {
                board.set_collapsed(&column, on);
            }
            let column = column.clone();
            wiring.send(s, BoardEvent::Column { column, press }, tx);
        }
    }
}

impl<S: 'static> Board<S> {
    pub fn new(access: fn(&mut S) -> Option<&mut BoardState>) -> Self {
        Self {
            wiring: Wiring {
                access,
                on_move: Rc::new(|_, _, _| {}),
                on_event: None,
                faces: Rc::new(|_| None),
                looks: Rc::new(|_| ColumnLook::default()),
                selected: None,
                lively: false,
                enlarged: None,
                column_width: None,
                controls: true,
                empty: "No cards".into(),
                theme: Rc::default(),
            },
            moving: None,
        }
    }

    /// Called once per finished move. The board shows the move already; make it in the app's own data here.
    pub fn on_move(mut self, f: impl Fn(&mut S, &CardMove, &mut Tx) + 'static) -> Self {
        self.wiring.on_move = Rc::new(f);
        self
    }

    /// Called for everything else someone does. Without it the board has cards to look at and move, and no controls.
    pub fn on_event(mut self, f: impl Fn(&mut S, &BoardEvent, &mut Tx) + 'static) -> Self {
        self.wiring.on_event = Some(Rc::new(f));
        self
    }

    /// What each card says. Give its [`BoardCard`] the height [`card_height`](super::card_height) works out from the
    /// same face. A card without one shows its title.
    pub fn faces(mut self, f: impl Fn(&str) -> Option<Rc<CardFace>> + 'static) -> Self {
        self.wiring.faces = Rc::new(f);
        self
    }

    /// How each column looks.
    pub fn looks(mut self, f: impl Fn(&str) -> ColumnLook + 'static) -> Self {
        self.wiring.looks = Rc::new(f);
        self
    }

    /// The card whose details are open.
    pub fn selected(mut self, card: Option<Id>) -> Self {
        self.wiring.selected = card;
        self
    }

    /// A light circles each card while its agent works.
    pub fn lively(mut self, on: bool) -> Self {
        self.wiring.lively = on;
        self
    }

    /// Makes every open column this wide instead of [`column_width`]: a share of the screen, on an iPhone. Work out the
    /// cards' heights for a card [`CARD_INSET`](super::CARD_INSET) narrower on each side.
    pub fn column_width(mut self, width: f32) -> Self {
        self.wiring.column_width = Some(width);
        self
    }

    /// `false` leaves out the columns' own buttons (colour, add, collapse, "Add card") and keeps the cards' presses.
    pub fn column_controls(mut self, shown: bool) -> Self {
        self.wiring.controls = shown;
        self
    }

    /// What a column without cards says, instead of "No cards".
    pub fn empty_text(mut self, text: impl Into<Rc<str>>) -> Self {
        self.wiring.empty = text.into();
        self
    }

    /// Draws the board in this theme rather than the classic one.
    pub fn theme(mut self, theme: Rc<Theme>) -> Self {
        self.wiring.theme = theme;
        self
    }

    /// The column the app drags by its header: the others make room for it, and the board scrolls when it is held near
    /// a side. Meanwhile [`BoardFrames::column`](super::BoardFrames::column) says where each column would be with none
    /// in hand.
    pub fn moving_column(mut self, moving: Option<MovingColumn>) -> Self {
        self.wiring.enlarged = moving.as_ref().map(|moving| moving.column.clone());
        self.moving = moving;
        self
    }

    pub fn build(self, state: &BoardState, cx: &Cx<S>) -> El {
        let wiring = self.wiring;
        let columns = state.columns().iter();
        let columns: Vec<_> = columns.map(|each| column(&wiring, state, each)).collect();
        let columns = match &self.moving {
            Some(moving) => make_room(&wiring, state, moving, columns),
            None => probed(state, columns),
        };
        let mut strip = row()
            .key(BOARD_SCROLL_KEY)
            .w_full()
            .h_full()
            .scroll_x()
            .scroll_drag_auto_scroll(edge_scroll(self.moving.is_some() || is_dragging(state)))
            .on_scroll_offset_state(scroll_handler(&wiring, None, 0))
            .child(
                row()
                    .h_full()
                    .gap(COLUMN_GAP)
                    .px(SIDE)
                    .py(PAD)
                    .children(columns),
            );
        // A finger's scroll comes to rest on a column, but not while a held card scrolls the board.
        if wiring.theme.t.platform == Platform::IPhone && state.floating().is_none() {
            strip = strip
                .scroll_snap_type(ScrollSnapType::x_mandatory())
                .scroll_padding(SIDE);
        }
        let (keys, focus) = (wiring.clone(), wiring.clone());
        el().key("board")
            .role("group")
            .label("Board")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .clip_soft(0.0)
            .fill(wiring.theme.p.canvas.color())
            .drawn_rect_into(&state.frames.board)
            .focusable(true)
            .no_focus_ring()
            .active_descendant(
                state
                    .focused()
                    .map_or_else(String::new, |card| card.to_string()),
            )
            .on_focus_change(move |s: &mut S, gained, tx| {
                focus.run(s, tx, |board, tx| {
                    board.focus_changed(gained, tx);
                    None
                });
            })
            .on_key(move |s: &mut S, key, tx| on_key(&keys, s, key, tx))
            .child(strip)
            .children(in_flight(&wiring, state))
            .children(in_hand(&wiring, state, cx.is_reduced_motion()))
    }
}

/// How the board and its columns scroll under a card held near their edges: from 56 points in, up to the Swift board's
/// 18 points a tick. Only once something is lifted, so a press near an edge scrolls nothing.
pub(super) fn edge_scroll(dragging: bool) -> DragAutoScroll {
    DragAutoScroll::new(56.0, 18.0 * 60.0).on_pointer_drag(dragging)
}

pub(super) fn is_dragging(state: &BoardState) -> bool {
    matches!(state.drag(), DragState::Dragging { .. })
}

/// Has each column tell where it is drawn.
pub(super) fn probed(state: &BoardState, columns: Vec<El>) -> Vec<El> {
    let both = columns.into_iter().zip(state.columns());
    both.map(|(shell, column)| match state.frames.probe(&column.id) {
        Some(probe) => shell.drawn_rect_into(&probe.column),
        None => shell,
    })
    .collect()
}

pub(super) fn scroll_handler<S: 'static>(
    wiring: &Wiring<S>,
    column: Option<Id>,
    axis: usize,
) -> impl Fn(&mut S, ScrollPos, &mut Tx) + 'static {
    let wiring = wiring.clone();
    move |s, pos, tx| {
        let to = Scroll {
            offset: pos.offset[axis],
            max: pos.max[axis],
        };
        wiring.run(s, tx, |board, tx| {
            board.scrolled(column.as_deref(), to, tx);
            None
        });
    }
}

/// Arrows move focus from card to card. Space picks the focused card up; then arrows move it, Space or Return drops it
/// and Escape puts it back.
fn on_key<S: 'static>(wiring: &Wiring<S>, s: &mut S, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(board) = (wiring.access)(s) else {
        return false;
    };
    if event.mods.cmd || event.mods.ctrl || event.mods.alt {
        return false;
    }
    let step = match &event.key {
        Key::Up => Some(BoardKey::Up),
        Key::Down => Some(BoardKey::Down),
        Key::Left => Some(BoardKey::Left),
        Key::Right => Some(BoardKey::Right),
        Key::Home => Some(BoardKey::Home),
        Key::End => Some(BoardKey::End),
        _ => None,
    };
    let space = matches!(&event.key, Key::Text(typed) if typed == " ");
    if board.is_lifted() {
        match (step, &event.key) {
            (Some(step), _) => board.step_lifted(step, tx),
            (None, Key::Escape) => board.cancel(tx),
            (None, key) if space || *key == Key::Enter => {
                wiring.run(s, tx, |board, tx| board.toggle_lift(None, tx))
            }
            // Nothing else gets through while a card is up, Tab least of all.
            _ => tx.live_only(),
        }
        return true;
    }
    // A control inside a card has the focus: its keys are its own.
    if tx.focused() != Some("board") {
        return false;
    }
    match step {
        Some(step) => board.step_focus(step, tx),
        None if space => {
            let card = board.focused();
            board.toggle_lift(card.as_deref(), tx);
        }
        None if event.key == Key::Enter && wiring.on_event.is_some() => {
            if let Some(card) = board.focused() {
                wiring.open(s, &card, tx);
            }
        }
        None => return false,
    }
    true
}
