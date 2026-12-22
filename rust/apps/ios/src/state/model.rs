//! What the app shows: boards, their cards, missions and chats. Mock data for now, so these are small shapes of their
//! own; what the domain already has a type for, it uses.

use std::rc::Rc;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::Priority;
use clawban_domain::mission::phase::{MissionAutonomy, MissionPhase};
use clawban_kit::chat::{MessageText, Speaker};
use clawban_kit::markdown::LinkIndex;
use clawban_kit::theme::ThemeColor;

use crate::theme::PALETTE;

/// The parts of the board switcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardSection {
    Pinned,
    Work,
    Personal,
}

impl BoardSection {
    pub const ALL: [Self; 3] = [Self::Pinned, Self::Work, Self::Personal];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Pinned => "Pinned",
            Self::Work => "Work",
            Self::Personal => "Personal",
        }
    }
}

/// A card's place on its board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Backlog,
    Working,
    NeedsYou,
    Review,
    Done,
}

impl Column {
    /// Left to right: what needs you first, so it is on screen without scrolling.
    pub const BOARD_ORDER: [Self; 5] = [
        Self::NeedsYou,
        Self::Review,
        Self::Working,
        Self::Backlog,
        Self::Done,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Backlog => "Backlog",
            Self::Working => "Working",
            Self::NeedsYou => "Needs you",
            Self::Review => "Review",
            Self::Done => "Done",
        }
    }

    pub const fn tint(self) -> ThemeColor {
        match self {
            Self::Backlog => PALETTE.text_faint,
            Self::Working => PALETTE.purple,
            Self::NeedsYou => PALETTE.amber,
            Self::Review => PALETTE.accent,
            Self::Done => PALETTE.green,
        }
    }

    /// By its id on the kit's board, which is its label.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::BOARD_ORDER
            .into_iter()
            .find(|column| column.label() == id)
    }

    /// Its cards wait for you: a question, or a review.
    pub const fn is_waiting(self) -> bool {
        matches!(self, Self::NeedsYou | Self::Review)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequest {
    pub number: u32,
    pub additions: u32,
    pub deletions: u32,
    pub checks_pass: bool,
}

/// Something asked, with the answers to pick from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub prompt: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkItem {
    pub id: String,
    pub title: String,
    pub column: Column,
    /// One line: the question, or what the agent is doing.
    pub summary: String,
    pub runtime: RuntimeKind,
    pub priority: Priority,
    pub pr: Option<PullRequest>,
    pub question: Option<Question>,
    /// The agent's latest message, which starts the card's chat.
    pub latest: Option<String>,
}

impl WorkItem {
    pub const fn is_waiting(&self) -> bool {
        self.column.is_waiting()
    }

    /// The question it waits for an answer to. A card dragged out of "Needs you" isn't asking.
    pub fn open_question(&self) -> Option<&Question> {
        self.question
            .as_ref()
            .filter(|_| self.column == Column::NeedsYou)
    }
}

pub const fn runtime_label(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::T3 => "T3 Code",
        RuntimeKind::Rex => "Rex",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub id: String,
    pub name: String,
    pub color: ThemeColor,
    pub section: BoardSection,
    pub items: Vec<WorkItem>,
}

impl Board {
    pub fn waiting_count(&self) -> usize {
        self.items.iter().filter(|item| item.is_waiting()).count()
    }

    pub fn working_count(&self) -> usize {
        self.items_in(Column::Working).count()
    }

    pub fn items_in(&self, column: Column) -> impl Iterator<Item = &WorkItem> {
        self.items.iter().filter(move |item| item.column == column)
    }
}

/// D1, D2… of a mission: yours, or the captain's default until you decide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub id: String,
    pub text: String,
    pub by_owner: bool,
}

/// A goal and the cards, one a stage, that reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mission {
    pub id: String,
    pub board: String,
    pub title: String,
    pub goal: String,
    pub phase: MissionPhase,
    /// In stage order.
    pub cards: Vec<String>,
    pub decisions: Vec<Decision>,
    /// What the captain needs decided before it can go on.
    pub question: Option<Question>,
    pub autonomy: MissionAutonomy,
    /// The captain's latest line on it, which starts its chat.
    pub status: String,
}

pub const fn phase_label(phase: MissionPhase) -> &'static str {
    match phase {
        MissionPhase::Proposed => "Proposed",
        MissionPhase::Planning => "Plan",
        MissionPhase::Approve => "Approve",
        MissionPhase::Build => "Build",
        MissionPhase::Checks => "Checks",
        MissionPhase::Done => "Done",
        MissionPhase::Cancelled => "Cancelled",
    }
}

pub const fn phase_tint(phase: MissionPhase) -> ThemeColor {
    match phase {
        MissionPhase::Proposed | MissionPhase::Planning | MissionPhase::Approve => PALETTE.amber,
        MissionPhase::Build => PALETTE.purple,
        MissionPhase::Checks => PALETTE.accent,
        MissionPhase::Done => PALETTE.green,
        MissionPhase::Cancelled => PALETTE.text_faint,
    }
}

pub const fn autonomy_label(autonomy: MissionAutonomy) -> &'static str {
    match autonomy {
        MissionAutonomy::PauseEachStage => "Pauses after each stage",
        MissionAutonomy::RunToEnd => "Runs to the end",
    }
}

/// A live card under a message of the captain's: it shows how things stand now, not when it was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attachment {
    Mission(String),
    Card(String),
    /// The decision a mission waits for.
    Decision(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub from_user: bool,
    pub text: String,
    /// The same, read for drawing.
    pub read: Rc<MessageText>,
    pub attachments: Vec<Attachment>,
}

impl ChatMessage {
    fn new(speaker: Speaker, text: String) -> Self {
        Self {
            from_user: speaker == Speaker::User,
            read: Rc::new(MessageText::new(speaker, &text, &LinkIndex::default())),
            text,
            attachments: Vec::new(),
        }
    }

    pub fn user(text: impl Into<String>) -> Self {
        Self::new(Speaker::User, text.into())
    }

    pub fn agent(text: impl Into<String>) -> Self {
        Self::new(Speaker::Agent, text.into())
    }

    pub fn with(mut self, attachments: Vec<Attachment>) -> Self {
        self.attachments = attachments;
        self
    }
}
