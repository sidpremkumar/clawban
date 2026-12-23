//! What the tests of pull requests share.

use crate::board::Board;
use crate::card::Card;
use crate::ids::{BoardId, CardId, ColumnId};
use crate::pr::{PrDetails, PrState, PullRequestRef};
use crate::time::Timestamp;

pub fn url(number: u64) -> String {
    format!("https://github.com/demo/trailhead/pull/{number}")
}

pub fn pr(number: u64, state: impl Into<Option<PrState>>) -> PullRequestRef {
    PullRequestRef {
        number,
        url: url(number),
        state: state.into(),
        repository: None,
    }
}

pub fn details(number: u64) -> PrDetails {
    PrDetails::open(number, url(number), format!("PR {number}"))
}

pub fn card_id(n: u8) -> CardId {
    CardId::from_bytes([n; 16])
}

pub fn board() -> Board {
    let now = Timestamp::from_unix(0);
    Board::new(BoardId::from_bytes([1; 16]), "Board", Vec::new(), now)
}

pub fn card(n: u8) -> Card {
    card_at(n, 0)
}

pub fn card_at(n: u8, created: i64) -> Card {
    Card::new(
        card_id(n),
        BoardId::from_bytes([1; 16]),
        ColumnId::from_bytes([1; 16]),
        "Card",
        Timestamp::from_unix(created),
    )
}
