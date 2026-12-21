//! What an app keeps for one board: the columns, the drag, and the live values the floating card follows.
//!
//! The pointer moves the floating card through `Live` values, so a move that doesn't open a new gap rebuilds nothing.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use rune::machine::Seq;
use rune::{Live, LiveRegion, Tx};

use super::drag::{Announcement, DragEffect, DragEvent, DragState, Held, step};
use super::frames::{BoardFrames, Rect, Scroll};
use super::metrics::CARD_GAP;
use super::model::{BoardCard, BoardColumn, CardMove, Id, Slot, apply_move};
use super::stack::{Hole, Stack};
use super::swing::{CardSwing, edge_speed};

/// How far the pointer travels before a press lifts a card.
const THRESHOLD: f32 = 4.0;
/// How much larger a carried card is.
pub(crate) const LIFTED_SCALE: f32 = 1.045;
pub(crate) const BOARD_SCROLL_KEY: &str = "board-scroll";

pub(crate) fn list_key(column: &str) -> String {
    format!("list-{column}")
}

/// A key the board acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoardKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
}

/// The floating card's live values, in the board's space.
#[derive(Debug)]
pub(crate) struct Carry {
    pub card: Option<BoardCard>,
    pub origin: Live<[f32; 2]>,
    /// Radians, clockwise.
    pub tilt: Live<f32>,
    pub scale: Live<f32>,
    /// The pointer stopped, so the lean follows a looser spring back to straight.
    pub resting: bool,
    swing: CardSwing,
    /// The pointer, in window points, and where it went down.
    pointer: [f32; 2],
    pressed: [f32; 2],
    /// From the card's top left to the pointer.
    grab: [f32; 2],
    /// When an edge last scrolled something.
    scrolled: Option<f64>,
}

impl Default for Carry {
    fn default() -> Self {
        Self {
            card: None,
            origin: Live::new([0.0; 2]),
            tilt: Live::new(0.0),
            scale: Live::new(1.0),
            resting: true,
            swing: CardSwing::default(),
            pointer: [0.0; 2],
            pressed: [0.0; 2],
            grab: [0.0; 2],
            scrolled: None,
        }
    }
}

/// One board's columns and interaction. Keep it in the app's state and show it with [`Board`](super::Board).
#[derive(Debug, Default)]
pub struct BoardState {
    columns: Vec<BoardColumn>,
    stacks: HashMap<Id, Stack>,
    /// Changes with the cards, so Rune scans a long column's keys and heights again only then.
    version: u64,
    drag: DragState,
    seq: Seq,
    /// The card the keyboard acts on. The board holds Rune's focus itself, so this outlives the card's row.
    focus: Option<Id>,
    /// Whether to outline it: the board has focus and the keyboard was used last.
    focus_ring: bool,
    pub(crate) frames: BoardFrames,
    pub(crate) carry: Carry,
}

impl BoardState {
    pub fn new(columns: Vec<BoardColumn>) -> Self {
        let mut state = Self::default();
        state.set_columns(columns);
        state
    }

    /// Shows new data. A drag goes on if its card hasn't moved; otherwise it ends where the data says.
    pub fn set_columns(&mut self, columns: Vec<BoardColumn>) {
        self.columns = columns;
        self.frames
            .set_columns(self.columns.iter().map(|column| &column.id));
        self.restack();
        let at = |state: &Self, card: &Id, slot: &Slot| state.find(card).as_ref() == Some(slot);
        let lost = match &self.drag {
            DragState::Idle => false,
            DragState::Pressed(held)
            | DragState::Dragging { held, .. }
            | DragState::Lifted { held, .. } => !at(self, &held.card, &held.from),
            DragState::Settling { card, at: slot, .. } => !at(self, card, slot),
        };
        if lost {
            step(&mut self.drag, DragEvent::Lost);
            return;
        }
        let known: Vec<(Id, usize)> = self
            .columns
            .iter()
            .map(|column| (column.id.clone(), self.others(&column.id)))
            .collect();
        let clamp = |slot: &mut Slot| match known.iter().find(|(id, _)| *id == slot.column) {
            Some((_, others)) => {
                slot.index = slot.index.min(*others);
                true
            }
            None => false,
        };
        match &mut self.drag {
            DragState::Dragging { target, .. } => {
                if !target.as_mut().is_none_or(clamp) {
                    *target = None;
                }
            }
            DragState::Lifted { held, target } => {
                if !clamp(target) {
                    *target = held.from.clone();
                }
            }
            _ => {}
        }
    }

