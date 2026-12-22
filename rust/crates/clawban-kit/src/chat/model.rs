//! What a transcript is made of, as plain values. The app sorts an agent's thread into these.

use std::rc::Rc;

use rune::Icon;

use super::message::MessageText;
use crate::markdown::Media;
use crate::ui::icons;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    User,
    Agent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemStatus {
    Running,
    /// It waits for the user.
    Waiting,
    /// Nothing is left to say about it.
    #[default]
    Done,
    Failed,
    /// Interrupted or cancelled.
    Stopped,
}

impl ItemStatus {
    pub const fn is_live(self) -> bool {
        matches!(self, Self::Running | Self::Waiting)
    }
}

/// Who a message that isn't the user talking is from. The chat shows it as one quiet line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Minion,
    Captain,
    Clawban,
    Inbox,
    Instructions,
}

impl NoteKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Minion => "Minion",
            Self::Captain => "Captain",
            Self::Clawban => "Clawban",
            Self::Inbox => "Inbox",
            Self::Instructions => "Starting instructions",
        }
    }

    pub const fn icon(self) -> &'static Icon {
        match self {
            Self::Minion => &icons::ROBOT,
            Self::Captain => &icons::SAILBOAT,
            Self::Clawban => &icons::BOLT,
            Self::Inbox => &icons::TRAY,
            Self::Instructions => &icons::DOCUMENT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Command,
    Edit,
    Mcp,
    Search,
    Web,
    Subagent,
    Other,
}

impl ToolKind {
    pub const fn icon(self) -> &'static Icon {
        match self {
            Self::Command => &icons::TERMINAL,
            Self::Edit => &icons::PENCIL,
            Self::Mcp => &icons::WRENCH,
            Self::Search => &icons::SEARCH,
            Self::Web => &icons::GLOBE,
            Self::Subagent => &icons::PEOPLE,
            Self::Other => &icons::GEAR,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall {
    pub kind: ToolKind,
    /// One line of markdown: "Ran `cargo test`".
    pub summary: String,
    /// The whole command, arguments or pattern.
    pub input: Option<String>,
    /// What came back: output, a diff, a result.
    pub output: Option<String>,
}

impl ToolCall {
    /// What unfolding it shows, and whether each is output.
    pub(super) fn details(&self) -> Vec<(&str, bool)> {
        let input = self.input.as_deref().filter(|text| {
            // An edit's diff says it all.
            let said = self.kind == ToolKind::Edit && self.output.is_some();
            !text.is_empty() && !said && (self.output.is_some() || *text != self.summary)
        });
        let output = self.output.as_deref().map(|text| (text, true));
        input
            .map(|text| (text, false))
            .into_iter()
            .chain(output)
            .collect()
    }
}

/// What an agent is waiting for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    Approval,
    Question,
    Secret,
    /// Linking another environment, which only T3 Code can do.
    Link,
}

impl RequestKind {
    pub const fn icon(self) -> &'static Icon {
        match self {
            Self::Approval => &icons::SHIELD_FILL,
            Self::Question => &icons::BUBBLE_QUESTION_FILL,
            Self::Secret => &icons::KEY_FILL,
            Self::Link => &icons::LINK,
        }
    }

    pub(super) const fn waiting_label(self) -> &'static str {
        match self {
            Self::Approval => "Waiting for your approval",
            Self::Question => "Waiting for your answer",
            Self::Secret => "Waiting for a secret",
            Self::Link => "Waiting for a linked environment",
        }
    }

    pub(super) fn done_label(self, text: &str) -> &'static str {
        let mut lines = text.lines();
        match self {
            Self::Approval => "Asked for approval",
            Self::Question if lines.any(|line| line.starts_with(['✓', '✎'])) => {
                "Asked · answered"
            }
            Self::Question => "Asked",
            Self::Secret => "Asked for a secret",
            Self::Link => "Asked to link",
        }
    }
}

/// A picture sent with a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatImage {
    pub media: Media,
    /// The agent got its path in the text, not the picture itself.
    pub sent_as_path: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    Message {
        speaker: Speaker,
        text: Rc<MessageText>,
        images: Vec<ChatImage>,
    },
    Note {
        kind: NoteKind,
        summary: String,
        body: Rc<MessageText>,
    },
    Reasoning(String),
    Tool(ToolCall),
    Request {
        kind: RequestKind,
        text: String,
        /// How many things its form under the chat asks. `None` when only T3 Code can answer it.
        form: Option<usize>,
    },
    Notice {
        text: String,
        error: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatItem {
    pub id: String,
    pub status: ItemStatus,
    /// Its text is still arriving.
    pub streaming: bool,
    pub kind: ItemKind,
}

impl ChatItem {
    pub fn new(id: impl Into<String>, kind: ItemKind) -> Self {
        Self {
            id: id.into(),
            status: ItemStatus::default(),
            streaming: false,
            kind,
        }
    }

    pub fn status(mut self, status: ItemStatus) -> Self {
        self.status = status;
        self
    }

    pub fn streaming(mut self) -> Self {
        self.streaming = true;
        self
    }

    pub(super) fn is_live(&self) -> bool {
        self.streaming || self.status.is_live()
    }
}

/// The one line a run of work folds into: "Edited 2 files, ran 3 commands".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivitySummary {
    /// Inline markdown.
    pub text: String,
    /// How much more is inside.
    pub detail: Option<String>,
    pub failed: usize,
    /// `text` is the step running now.
    pub live: bool,
    /// `text` is a message of Clawban's.
    pub from_clawban: bool,
}

/// What the chat draws: something on its own, or the work between two messages.
#[derive(Clone, Debug, PartialEq)]
pub enum ChatBlock {
    Item(ChatItem),
    Activity {
        summary: ActivitySummary,
        items: Vec<ChatItem>,
    },
}

impl ChatBlock {
    /// The first item's id, so work stays unfolded while more is added to it.
    pub fn id(&self) -> &str {
        match self {
            Self::Item(item) => &item.id,
            Self::Activity { items, .. } => items.first().map_or("", |item| &item.id),
        }
    }
}
