//! Which item is picked, and what is typed into its form.

use std::collections::HashMap;

use clawban_domain::board::Board;
use clawban_domain::bridge::{Item, ItemId, ItemKey, Step, by_board, resolved_selection, step};
use clawban_domain::ids::ThreadId;
use clawban_kit::chat::ChatState;
use rune::{TextEdit, Tx};

use super::queue::row_key;
use super::requests::Requests;
use crate::shell::state::AppState;

/// What the user has done to an item's form.
#[derive(Default)]
pub struct Answer {
    pub typed: TextEdit,
    /// The background of a question, or the whole message of an inbox item, is unfolded.
    pub shows_all: bool,
}

#[derive(Default)]
pub struct Bridge {
    picked: Option<ItemId>,
    /// The list as it was when the item was picked, to find the next one when that is answered.
    order: Vec<ItemId>,
    answers: HashMap<ItemId, Answer>,
    pub requests: HashMap<ThreadId, Requests>,
    pub chat: ChatState,
}

/// The items as they are listed: by how pressing they are, or one board at a time.
pub fn display_order(items: Vec<Item>, is_by_board: bool) -> Vec<Item> {
    if is_by_board {
        let groups = by_board(items).into_iter();
        groups.flat_map(|group| group.items).collect()
    } else {
        items
    }
}

impl AppState {
    /// What waits on the user, in the order it is listed.
    pub(super) fn bridge_items(&self) -> Vec<Item> {
        let items = self.view().map(|view| view.bridge(self.seen()));
        display_order(items.unwrap_or_default(), self.ui().bridge.group_by_board)
    }

    pub(super) fn bridge(&self) -> Option<&Bridge> {
        self.screens.get()
    }

    pub(super) fn bridge_mut(&mut self) -> Option<&mut Bridge> {
        self.screens.get_mut()
    }

    /// The picked item. When it is gone, the one after it.
    pub(super) fn picked<'i>(&self, items: &'i [Item]) -> Option<&'i Item> {
        let bridge = self.bridge()?;
        let id = resolved_selection(bridge.picked.as_ref(), &bridge.order, items)?;
        items.iter().find(|item| item.id() == id)
    }

    /// Keeps the selection on something that is there, and forgets the forms of what is gone.
    pub(super) fn settle_bridge(&mut self) {
        let items = self.bridge_items();
        let view = self.view();
        // The inbox has the same forms, also for what the Bridge doesn't list.
        let is_in_inbox = |id: &ItemId| {
            let board = view.as_ref().and_then(|view| view.board(id.board_id));
            let mut open = board.into_iter().flat_map(Board::open_inbox);
            matches!(&id.key, ItemKey::Inbox(item) if open.any(|each| each.id == *item))
        };
        let Some(bridge) = self.bridge_mut() else {
            return;
        };
        bridge.picked = resolved_selection(bridge.picked.as_ref(), &bridge.order, &items);
        bridge.order = items.iter().map(Item::id).collect();
        let order = &bridge.order;
        bridge
            .answers
            .retain(|id, _| order.contains(id) || is_in_inbox(id));
    }

    pub(super) fn pick_item(&mut self, id: ItemId) {
        self.settle_bridge();
        if let Some(bridge) = self.bridge_mut() {
            bridge.picked = Some(id);
        }
    }

    pub(super) fn pick_next(&mut self, way: Step, tx: &mut Tx) {
        let items = self.bridge_items();
        let from = self.picked(&items).map(Item::id);
        if let Some(id) = step(from.as_ref(), &items, way) {
            self.pick_item(id);
            self.focus_queue(tx);
        }
    }

    /// Puts the keyboard on the picked row.
    pub(super) fn focus_queue(&self, tx: &mut Tx) {
        let items = self.bridge_items();
        if let Some(item) = self.picked(&items) {
            let key = row_key(&item.id());
            tx.scroll_into_view(key.clone());
            tx.focus_when_shown(key, true);
        }
    }

    pub(super) fn answer_to(&self, id: &ItemId) -> Option<&Answer> {
        self.bridge()?.answers.get(id)
    }

    pub(super) fn typed_mut(&mut self, id: &ItemId) -> &mut Answer {
        let Some(bridge) = self.screens.get_mut::<Bridge>() else {
            unreachable!("the screen's `init` put it there");
        };
        bridge.answers.entry(id.clone()).or_default()
    }
}