    pub fn columns(&self) -> &[BoardColumn] {
        &self.columns
    }

    pub fn drag(&self) -> &DragState {
        &self.drag
    }

    pub fn frames(&self) -> &BoardFrames {
        &self.frames
    }

    /// Where a card is in the data.
    pub fn find(&self, card: &str) -> Option<Slot> {
        self.columns.iter().find_map(|column| {
            let index = column.cards.iter().position(|each| &*each.id == card)?;
            Some(Slot {
                column: column.id.clone(),
                index,
            })
        })
    }

    /// Shows a drag as if the pointer held it, for snapshots: the card's top left at `origin` in the board's space.
    pub fn pose_drag(&mut self, card: &str, target: Slot, origin: [f32; 2], tilt_degrees: f32) {
        let Some(from) = self.find(card) else { return };
        self.pick_up(&from);
        self.carry.origin.snap(origin);
        self.carry.tilt.snap(tilt_degrees.to_radians());
        self.carry.scale.snap(LIFTED_SCALE);
        self.carry.resting = false;
        self.drag = DragState::Dragging {
            held: Held {
                card: card.into(),
                from,
            },
            target: Some(target),
        };
    }

    fn restack(&mut self) {
        // Unique across boards: another board shown in this one's place must not pass for it.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.version = NEXT.fetch_add(1, Ordering::Relaxed);
        self.stacks = self
            .columns
            .iter()
            .map(|column| (column.id.clone(), Stack::new(&column.cards)))
            .collect();
    }

    fn held(&self) -> Option<&Held> {
        match &self.drag {
            DragState::Dragging { held, .. } | DragState::Lifted { held, .. } => Some(held),
            _ => None,
        }
    }

    fn card(&self, slot: &Slot) -> Option<&BoardCard> {
        self.columns
            .iter()
            .find(|column| column.id == slot.column)?
            .cards
            .get(slot.index)
    }

    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    pub(crate) fn stack(&self, column: &str) -> Option<&Stack> {
        self.stacks.get(column)
    }

    /// The held card's old place, in the column it came from.
    pub(crate) fn hole(&self, column: &str) -> Option<Hole> {
        let held = self.held().filter(|held| &*held.from.column == column)?;
        Some(Hole {
            index: held.from.index,
        })
    }

    /// Where the gap is open in `column`.
    pub(crate) fn gap(&self, column: &str) -> Option<usize> {
        let target = match &self.drag {
            DragState::Dragging { target, .. } => target.as_ref()?,
            DragState::Lifted { target, .. } => target,
            DragState::Settling { at, .. } => at,
            _ => return None,
        };
        (&*target.column == column).then_some(target.index)
    }

    /// The card drawn floating, and so not in its column.
    pub(crate) fn floating(&self) -> Option<&Id> {
        match &self.drag {
            DragState::Dragging { held, .. } | DragState::Lifted { held, .. } => Some(&held.card),
            DragState::Settling { card, .. } => Some(card),
            _ => None,
        }
    }

    /// The room a held card takes, with the gap under it.
    pub(crate) fn pitch(&self) -> f32 {
        self.carry
            .card
            .as_ref()
            .map_or(0.0, |card| card.height + CARD_GAP)
    }

    fn others(&self, column: &str) -> usize {
        self.stack(column)
            .map_or(0, |stack| stack.others(self.hole(column)))
    }

    /// The window rect of a slot, for the floating card to land in.
    fn landing(&self, slot: &Slot) -> Option<Rect> {
        let stack = self.stack(&slot.column)?;
        let height = self.carry.card.as_ref()?.height;
        self.frames.in_column(
            &slot.column,
            stack.slot_top(slot.index, self.hole(&slot.column)),
            height,
        )
    }

