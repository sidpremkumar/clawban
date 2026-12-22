//! The board's elements, and the handlers that feed [`BoardState`].
//!
//! Each card hears its own drag. Rune keeps a held drag going while its card is scrolled out of a virtual column, as
//! long as the card's key is still in the list.
//!
//! The board takes keyboard focus, not the cards, so focus outlives a card's row. It names the focused card as its
//! active descendant.

use std::rc::Rc;

use rune::machine::Attempt;
use rune::{
    AnimExt, Color, Cx, DragAutoScroll, El, GrowthSpec, Key, KeyEvent, Phase, ScrollPos,
    ScrollSpec, Spring, TextStyle, Transition, Tx, col, el, row, text,
};

use super::drag::DragState;
use super::frames::Scroll;
use super::metrics::{
    CARD_GAP, CARD_INSET, CARD_WIDTH, COLUMN_GAP, COLUMN_WIDTH, LIST_BOTTOM, LIST_TOP,
};
use super::model::{BoardCard, BoardColumn, CardMove, Id};
use super::stack::Stack;
use super::state::{BOARD_SCROLL_KEY, BoardKey, BoardState, LIFTED_SCALE, list_key};

// `Theme.springy`, and the springs of `BoardDragController`.
const SPRINGY: Spring = Spring::from_response(0.32, 0.78);
const SETTLE: Spring = Spring::from_response(0.26, 0.82);
const LEAN: Spring = Spring::from_response(0.28, 0.7);
const SWING_BACK: Spring = Spring::from_response(0.6, 0.32);
/// The claw holds a card from this far above its top (`CarryingClaw.pivot`), so it hangs and swings from there.
const PIVOT_ABOVE: f32 = 66.0;

/// The colours of the Swift app's classic theme.
mod palette {
    use rune::Color;

    pub fn canvas() -> Color {
        Color::srgb_u8(8, 8, 10)
    }
    pub fn column() -> Color {
        Color::srgb_u8(15, 15, 18)
    }
    pub fn card() -> Color {
        Color::srgb_u8(23, 23, 27)
    }
    pub const CARD_BORDER: Color = ink(0.09);
    pub const HAIRLINE: Color = ink(0.07);
    pub const FOCUS: Color = ink(0.32);
    pub const TEXT: Color = ink(0.92);
    pub const TEXT_FAINT: Color = ink(0.32);
    pub fn accent() -> Color {
        Color::srgb_u8(92, 133, 255)
    }

    const fn ink(alpha: f32) -> Color {
        Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: alpha,
        }
    }
}

type OnMove<S> = Rc<dyn Fn(&mut S, &CardMove, &mut Tx)>;

/// Shows a [`BoardState`] kept somewhere in the app's state `S`.
pub struct Board<S: 'static> {
    wiring: Wiring<S>,
}

struct Wiring<S: 'static> {
    /// Finds the board in the app's state; `None` ignores the event.
    access: fn(&mut S) -> Option<&mut BoardState>,
    on_move: OnMove<S>,
}

impl<S: 'static> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Self {
            access: self.access,
            on_move: self.on_move.clone(),
        }
    }
}

impl<S: 'static> Wiring<S> {
    /// Runs a handler on the board and tells the app about a finished move.
    fn run(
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
}

impl<S: 'static> Board<S> {
    pub fn new(access: fn(&mut S) -> Option<&mut BoardState>) -> Self {
        Self {
            wiring: Wiring {
                access,
                on_move: Rc::new(|_, _, _| {}),
            },
        }
    }

    /// Called once per finished move. The board shows the move already; make it in the app's own data here.
    pub fn on_move(mut self, f: impl Fn(&mut S, &CardMove, &mut Tx) + 'static) -> Self {
        self.wiring.on_move = Rc::new(f);
        self
    }

    pub fn build(self, state: &BoardState, cx: &Cx<S>) -> El {
        let wiring = self.wiring;
        let columns = state
            .columns()
            .iter()
            .map(|each| column(&wiring, state, each));
        let strip = row()
            .key(BOARD_SCROLL_KEY)
            .w_full()
            .h_full()
            .scroll_x()
            .scroll_drag_auto_scroll(edge_scroll(state))
            .on_scroll_offset_state(scroll_handler(&wiring, None, 0))
            .child(
                row()
                    .h_full()
                    .gap(COLUMN_GAP)
                    .px(14.0)
                    .py(12.0)
                    .children(columns),
            );
        let (keys, focus) = (wiring.clone(), wiring.clone());
        el().key("board")
            .role("group")
            .label("Board")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .clip_soft(0.0)
            .fill(palette::canvas())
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
            .children(floating(&wiring, state, cx.is_reduced_motion()))
    }
}

