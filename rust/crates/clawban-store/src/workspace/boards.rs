//! The boards, each shared between copies of the workspace until it changes.

use std::ops::Index;

use clawban_domain::board::Board;
use clawban_domain::ids::BoardId;

use super::shared::Shared;

/// The boards in the order they are stored. Copying the list copies no board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Boards(Vec<Shared<Board>>);

type Iter<'a> = std::iter::Map<std::slice::Iter<'a, Shared<Board>>, fn(&Shared<Board>) -> &Board>;

impl Boards {
    pub fn iter(&self) -> Iter<'_> {
        self.0.iter().map(|b| &**b)
    }

    pub const fn len(&self) -> usize {
        self.0.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, id: BoardId) -> Option<&Board> {
        self.iter().find(|b| b.id == id)
    }

    /// The board to change. It is copied if someone else holds it, so ask only when there is something to change.
    pub fn get_mut(&mut self, id: BoardId) -> Option<&mut Board> {
        let found = self.0.iter_mut().find(|b| b.id == id);
        found.map(Shared::edit)
    }

    pub fn push(&mut self, board: Board) {
        self.0.push(board.into());
    }

    pub fn remove(&mut self, id: BoardId) {
        self.0.retain(|b| b.id != id);
    }

    /// The pairs of boards that aren't the very same in `old`: what a comparison has to look at.
    pub fn changed_since<'a>(
        &'a self,
        old: &'a Self,
    ) -> impl Iterator<Item = (Option<&'a Board>, &'a Board)> {
        self.0.iter().filter_map(|board| {
            let was = old.0.iter().find(|b| b.id == board.id);
            let is_same = was.is_some_and(|was| was.is_same(board));
            (!is_same).then_some((was.map(|b| &**b), &**board))
        })
    }
}

impl Index<usize> for Boards {
    type Output = Board;

    fn index(&self, place: usize) -> &Board {
        &self.0[place]
    }
}

impl From<Vec<Board>> for Boards {
    fn from(boards: Vec<Board>) -> Self {
        boards.into_iter().collect()
    }
}

impl FromIterator<Board> for Boards {
    fn from_iter<I: IntoIterator<Item = Board>>(boards: I) -> Self {
        Self(boards.into_iter().map(Shared::new).collect())
    }
}

impl<'a> IntoIterator for &'a Boards {
    type Item = &'a Board;
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}
