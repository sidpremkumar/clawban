//! The data, and everything that can be done to it. No clock and no chance of its own: the time comes in with each call,
//! and replies are given in turn.

use std::collections::BTreeMap;

use clawban_kit::board::CardMove;

use super::mock;
use super::model::{Attachment, Board, ChatMessage, Column, Decision, Mission, Question, WorkItem};

/// How long a reply takes, in seconds.
const REPLY_AFTER: f64 = 1.0;

/// Who a chat is with.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Chat {
    /// A board's captain.
    Board(String),
    /// A mission's mate.
    Mission(String),
    /// The agent on a card.
    Card(String),
}

/// One thing waiting for you.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InboxItem<'a> {
    Decision(&'a Mission, &'a Question),
    Card(&'a WorkItem),
}

#[derive(Debug)]
struct Reply {
    due: f64,
    to: Chat,
    text: &'static str,
}

#[derive(Debug)]
pub struct Store {
    boards: Vec<Board>,
    missions: Vec<Mission>,
    chats: BTreeMap<Chat, Vec<ChatMessage>>,
    current: usize,
    replies: Vec<Reply>,
    replied: usize,
}

impl Store {
    pub fn mock() -> Self {
        let (boards, missions) = (mock::boards(), mock::missions());
        let mut chats = BTreeMap::new();
        chats.insert(Chat::Board(mock::FIRST_BOARD.into()), mock::opening());
        let items = || boards.iter().flat_map(|board| &board.items);
        for item in items() {
            if let Some(latest) = &item.latest {
                let opening = vec![ChatMessage::agent(latest)];
                chats.insert(Chat::Card(item.id.clone()), opening);
            }
        }
        for mission in &missions {
            let decision = mission.question.as_ref();
            let decision = decision.map(|_| Attachment::Decision(mission.id.clone()));
            let waiting = mission
                .cards
                .iter()
                .filter(|id| items().any(|item| item.id == **id && item.is_waiting()));
            let cards = waiting.map(|id| Attachment::Card(id.clone()));
            let attachments = decision.into_iter().chain(cards).collect();
            let opening = ChatMessage::agent(&mission.status).with(attachments);
            chats.insert(Chat::Mission(mission.id.clone()), vec![opening]);
        }
        Self {
            boards,
            missions,
            chats,
            current: 0,
            replies: Vec::new(),
            replied: 0,
        }
    }

    pub fn boards(&self) -> &[Board] {
        &self.boards
    }

    pub fn board(&self) -> &Board {
        &self.boards[self.current]
    }

    /// Shows another board. An unknown one changes nothing.
    pub fn switch_board(&mut self, id: &str) {
        if let Some(index) = self.boards.iter().position(|board| board.id == id) {
            self.current = index;
        }
    }

    pub fn card(&self, id: &str) -> Option<&WorkItem> {
        let mut items = self.boards.iter().flat_map(|board| &board.items);
        items.find(|item| item.id == id)
    }

    fn card_mut(&mut self, id: &str) -> Option<&mut WorkItem> {
        let mut items = self.boards.iter_mut().flat_map(|board| &mut board.items);
        items.find(|item| item.id == id)
    }

    /// The name of the board a card is on.
    pub fn board_name(&self, card: &str) -> &str {
        let holds = |board: &&Board| board.items.iter().any(|item| item.id == card);
        self.boards.iter().find(holds).map_or("", |b| &b.name)
    }

    pub fn mission(&self, id: &str) -> Option<&Mission> {
        self.missions.iter().find(|mission| mission.id == id)
    }

    /// The missions of the current board.
    pub fn board_missions(&self) -> impl Iterator<Item = &Mission> {
        let board = &self.board().id;
        self.missions.iter().filter(move |m| m.board == *board)
    }

    pub fn mission_of(&self, card: &str) -> Option<&Mission> {
        let has = |mission: &&Mission| mission.cards.iter().any(|id| id == card);
        self.missions.iter().find(has)
    }

    pub fn cards_of(&self, mission: &Mission) -> Vec<&WorkItem> {
        mission
            .cards
            .iter()
            .filter_map(|id| self.card(id))
            .collect()
    }