/// How the board and its columns scroll under a card held near their edges: from 56 points in, up to the Swift board's
/// 18 points a tick. Only once a card is lifted, so a press near an edge scrolls nothing.
fn edge_scroll(state: &BoardState) -> DragAutoScroll {
    let dragging = matches!(state.drag(), DragState::Dragging { .. });
    DragAutoScroll::new(56.0, 18.0 * 60.0).on_pointer_drag(dragging)
}

fn scroll_handler<S: 'static>(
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
        None => return false,
    }
    true
}

fn column<S: 'static>(wiring: &Wiring<S>, state: &BoardState, column: &BoardColumn) -> El {
    let gap = state.gap(&column.id);
    let held = !matches!(state.drag(), DragState::Settling { .. });
    let targeted = gap.is_some() && held;
    let (width, border) = if targeted {
        (1.25, palette::FOCUS)
    } else {
        (1.0, palette::HAIRLINE)
    };
    let mut shell = col()
        .key(format!("column-{}", column.id))
        .w(COLUMN_WIDTH)
        .h_full()
        .radius(8.0)
        .clip_soft(0.0)
        .fill(palette::column())
        .border(width, border)
        .child(header(column))
        .child(list(wiring, state, column, gap));
    if let Some(probe) = state.frames.probe(&column.id) {
        shell = shell.drawn_rect_into(&probe.column);
    }
    shell
}

fn header(column: &BoardColumn) -> El {
    row()
        .gap(7.0)
        .px(12.0)
        .pt(13.0)
        .pb(6.0)
        .items_center()
        .a11y_hidden()
        .child(el().size(7.0, 7.0).radius(3.5).fill(column.color))
        .child(
            text(&*column.title)
                .font(TextStyle::new(13.0, 600.0))
                .color(palette::TEXT),
        )
        .child(
            text(column.cards.len().to_string())
                .font(TextStyle::new(11.0, 400.0))
                .color(palette::TEXT_FAINT),
        )
}

/// A column's scroll view: the cards, and the gap where a held one will land.
fn list<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    column: &BoardColumn,
    gap: Option<usize>,
) -> El {
    let stack = state.stack(&column.id).cloned().unwrap_or_default();
    let hole = state.hole(&column.id);
    // A settling card is back in the column; its outline shows where, but nothing has to make room.
    let opens = gap.filter(|_| !matches!(state.drag(), DragState::Settling { .. }));
    let pitch = state.pitch();
    let height = stack.height(hole) + if opens.is_some() { pitch } else { 0.0 };
    let outline = gap.map(|index| {
        drop_gap(pitch - CARD_GAP)
            .key(format!("gap-{index}"))
            .absolute(CARD_INSET, LIST_TOP + stack.slot_top(index, hole))
    });
    let empty = (column.cards.is_empty() && gap.is_none()).then(|| {
        text("No cards")
            .font(TextStyle::new(12.0, 400.0))
            .color(palette::TEXT_FAINT)
            .absolute(20.0, 16.0)
    });

    let (floating, ring) = (state.floating().cloned(), state.ringed().cloned());
    let (cards, keys, heights) = (
        column.cards.clone(),
        column.cards.clone(),
        column.cards.clone(),
    );
    let (title, wires) = (column.title.clone(), wiring.clone());
    let rows = col()
        .key(format!("rows-{}", column.id))
        .w_full()
        .gap(CARD_GAP)
        .growth(GrowthSpec::default())
        .virtual_rows_key_with(
            cards.len(),
            100.0,
            move |_: &S, i, emit| emit(&keys[i].id),
            move |_: &S, i| {
                let hidden = floating.as_ref() == Some(&cards[i].id);
                let face = if hidden {
                    // It keeps its room and its handlers: the drag is its own, and it can be caught again as it lands.
                    el().w(CARD_WIDTH).h(cards[i].height)
                } else if ring.as_ref() == Some(&cards[i].id) {
                    card_face(&cards[i]).border(1.5, palette::FOCUS)
                } else {
                    card_face(&cards[i])
                };
                card(face, &wires, &cards[i], &title, i, cards.len())
                    .offset(
                        0.0,
                        if hidden {
                            0.0
                        } else {
                            Stack::shift(i, hole, opens, pitch)
                        },
                    )
                    .offset_motion(SPRINGY)
            },
        )
        .virtual_row_heights(move |_: &S, i| heights[i].height)
        .virtual_rows_version(state.version())
        .virtual_row_heights_version(state.version());
    let content = el()
        .w_full()
        .h(LIST_TOP + height + LIST_BOTTOM)
        .pt(LIST_TOP)
        .px(CARD_INSET)
        .children(outline)
        .children(empty)
        .child(rows);
    let mut list = col()
        .key(list_key(&column.id))
        .role("list")
        .label(format!("{}, {} cards", column.title, column.cards.len()))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        // Every height is known, so nothing above the view changes size under it.
        .no_scroll_anchor()
        .scroll_drag_auto_scroll(edge_scroll(state))
        .on_scroll_offset_state(scroll_handler(wiring, Some(column.id.clone()), 1))
        .child(content);
    if let Some(probe) = state.frames.probe(&column.id) {
        list = list.drawn_rect_into(&probe.list);
    }
    list
}