    /// The card under a window point, and its rect. Only inside a column's scroll view.
    fn card_at(&self, [x, y]: [f32; 2]) -> Option<(Held, Rect)> {
        self.columns.iter().find_map(|column| {
            let [_, top, _, height] = self.frames.probe(&column.id)?.list.get();
            let stack = self.stack(&column.id)?;
            if y < top || y > top + height {
                return None;
            }
            let index = stack.card_at(self.frames.content_y(&column.id, y)?)?;
            let rect = self.frames.card(&column.id, stack, index)?;
            let held = Held {
                card: column.cards.get(index)?.id.clone(),
                from: Slot {
                    column: column.id.clone(),
                    index,
                },
            };
            (x >= rect[0] && x <= rect[0] + rect[2]).then_some((held, rect))
        })
    }

    /// The slot under the floating card's middle, which the pointer places.
    fn target(&self) -> Option<Slot> {
        let height = self.carry.card.as_ref()?.height;
        let x = self.carry.pointer[0] - self.carry.grab[0] + super::metrics::CARD_WIDTH / 2.0;
        let y = self.carry.pointer[1] - self.carry.grab[1] + height / 2.0;
        let column = self.frames.column_near(x)?;
        let y = self.frames.content_y(column, y)?;
        let index = self.stack(column)?.slot_at(y, self.hole(column));
        Some(Slot {
            column: column.clone(),
            index,
        })
    }

    fn in_board(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [left, top, ..] = self.frames.board.get();
        [x - left, y - top]
    }

    /// Readies the floating card to be shown over the one at `slot`.
    fn pick_up(&mut self, slot: &Slot) {
        self.carry.card = self.card(slot).cloned();
        self.carry.swing = CardSwing::default();
        self.carry.resting = true;
        self.carry.scrolled = None;
        self.carry.tilt.snap(0.0);
        self.carry.scale.snap(1.0);
        if let Some([x, y, ..]) = self
            .stack(&slot.column)
            .and_then(|s| self.frames.card(&slot.column, s, slot.index))
        {
            self.carry.origin.snap(self.in_board([x, y]));
        }
    }

    /// Runs one event and its effects. Returns the move for the app to make in its own data; this board's copy has
    /// it already.
    pub(crate) fn dispatch(&mut self, event: DragEvent, tx: &mut Tx) -> Option<CardMove> {
        // The card in hand, read before the step lets go of it.
        let from = match &event {
            DragEvent::Start => match &self.drag {
                DragState::Pressed(held) => Some(held.from.clone()),
                _ => None,
            },
            DragEvent::Lift(held) => Some(held.from.clone()),
            _ => None,
        };
        let mut committed = None;
        let before = std::mem::discriminant(&self.drag);
        let effects = step(&mut self.drag, event);
        if effects.is_empty() && before == std::mem::discriminant(&self.drag) {
            tx.live_only();
        }
        for effect in effects {
            match effect {
                DragEffect::PickUp => {
                    if let Some(from) = &from {
                        self.pick_up(from);
                    }
                    tx.instant();
                }
                // A drag's own moves are instant unless asked otherwise; the cards step aside on their springs.
                DragEffect::Retarget => tx.animated(),
                DragEffect::Commit(mv) => {
                    if apply_move(&mut self.columns, &mv) {
                        self.restack();
                        committed = Some(mv);
                    }
                }
                DragEffect::Settle(_) => {
                    // The cards already sit where the move puts them, so the new layout must land at once.
                    tx.instant();
                    self.carry.tilt.set(0.0);
                    self.carry.scale.set(1.0);
                    if let DragState::Settling { card, at, .. } = &self.drag {
                        if let Some([x, y, ..]) = self.landing(at) {
                            self.carry.origin.set(self.in_board([x, y]));
                        }
                        self.focus = Some(card.clone());
                    }
                }
                DragEffect::Announce(announcement) => {
                    let text = self.spoken(&announcement);
                    tx.announce(text, LiveRegion::Assertive);
                }
            }
        }
        committed
    }

