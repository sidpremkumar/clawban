//! Invented boards, cards and agents for the crate's tests.

use std::sync::atomic::{AtomicU64, Ordering};

use super::column::{Column, ColumnRole};
use super::{Board, PERSONAL_COLUMNS, PROJECT_COLUMNS};
use crate::card::agent::{AgentStatus, CardAgent};
use crate::card::{Card, LinearIssueLink};
use crate::chat::fence::Fence;
use crate::coordinator::{Captain, Minion};
use crate::ids::{BoardId, CardId, ColumnId, InboxItemId, MissionId, QuestionId};
use crate::inbox::{InboxItem, InboxKind};
use crate::pr::{PrState, PullRequestRef};
use crate::time::{Span, Timestamp};

/// When the tests happen.
pub const T0: Timestamp = Timestamp::from_unix(1_000_000);

/// A different id each time.
pub fn unique() -> [u8; 16] {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut bytes = [0; 16];
    bytes[8..].copy_from_slice(&NEXT.fetch_add(1, Ordering::Relaxed).to_be_bytes());
    bytes
}

pub fn board_id() -> BoardId {
    BoardId::from_bytes(unique())
}

pub fn card_id() -> CardId {
    CardId::from_bytes(unique())
}

pub fn mission_id() -> MissionId {
    MissionId::from_bytes(unique())
}

pub fn question_id() -> QuestionId {
    QuestionId::from_bytes(unique())
}

pub fn column(name: &str, role: ColumnRole) -> Column {
    Column::new(ColumnId::from_bytes(unique()), name, role)
}

/// A project board that nobody coordinates.
pub fn project_board(name: &str) -> Board {
    let columns = PROJECT_COLUMNS
        .iter()
        .map(|(name, role)| column(name, *role))
        .collect();
    Board::new(board_id(), name, columns, T0)
}

pub fn personal_board(name: &str) -> Board {
    let columns = PERSONAL_COLUMNS
        .iter()
        .map(|(name, role)| column(name, *role))
        .collect();
    Board::new(board_id(), name, columns, T0)
}

pub fn captain(thread: &str) -> Option<Captain> {
    Some(Captain::new(thread, T0))
}

pub fn minion(thread: &str) -> Option<Minion> {
    Some(Minion::new(thread, T0))
}

pub fn card_in(board: &Board, role: ColumnRole, title: &str) -> Card {
    let column = board.column_for(role).expect("the board has the column").id;
    Card::new(card_id(), board.id, column, title, T0)
}

/// A card in progress whose agent is in thread `title`.
pub fn card_with(board: &Board, title: &str, status: AgentStatus) -> Card {
    let mut card = card_in(board, ColumnRole::InProgress, title);
    card.agent = Some(agent(title, status));
    card
}

/// A card whose agent finished `seconds` after [`T0`].
pub fn finished(board: &Board, title: &str, seconds: i64) -> Card {
    let mut card = card_with(board, title, AgentStatus::Completed);
    edit(&mut card, |a| a.last_finished_at = Some(after(seconds)));
    card
}

pub fn agent(thread: &str, status: AgentStatus) -> CardAgent {
    CardAgent::new(thread, status, T0)
}

/// Changes the card's agent.
pub fn edit(card: &mut Card, change: impl FnOnce(&mut CardAgent)) {
    change(card.agent.as_mut().expect("the card has an agent"));
}

pub fn issue(identifier: &str) -> LinearIssueLink {
    LinearIssueLink::new(
        format!("id-{identifier}").as_str(),
        identifier,
        format!("https://linear.app/x/issue/{identifier}/s"),
    )
}

pub fn pr(number: u64, state: Option<PrState>) -> PullRequestRef {
    let url = format!("https://github.com/demo/x/pull/{number}");
    PullRequestRef {
        number,
        url,
        state,
        repository: None,
    }
}

pub fn item(kind: InboxKind, summary: &str, created_at: Timestamp) -> InboxItem {
    let [.., a, b, c] = unique();
    InboxItem::new(
        InboxItemId::random_from([a, b, c]),
        kind,
        summary,
        "",
        created_at,
    )
}

pub fn fence() -> Fence {
    Fence::random_from([0xAB; 8])
}

/// [`T0`] plus `seconds`.
pub fn after(seconds: i64) -> Timestamp {
    T0 + Span::seconds(seconds)
}
