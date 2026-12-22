//! What a chat transcript holds.

use crate::ids::TranscriptItemId;

/// An image in a message.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Image {
    pub name: String,
    /// Where the file is.
    pub path: String,
    /// Clawban sent it as a file path in the message's text.
    pub sent_as_path: bool,
}

/// A tool call's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Command,
    Edit,
    /// A tool of an MCP server.
    Mcp,
    Search,
    Web,
    Subagent,
    Other,
}

/// A page an agent drew in the chat.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Page {
    /// The file the runtime keeps it in.
    pub attachment_id: String,
    pub title: String,
    pub height: u32,
}

/// A tool call.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tool {
    pub kind: ToolKind,
    /// One line, such as "Ran `cargo test`".
    pub summary: String,
    pub input: Option<String>,
    pub output: Option<String>,
    pub page: Option<Page>,
}

/// The state of a transcript item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemStatus {
    Pending,
    Running,
    Waiting,
    Completed,
    Failed,
    Interrupted,
    Cancelled,
    Unknown,
}

impl ItemStatus {
    /// Still under way.
    pub const fn is_live(self) -> bool {
        matches!(self, Self::Pending | Self::Running | Self::Waiting)
    }

    /// Ended without finishing.
    pub const fn is_bad(self) -> bool {
        matches!(self, Self::Failed | Self::Interrupted | Self::Cancelled)
    }
}

/// What a transcript item is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Message {
        is_user: bool,
        text: String,
        images: Vec<Image>,
        /// It came through Clawban or an agent, not the runtime's own composer.
        from_agent: bool,
    },
    Reasoning(String),
    Tool(Tool),
    /// A question, approval or secret request for the user.
    Request(String),
    Notice {
        text: String,
        is_error: bool,
    },
}

/// One item of a transcript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: TranscriptItemId,
    pub status: ItemStatus,
    /// Its text is still coming in.
    pub streaming: bool,
    pub kind: ItemKind,
}