    /// How many things in a mission wait for you.
    pub fn waiting_in(&self, mission: &Mission) -> usize {
        let cards = self.cards_of(mission);
        cards.iter().filter(|card| card.is_waiting()).count()
            + usize::from(mission.question.is_some())
    }

    /// Everything that waits for you on the current board: decisions, then cards.
    pub fn inbox(&self) -> Vec<InboxItem<'_>> {
        let decisions = self
            .board_missions()
            .filter_map(|m| Some(InboxItem::Decision(m, m.question.as_ref()?)));
        let cards = self.board().items.iter().filter(|item| item.is_waiting());
        decisions.chain(cards.map(InboxItem::Card)).collect()
    }

    pub fn messages(&self, chat: &Chat) -> &[ChatMessage] {
        self.chats.get(chat).map_or(&[], Vec::as_slice)
    }

    fn say(&mut self, chat: Chat, message: ChatMessage) {
        self.chats.entry(chat).or_default().push(message);
    }

    /// Sends a message, and has the answer come a little later. An empty one isn't sent.
    pub fn send(&mut self, chat: Chat, text: &str, now: f64) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        self.say(chat.clone(), ChatMessage::user(text));
        let lines = match chat {
            Chat::Card(_) => mock::CARD_REPLIES,
            Chat::Board(_) | Chat::Mission(_) => mock::REPLIES,
        };
        self.replies.push(Reply {
            due: now + REPLY_AFTER,
            to: chat,
            text: lines[self.replied % lines.len()],
        });
        self.replied += 1;
        true
    }

    /// Delivers the replies that are due. True if one was.
    pub fn poll(&mut self, now: f64) -> bool {
        let (due, later) = std::mem::take(&mut self.replies)
            .into_iter()
            .partition::<Vec<_>, _>(|reply| reply.due <= now);
        self.replies = later;
        let any = !due.is_empty();
        for reply in due {
            self.say(reply.to, ChatMessage::agent(reply.text));
        }
        any
    }

    /// When [`Self::poll`] next has something to do.
    pub fn next_due(&self) -> Option<f64> {
        self.replies.iter().map(|reply| reply.due).reduce(f64::min)
    }

    /// Answers a card's question: its agent goes back to work.
    pub fn answer(&mut self, card: &str, choice: &str, now: f64) {
        let Some(item) = self.card_mut(card) else {
            return;
        };
        if item.open_question().is_none() {
            return;
        }
        item.question = None;
        item.column = Column::Working;
        item.summary = format!("Working on: {choice}");
        self.send(Chat::Card(card.into()), choice, now);
    }

    /// Answers the captain's question on a mission: it is recorded as the next of your decisions.
    pub fn decide(&mut self, mission: &str, choice: &str) {
        let Some(found) = self.missions.iter_mut().find(|m| m.id == mission) else {
            return;
        };
        if found.question.take().is_none() {
            return;
        }
        found.decisions.push(Decision {
            id: format!("D{}", found.decisions.len() + 1),
            text: choice.into(),
            by_owner: true,
        });
        found.status =
            "Got it. Writing the stages now; you'll approve the plan before anything is built."
                .into();
        let status = found.status.clone();
        let chat = Chat::Mission(mission.into());
        self.say(chat.clone(), ChatMessage::user(choice));
        self.say(chat, ChatMessage::agent(status));
    }

    /// Approves a card in Review: it merges and is done.
    pub fn approve(&mut self, card: &str) {
        let Some(item) = self.card_mut(card).filter(|i| i.column == Column::Review) else {
            return;
        };
        item.column = Column::Done;
        item.summary = "Merged.".into();
        let chat = Chat::Card(card.into());
        self.say(chat, ChatMessage::agent("Approved. Merging now."));
    }

    /// Puts a card where it was dropped on the current board.
    pub fn move_card(&mut self, mv: &CardMove) {
        let Some(column) = Column::from_id(&mv.to.column) else {
            return;
        };
        let items = &mut self.boards[self.current].items;
        let Some(from) = items.iter().position(|item| *item.id == *mv.card) else {
            return;
        };
        let mut item = items.remove(from);
        item.column = column;
        // Before the card that has its place now, or after the last one.
        let at = items
            .iter()
            .enumerate()
            .filter(|(_, other)| other.column == column)
            .nth(mv.to.index)
            .map_or(items.len(), |(at, _)| at);
        items.insert(at, item);
    }
}