fn card<S: 'static>(
    face: El,
    wiring: &Wiring<S>,
    card: &BoardCard,
    column: &str,
    index: usize,
    count: usize,
) -> El {
    let action = |el: El, id: &'static str, label: &'static str, key: BoardKey| {
        let (wiring, card) = (wiring.clone(), card.id.clone());
        el.a11y_action(id, label, move |s: &mut S, tx| {
            wiring.run(s, tx, |board, tx| board.nudge(&card, key, tx));
        })
    };
    let (drag, id) = (wiring.clone(), card.id.clone());
    let face = face
        .key(&*card.id)
        .on_drag(move |s: &mut S, d, tx| {
            drag.run(s, tx, |board, tx| match d.phase {
                Phase::Down => {
                    board.pointer_down(&id, d.window_point(), [d.x, d.y], tx);
                    None
                }
                Phase::Move => {
                    board.pointer_moved(d.window_point(), tx);
                    None
                }
                Phase::Up => board.pointer_up(d.cancelled(), tx),
            });
        })
        .role("listitem")
        .role_description("card")
        .label(format!("{}, {column}", card.title))
        .description("Press Space to pick up")
        .position_in_set(index + 1, count)
        .transition(Transition::none());
    let face = action(face, "up", "Move up", BoardKey::Up);
    let face = action(face, "down", "Move down", BoardKey::Down);
    let face = action(face, "left", "Move to the previous column", BoardKey::Left);
    action(face, "right", "Move to the next column", BoardKey::Right)
}

fn card_face(card: &BoardCard) -> El {
    const PADDING: f32 = 12.0;
    const LINE: f32 = 17.0;
    let lines = ((card.height - 2.0 * PADDING) / LINE).max(1.0) as usize;
    let title = text(&*card.title)
        .font(TextStyle::new(13.0, 500.0))
        .color(palette::TEXT)
        .w_full()
        .max_lines(lines);
    el().w(CARD_WIDTH)
        .h(card.height)
        .padding(PADDING)
        .radius(8.0)
        .fill(palette::card())
        .border(1.0, palette::CARD_BORDER)
        .shadow(1.0, 5.0, Color::BLACK.alpha(0.16))
        .child(title)
}

/// Where a held card will land.
fn drop_gap(height: f32) -> El {
    el().w(CARD_WIDTH)
        .h(height)
        .radius(9.0)
        .fill(palette::accent().alpha(0.08))
        .border(1.2, palette::accent().alpha(0.55))
        .border_dash(5.0, 4.0)
        .a11y_hidden()
}

/// The card in hand, over everything: it follows the pointer, leans with its speed and springs into its slot.
fn floating<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    reduced_motion: bool,
) -> Option<El> {
    let id = state.floating()?;
    let carry = &state.carry;
    let held = carry.card.as_ref().filter(|card| card.id == *id)?;
    let settling = match state.drag() {
        DragState::Settling { attempt, .. } => Some(*attempt),
        _ => None,
    };
    let (travel, lean) = match (settling, carry.resting) {
        (Some(_), _) => (SETTLE, SETTLE),
        (None, true) => (SPRINGY, SWING_BACK),
        (None, false) => (SPRINGY, LEAN),
    };
    // The scale changes on every landing, however short the way, so its end is the landing's end.
    let scale = match settling {
        Some(attempt) => carry
            .scale
            .smooth_with(SETTLE.completion(u64::from(attempt.0))),
        None => carry.scale.smooth(SPRINGY),
    };
    let shadow = if settling.is_some() {
        (1.0, 6.0, 0.25)
    } else {
        (16.0, 48.0, 0.6)
    };
    let lift = carry.scale.clone();
    let done = wiring.clone();
    let face = card_face(held)
        .shadow(shadow.0, shadow.1, Color::BLACK.alpha(shadow.2))
        .live_scale(scale)
        .on_mount_any(move |tx| {
            lift.set(LIFTED_SCALE);
            tx.live_only();
        })
        .on_anim_complete(move |s: &mut S, token, _, tx| {
            let Ok(attempt) = u32::try_from(token) else {
                return;
            };
            done.run(s, tx, |board, tx| {
                board.settled(Attempt(attempt), tx);
                None
            });
        });
    let mut hanging = el()
        .origin(0.5, -PIVOT_ABOVE / held.height.max(1.0))
        .child(face);
    if !reduced_motion {
        hanging = hanging.live_rotation(carry.tilt.smooth(lean));
    }
    Some(
        el().key("floating-card")
            .absolute(0.0, 0.0)
            .live_offset(carry.origin.smooth(travel))
            .transition(Transition::none())
            .a11y_hidden()
            .hover_passes_below()
            .wheel_passes_below()
            .child(hanging),
    )
}
