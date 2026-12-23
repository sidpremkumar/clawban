//! Counts the queries that go through boards and their cards, so that a test can say that a redraw makes none.
//!
//! Each thread has its own count. Only tests count: anywhere else these do nothing.

#[cfg(any(test, feature = "testing"))]
use std::cell::Cell;

/// How many there were.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scans {
    /// Through every board.
    pub workspace: u64,
    /// Through one board: its cards, or how its missions stand.
    pub board: u64,
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    static SO_FAR: Cell<Scans> = const { Cell::new(Scans { workspace: 0, board: 0 }) };
}

/// Those this thread made so far.
#[cfg(any(test, feature = "testing"))]
pub fn so_far() -> Scans {
    SO_FAR.get()
}

pub(super) fn workspace() {
    #[cfg(any(test, feature = "testing"))]
    SO_FAR.set(Scans {
        workspace: SO_FAR.get().workspace + 1,
        ..SO_FAR.get()
    });
}

pub(super) fn board() {
    #[cfg(any(test, feature = "testing"))]
    SO_FAR.set(Scans {
        board: SO_FAR.get().board + 1,
        ..SO_FAR.get()
    });
}
