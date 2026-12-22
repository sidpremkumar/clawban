//! Where in the app you are.

use super::store::Chat;

/// The three places at the top level. Captain is home.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// The chat with the board's captain, and with its missions' mates.
    #[default]
    Captain,
    /// Everything that waits for you.
    Inbox,
    /// Every card, in columns.
    Board,
}

impl Place {
    pub const ALL: [Self; 3] = [Self::Captain, Self::Inbox, Self::Board];
}

/// Whose chat Captain shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Thread {
    #[default]
    Board,
    Mission(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nav {
    pub place: Place,
    pub thread: Thread,
    /// The card that is open, over the place.
    pub card: Option<String>,
    /// The canvas covers everything.
    pub canvas: bool,
}

impl Nav {
    pub fn go(&mut self, place: Place) {
        self.card = None;
        self.place = place;
    }

    /// Shows a chat on Captain.
    pub fn open_thread(&mut self, thread: Thread) {
        self.go(Place::Captain);
        self.thread = thread;
    }

    pub fn open_card(&mut self, id: impl Into<String>) {
        self.card = Some(id.into());
    }

    pub fn back(&mut self) {
        self.card = None;
    }

    /// The chat of the open thread, on this board.
    pub fn chat(&self, board: &str) -> Chat {
        match &self.thread {
            Thread::Board => Chat::Board(board.to_owned()),
            Thread::Mission(id) => Chat::Mission(id.clone()),
        }
    }
}