    pub(crate) fn pointer_down(&mut self, at: [f32; 2], tx: &mut Tx) {
        let Some((held, [x, y, ..])) = self.card_at(at) else {
            tx.live_only();
            return;
        };
        self.carry.pointer = at;
        self.carry.pressed = at;
        self.carry.grab = [at[0] - x, at[1] - y];
        self.focus = Some(held.card.clone());
        self.focus_ring = false;
        self.dispatch(DragEvent::Press(held), tx);
    }

    /// The pointer moved, or a held press asked to hear it again (`Tx::drag_repeat`).
    pub(crate) fn pointer_moved(&mut self, at: [f32; 2], tx: &mut Tx) {
        let now = tx.clock();
        self.carry.pointer = at;
        if matches!(self.drag, DragState::Pressed(_)) {
            let [dx, dy] = [at[0] - self.carry.pressed[0], at[1] - self.carry.pressed[1]];
            if dx.hypot(dy) < THRESHOLD {
                tx.live_only();
                return;
            }
            self.dispatch(DragEvent::Start, tx);
        }
        if !matches!(self.drag, DragState::Dragging { .. }) {
            tx.live_only();
            return;
        }
        let was_resting = self.carry.resting;
        if !tx.drag_repeat() {
            let tilt = self.carry.swing.moved(at[0], now);
            self.carry.tilt.set(tilt);
            self.carry.resting = false;
        } else if self.carry.swing.rested(now) {
            self.carry.tilt.set(0.0);
            self.carry.resting = true;
        }
        self.follow(tx, was_resting != self.carry.resting);
        let scrolling = self.scroll_at_edges(now, tx);
        if scrolling {
            tx.drag_repeat_next_frame();
        } else if !self.carry.resting {
            tx.drag_repeat_after(Duration::from_secs_f64(CardSwing::REST_AFTER));
        }
    }

    /// Puts the floating card under the pointer and finds its slot. `changed`: the view has something else to show.
    fn follow(&mut self, tx: &mut Tx, changed: bool) {
        let [x, y] = self.carry.pointer;
        let [dx, dy] = self.carry.grab;
        self.carry.origin.snap(self.in_board([x - dx, y - dy]));
        let target = self.target();
        let retargets =
            !matches!(&self.drag, DragState::Dragging { target: old, .. } if *old == target);
        if retargets {
            self.dispatch(DragEvent::Move { target }, tx);
        } else if !changed {
            tx.live_only();
        }
    }

    /// Scrolls the column and the board under a pointer near their edges. Returns whether anything is moving.
    fn scroll_at_edges(&mut self, now: f64, tx: &mut Tx) -> bool {
        let [x, y] = self.carry.pointer;
        let dt = self
            .carry
            .scrolled
            .map_or(0.0, |last| (now - last).clamp(0.0, 1.0 / 30.0)) as f32;
        let next = |speed: f32, scroll: Scroll| {
            let to = (scroll.offset + speed * dt).clamp(0.0, scroll.max);
            let moves =
                (speed < 0.0 && scroll.offset > 0.0) || (speed > 0.0 && scroll.offset < scroll.max);
            moves.then_some(Scroll {
                offset: to,
                ..scroll
            })
        };
        let mut moving = false;
        if let Some([left, _, width, _]) = self.frames.board()
            && let Some(to) = next(edge_speed(x, left, left + width), self.frames.scroll.get())
        {
            tx.scroll_to_x(BOARD_SCROLL_KEY, to.offset);
            // Kept now, not when Rune reports it: a move and a repeat can both come before that, and the second
            // would scroll from the old place, undoing the first.
            self.frames.scroll.set(to);
            moving = true;
        }
        if let DragState::Dragging {
            target: Some(target),
            ..
        } = &self.drag
            && let Some(probe) = self.frames.probe(&target.column)
        {
            let [_, top, _, height] = probe.list.get();
            if let Some(to) = next(edge_speed(y, top, top + height), probe.scroll.get()) {
                tx.scroll_to_y(list_key(&target.column), to.offset);
                probe.scroll.set(to);
                moving = true;
            }
        }
        self.carry.scrolled = moving.then_some(now);
        moving
    }

    pub(crate) fn pointer_up(&mut self, cancelled: bool, tx: &mut Tx) -> Option<CardMove> {
        let attempt = self.seq.next();
        let event = if cancelled {
            DragEvent::Cancel { attempt }
        } else {
            DragEvent::Drop { attempt }
        };
        self.dispatch(event, tx)
    }

