//! What rides along with a message to a coordinator: the inbox items it hasn't heard about and the decisions that are
//! still open, so an answer typed here settles them wherever they were asked.

use std::collections::BTreeSet;

use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId, InboxItemId, ThreadId};
use clawban_domain::inbox::InboxItem;
use clawban_domain::inbox::messages::{busy_note, still_open_note};
use clawban_domain::mission::Mission;
use clawban_domain::mission::notes::WaitingContinue;
use clawban_domain::mission::strings::notes;
use clawban_engine::query::{Seen, View};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// Added after the user's words.
    pub text: String,
    /// Items the captain hears about for the first time.
    pub first_told: BTreeSet<InboxItemId>,
    /// Items of the mission whose mate gets it.
    pub spoke_about: BTreeSet<InboxItemId>,
}

fn ids<'i>(items: impl IntoIterator<Item = &'i InboxItem>) -> BTreeSet<InboxItemId> {
    items.into_iter().map(|item| item.id.clone()).collect()
}

/// For a message to `thread` on `board`. Empty when that is neither its captain nor one of its missions' mates.
pub fn note(view: &View, board: BoardId, thread: &ThreadId, seen: Seen<'_>) -> Note {
    let mut note = Note::default();
    let Some(on) = view.board(board) else {
        return note;
    };
    let cards: Vec<Card> = view.cards_on(board).cloned().collect();
    let missions = view.missions_on(board);
    let open: Vec<_> = on.open_inbox().collect();
    let continues = |only: Option<&Mission>| {
        let waiting = missions
            .iter()
            .filter(|m| only.is_none_or(|only| only.id == m.id));
        let states: Vec<_> = waiting
            .filter_map(|m| view.mission_state(m.id, seen))
            .collect();
        let asks: Vec<_> = states
            .iter()
            .filter_map(|state| {
                Some(WaitingContinue {
                    mission: state.mission,
                    wave: state.waits_on_continue.clone()?,
                })
            })
            .collect();
        notes::continues(&asks)
    };
    let is_captain = |c: &clawban_domain::coordinator::Captain| c.thread.thread_id == *thread;
    if on.captain.as_ref().is_some_and(is_captain) {
        if on.minion.is_some() {
            let (told, fresh): (Vec<_>, Vec<_>) = open
                .iter()
                .copied()
                .partition(|item| item.digested_at.is_some());
            note.text = busy_note(&fresh, &cards) + &still_open_note(&told, &cards, &[]);
            note.first_told = ids(fresh);
        }
        note.text += &notes::board_questions(missions);
        note.text += &continues(None);
    } else if let Some(mission) = missions
        .iter()
        .find(|m| m.mate.as_ref().is_some_and(|mate| mate.answers_to(thread)))
    {
        let own: Vec<CardId> = cards
            .iter()
            .filter(|card| card.mission_id == Some(mission.id))
            .map(|card| card.id)
            .collect();
        note.text = still_open_note(&open, &cards, &own) + &notes::questions(mission);
        note.text += &continues(Some(mission));
        note.spoke_about = ids(open.iter().copied().filter(|item| {
            item.is_open_ask()
                && item
                    .linked_card_id()
                    .is_some_and(|card| own.contains(&card))
        }));
    }
    note
}
