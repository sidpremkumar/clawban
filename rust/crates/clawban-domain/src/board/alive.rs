//! Which boards stay built while another is shown, so going back is instant.

use std::collections::HashSet;

use crate::ids::BoardId;

/// The boards kept built. Slots keep their order, so views never reshuffle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AliveBoards {
    slots: Vec<BoardId>,
    /// Newest visit last.
    visits: Vec<BoardId>,
    pub capacity: usize,
}

impl Default for AliveBoards {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            visits: Vec::new(),
            capacity: 4,
        }
    }
}

impl AliveBoards {
    /// The boards kept, in slot order.
    pub fn ids(&self) -> &[BoardId] {
        &self.slots
    }

    /// Marks `id` as the board shown, dropping the least recently visited past the capacity.
    pub fn visit(&mut self, id: BoardId) {
        if !self.slots.contains(&id) {
            self.slots.push(id);
        }
        self.visits.retain(|v| *v != id);
        self.visits.push(id);
        while self.slots.len() > self.capacity.max(1) {
            let oldest = self.visits.remove(0);
            self.slots.retain(|s| *s != oldest);
        }
    }

    /// Drops boards that no longer exist.
    pub fn prune(&mut self, existing: &HashSet<BoardId>) {
        self.slots.retain(|id| existing.contains(id));
        self.visits.retain(|id| existing.contains(id));
    }

    /// What to render: the kept boards, plus the selected one if it hasn't been visited yet.
    pub fn rendered(&self, selected: Option<BoardId>) -> Vec<BoardId> {
        let new = selected.filter(|id| !self.slots.contains(id));
        self.slots.iter().copied().chain(new).collect()
    }
}