    /// The board (`None`) or a column scrolled. A pointer drag looks again at what is under it; a card on its way
    /// to a slot moves with the slot.
    pub(crate) fn scrolled(&mut self, column: Option<&str>, to: Scroll, tx: &mut Tx) {
        let cell = match column {
            Some(column) => self.frames.probe(column).map(|probe| &probe.scroll),
            None => Some(&self.frames.scroll),
        };
        let Some(cell) = cell else {
            return tx.live_only();
        };
        let by = to.offset - cell.replace(to).offset;
        match &self.drag {
            // An edge scroll of our own was noted as it was asked for, so it doesn't show in `by`.
            DragState::Dragging { .. } if by != 0.0 || self.carry.scrolled.is_some() => {
                return self.follow(tx, false);
            }
            DragState::Lifted { target: slot, .. } | DragState::Settling { at: slot, .. }
                if by != 0.0 =>
            {
                let [x, y] = self.carry.origin.get();
                match column {
                    None => _ = self.carry.origin.set([x - by, y]),
                    Some(column) if *slot.column == *column => {
                        _ = self.carry.origin.set([x, y - by])
                    }
                    Some(_) => {}
                }
            }
            _ => {}
        }
        tx.live_only();
    }

    pub(crate) fn is_lifted(&self) -> bool {
        matches!(self.drag, DragState::Lifted { .. })
    }

    /// The board gained or lost Rune's focus.
    pub(crate) fn focus_changed(&mut self, gained: bool, tx: &mut Tx) {
        self.focus_ring = gained && tx.focus_visible();
        if gained {
            self.focus = self.focused();
        } else if self.is_lifted() {
            // The keys that would move or drop the card go elsewhere now.
            self.cancel(tx);
        }
    }

    /// The card the keyboard acts on: the last one used, or the first on the board.
    pub(crate) fn focused(&self) -> Option<Id> {
        let last = self.focus.as_ref().filter(|card| self.find(card).is_some());
        last.or_else(|| {
            self.columns
                .iter()
                .find_map(|column| Some(&column.cards.first()?.id))
        })
        .cloned()
    }

    /// The card to outline as focused.
    pub(crate) fn ringed(&self) -> Option<&Id> {
        self.focus.as_ref().filter(|_| self.focus_ring)
    }

    /// Moves focus to the card an arrow key leads to, and into view.
    pub(crate) fn step_focus(&mut self, key: BoardKey, tx: &mut Tx) {
        self.focus_ring = true;
        self.focus = self.focused();
        let Some(card) = &self.focus else { return };
        if let Some(to) = self
            .next_focus(card, key)
            .and_then(|slot| self.id_at(&slot))
        {
            tx.scroll_into_view_in("board", to.to_string());
            self.focus = Some(to);
        }
    }

    /// Picks `card` up for the keyboard, or drops the one that is up.
    pub(crate) fn toggle_lift(&mut self, card: Option<&str>, tx: &mut Tx) -> Option<CardMove> {
        if self.is_lifted() {
            let attempt = self.seq.next();
            return self.dispatch(DragEvent::Drop { attempt }, tx);
        }
        let card = card?;
        let from = self.find(card)?;
        self.dispatch(
            DragEvent::Lift(Held {
                card: card.into(),
                from,
            }),
            tx,
        )
    }

    pub(crate) fn cancel(&mut self, tx: &mut Tx) {
        let attempt = self.seq.next();
        self.dispatch(DragEvent::Cancel { attempt }, tx);
    }

    /// Moves the lifted card's target, and keeps it in view.
    pub(crate) fn step_lifted(&mut self, key: BoardKey, tx: &mut Tx) {
        let DragState::Lifted { target, .. } = &self.drag else {
            return;
        };
        let target = self.stepped(target, key);
        self.dispatch(
            DragEvent::Step {
                target: target.clone(),
            },
            tx,
        );
        let Some([x, y, width, height]) = self.landing(&target) else {
            return;
        };
        self.carry.origin.set(self.in_board([x, y]));
        if let Some(probe) = self.frames.probe(&target.column) {
            let [_, top, _, room] = probe.list.get();
            if let Some(to) = reveal(y, height, top, room, probe.scroll.get()) {
                tx.scroll_to_y(list_key(&target.column), to);
            }
        }
        if let Some([left, _, room, _]) = self.frames.board()
            && let Some(to) = reveal(x, width, left, room, self.frames.scroll.get())
        {
            tx.scroll_to_x(BOARD_SCROLL_KEY, to);
        }
    }

