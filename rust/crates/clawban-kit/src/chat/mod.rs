//! A chat with an agent: its transcript, and the forms that answer what the agent asks.
//!
//! The app keeps a [`ChatState`], gives [`ChatActions`] once, and builds a [`ChatCx`] for each view. What the kit can't
//! know (whether a pull request is merged, a picture's pixels) it asks a [`Lookup`] for.

mod context;
mod forms;
mod media;
mod message;
mod model;
mod pr_badge;
mod rows;
mod table;
mod text;

#[cfg(test)]
mod tests;

pub use context::{ChatActions, ChatCx, ChatState, Lookup, MediaState, NoLookup, PullRequestMark};
pub use forms::{
    Approval, ApprovalOption, FormActions, FormReply, Question, QuestionOption, Request,
    RequestForm, SecretPrompt, request_form,
};
pub use message::MessageText;
pub use model::{
    ActivitySummary, ChatBlock, ChatImage, ChatItem, ItemKind, ItemStatus, NoteKind, RequestKind,
    Speaker, ToolCall, ToolKind,
};
pub use pr_badge::{is_bare_reference, pull_request_urls, short_title};
pub use rows::{chat_block, transcript};