    /// The slot one key away, or the same one at an end.
    fn stepped(&self, from: &Slot, key: BoardKey) -> Slot {
        let Some(column) = self
            .columns
            .iter()
            .position(|column| column.id == from.column)
        else {
            return from.clone();
        };
        let to = match key {
            BoardKey::Left => column.saturating_sub(1),
            BoardKey::Right => (column + 1).min(self.columns.len() - 1),
            _ => column,
        };
        let id = self.columns[to].id.clone();
        let last = self.others(&id);
        let index = match key {
            BoardKey::Up => from.index.saturating_sub(1),
            BoardKey::Down => from.index + 1,
            BoardKey::Home => 0,
            BoardKey::End => last,
            BoardKey::Left | BoardKey::Right => from.index,
        };
        Slot {
            column: id,
            index: index.min(last),
        }
    }

    /// The card an arrow key moves focus to. Empty columns are skipped.
    fn next_focus(&self, card: &str, key: BoardKey) -> Option<Slot> {
        let mut slot = self.find(card)?;
        loop {
            let next = self.stepped(&slot, key);
            let crossed = next.column != slot.column;
            if next == slot {
                return None;
            }
            slot = next;
            let count = self.others(&slot.column);
            if count > 0 {
                let index = slot.index.min(count - 1);
                return Some(Slot { index, ..slot })
                    .filter(|to| crossed || self.find(card).as_ref() != Some(to));
            }
        }
    }

    fn id_at(&self, slot: &Slot) -> Option<Id> {
        Some(self.card(slot)?.id.clone())
    }

    /// One keyboard step as a single move, for a screen reader's actions menu.
    pub(crate) fn nudge(&mut self, card: &str, key: BoardKey, tx: &mut Tx) -> Option<CardMove> {
        if self.held().is_some() {
            return None;
        }
        self.toggle_lift(Some(card), tx);
        self.step_lifted(key, tx);
        self.toggle_lift(None, tx)
    }

    pub(crate) fn settled(&mut self, attempt: rune::machine::Attempt, tx: &mut Tx) {
        self.dispatch(DragEvent::Settled { attempt }, tx);
        tx.instant();
    }

    fn spoken(&self, announcement: &Announcement) -> String {
        let (Announcement::Lifted(slot)
        | Announcement::Over(slot)
        | Announcement::Dropped(slot)
        | Announcement::Returned(slot)) = announcement;
        let held = usize::from(self.held().is_some());
        let column = self.columns.iter().find(|column| column.id == slot.column);
        let place = format!(
            "{}, position {} of {}",
            column.map_or("", |column| &column.title),
            slot.index + 1,
            self.others(&slot.column) + held,
        );
        let title = self.carry.card.as_ref().map_or("Card", |card| &card.title);
        match announcement {
            Announcement::Lifted(_) => format!(
                "Picked up {title}. {place}. Arrow keys move it, Space drops it, Escape puts it back."
            ),
            Announcement::Over(_) => format!("{place}."),
            Announcement::Dropped(_) => format!("Dropped {title} in {place}."),
            Announcement::Returned(_) => format!("{title} is back in {place}."),
        }
    }
}

/// The scroll offset that brings `size` points at window position `at` inside a viewport, or `None` when it's in view.
fn reveal(at: f32, size: f32, start: f32, room: f32, scroll: Scroll) -> Option<f32> {
    const MARGIN: f32 = 12.0;
    let by = if at < start + MARGIN {
        at - start - MARGIN
    } else if at + size > start + room - MARGIN {
        (at + size - (start + room - MARGIN)).min(at - start - MARGIN)
    } else {
        return None;
    };
    Some((scroll.offset + by).max(0.0))
}
