//! A thread's transcript, from the turn items T3 records. T3 changes an item in place while it is under way, so a chat
//! reads them again and [`merge`]s what changed.

mod images;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use clawban_domain::card::agent::{AgentStatus, RequestKind};
use clawban_domain::chat::transcript::{Item, ItemKind, ItemStatus, Page, Tool, ToolKind};
use clawban_domain::ids::{CanvasId, ThreadId, TranscriptItemId};
use serde_json::Value;

use super::db::turn_items::{TurnItem, TurnItemReader};
use super::db::{ChangeStamp, Database, DbError, Reading};
use super::json::{self, Document, Object};
use super::legacy;
use super::requests::{Form, PendingRequest, Questions, request_kind};
use crate::rex::redact::Redactor;
pub use images::{file_marker, image_marker, stored_page};

/// Most characters kept of a tool's output.
pub const OUTPUT_CAP: usize = 6000;
/// The height of a page whose tool call didn't say.
const PAGE_HEIGHT: u32 = 400;

/// A transcript item, and what T3 knows about it that the chat's own items don't say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadItem {
    pub ordinal: i64,
    pub item: Item,
    /// For a request: the form to answer it with, whatever its status.
    pub request: Option<PendingRequest>,
}

impl ThreadItem {
    /// The item T3 recorded, or `None` for one the chat doesn't show, such as a checkpoint. `attachments` is
    /// [`super::paths::T3Paths::attachments`].
    pub fn read(row: &TurnItem, attachments: &Path) -> Option<Self> {
        let payload = Document::parse(&row.payload)?;
        let payload = payload.root();
        let request =
            request_kind(&row.kind).map(|kind| PendingRequest::read(kind, row.id.clone(), payload));
        let kind = match &request {
            Some(request) => ItemKind::Request(request_text(request.kind, payload)),
            None => item_kind(&row.kind, payload, attachments)?,
        };
        Some(Self {
            ordinal: row.ordinal,
            item: Item {
                id: row.id.clone(),
                status: item_status(&row.status),
                streaming: payload.flag("streaming") == Some(true),
                kind,
            },
            request,
        })
    }

    fn waiting_request(&self) -> Option<&PendingRequest> {
        let is_waiting = self.item.status == ItemStatus::Waiting;
        self.request.as_ref().filter(|_| is_waiting)
    }
}

fn item_status(word: &str) -> ItemStatus {
    match word {
        "pending" => ItemStatus::Pending,
        "running" => ItemStatus::Running,
        "waiting" => ItemStatus::Waiting,
        "completed" => ItemStatus::Completed,
        "failed" => ItemStatus::Failed,
        "interrupted" => ItemStatus::Interrupted,
        "cancelled" => ItemStatus::Cancelled,
        _ => ItemStatus::Unknown,
    }
}

fn item_kind(kind: &str, payload: Object<'_>, attachments: &Path) -> Option<ItemKind> {
    let text = |key| payload.text(key).unwrap_or_default();
    let title = payload.filled("title");
    let notice = |text: &str, is_error| {
        Some(ItemKind::Notice {
            text: text.to_owned(),
            is_error,
        })
    };
    let tool = |kind, summary, input: &str, output| {
        Some(ItemKind::Tool(Tool {
            kind,
            summary,
            input: Some(input.to_owned()),
            output: capped(output),
            page: None,
        }))
    };
    let summary =
        |verb: &str, what: &str, limit| format!("{verb} {}", code(&first_line(what, limit)));
    match kind {
        "user_message" => Some(user_message(payload, attachments)),
        "assistant_message" => Some(ItemKind::Message {
            is_user: false,
            text: text("text").to_owned(),
            images: Vec::new(),
            from_agent: false,
        }),
        "reasoning" => Some(ItemKind::Reasoning(text("text").to_owned())),
        "command_execution" => {
            let command = text("input");
            let output = payload.text("output").unwrap_or_default();
            tool(
                ToolKind::Command,
                summary("Ran", command, 70),
                command,
                output,
            )
        }
        "file_change" => {
            let (file, diff) = (text("fileName"), text("diffStr"));
            let verb = if diff.starts_with("--- /dev/null") {
                "Created"
            } else {
                "Edited"
            };
            let name = file.trim_end_matches('/').rsplit('/').next();
            let name = name.filter(|name| !name.is_empty()).unwrap_or("file");
            tool(ToolKind::Edit, format!("{verb} {}", code(name)), file, diff)
        }
        "dynamic_tool" | "mcp_tool_call" => Some(ItemKind::Tool(called_tool(payload, title))),
        "file_search" => {
            let pattern = payload.text("pattern").or(title).unwrap_or_default();
            let found = payload.objects("results");
            let files: Vec<_> = found.filter_map(|r| r.text("fileName")).collect();
            let summary = summary("Searched", pattern, 50);
            tool(ToolKind::Search, summary, pattern, &files.join("\n"))
        }
        "web_search" => {
            let asked = payload.texts("patterns").unwrap_or_default();
            let query = asked.first().copied().or(title).unwrap_or_default();
            let result = |r: Object<'_>| {
                let part = |key| r.text(key).unwrap_or_default();
                format!("{}  {}", part("title"), part("url"))
            };
            let results: Vec<_> = payload.objects("results").map(result).collect();
            let summary = summary("Searched the web for", query, 50);
            tool(ToolKind::Web, summary, query, &results.join("\n"))
        }
        "subagent" => Some(ItemKind::Tool(Tool {
            kind: ToolKind::Subagent,
            summary: format!("Subagent: {}", title.unwrap_or("task")),
            input: capped(text("prompt")),
            output: capped(text("result")),
            page: None,
        })),
        "error" => {
            let failure = payload.object("failure").and_then(|f| f.text("message"));
            notice(failure.or(title).unwrap_or("Error"), true)
        }
        "notification" => notice(payload.filled("summary")?, false),
        "system_notice" => {
            let said = payload.text("message").or(title);
            notice(said.filter(|text| !text.trim().is_empty())?, false)
        }
        "compaction" => notice("Context compacted", false),
        "run_interrupt_result" => notice(payload.text("message").unwrap_or("Interrupted"), true),
        _ => None,
    }
}

fn user_message(payload: Object<'_>, attachments: &Path) -> ItemKind {
    let from_agent = payload.text("createdBy").is_some_and(|by| by != "user");
    let text = payload.text("text").unwrap_or_default();
    let text = if from_agent {
        legacy::message(text)
    } else {
        text.into()
    };
    let (text, images) = images::extract(&text, payload, attachments);
    ItemKind::Message {
        is_user: true,
        text,
        images,
        from_agent,
    }
}

fn called_tool(payload: Object<'_>, title: Option<&str>) -> Tool {
    let name = payload.text("toolName").or(title).unwrap_or("tool");
    let name = name
        .rsplit("__")
        .find(|part| !part.is_empty())
        .unwrap_or(name);
    let output = payload.value("output");
    Tool {
        kind: ToolKind::Mcp,
        summary: format!("Called {name}"),
        input: payload.value("input").map(compact_json),
        output: capped(&output.map(tool_output).unwrap_or_default()),
        page: output.filter(|_| name == "html_render").and_then(page),
    }
}

/// A result as text: the text itself, the text parts of a list, else its JSON.
fn tool_output(output: &Value) -> String {
    let parts = output.as_array().into_iter().flatten();
    let texts: Vec<_> = parts
        .filter_map(|part| json::object(part)?.text("text"))
        .collect();
    if texts.is_empty() {
        compact_json(output)
    } else {
        texts.join("\n")
    }
}

fn compact_json(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The page an `html_render` call drew. Its result is an object, or JSON text, at one of a few depths.
fn page(output: &Value) -> Option<Page> {
    let read = |result: Object<'_>| {
        let page = result.object("htmlRender")?;
        Some(Page {
            attachment_id: page.owned("attachmentId")?,
            title: page.text("title").unwrap_or_default().to_owned(),
            height: page
                .count("height")
                .and_then(|height| height.try_into().ok())
                .unwrap_or(PAGE_HEIGHT),
        })
    };
    let read_text = |text: &str| read(Document::parse(text)?.root());
    if let Some(text) = output.as_str() {
        return read_text(text);
    }
    let result = json::object(output)?;
    let structured = result.object("structuredContent").and_then(read);
    let content = || {
        let text = result.text("content").and_then(read_text);
        let mut parts = result.objects("content");
        text.or_else(|| parts.find_map(|part| read_text(part.text("text")?)))
    };
    structured.or_else(content).or_else(|| read(result))
}

/// What the transcript says about a request: the questions with their options, the command, or which secret (never its
/// value, which T3 doesn't record).
fn request_text(kind: RequestKind, payload: Object<'_>) -> String {
    match kind {
        RequestKind::Question => {
            let answers = payload
                .object("questionAnswer")
                .and_then(|answer| answer.object("answers"));
            let questions = payload.objects("questions");
            let texts: Vec<_> = questions
                .filter_map(|question| question_text(question, answers))
                .collect();
            if texts.is_empty() {
                "The captain asked a question.".to_owned()
            } else {
                texts.join("\n\n")
            }
        }
        RequestKind::Approval => {
            match first_line(payload.text("prompt").unwrap_or_default(), 200) {
                prompt if prompt.is_empty() => "Approval needed".to_owned(),
                prompt => format!("Approval needed: {}", code(&prompt)),
            }
        }
        RequestKind::Secret => {
            let label = payload.filled("label").or_else(|| payload.filled("title"));
            let outcome = match payload.text("secretStatus") {
                Some(done @ ("saved" | "declined" | "cancelled")) => format!(" ({done})"),
                _ => String::new(),
            };
            format!("Asked for {}{outcome}", label.unwrap_or("a secret"))
        }
        RequestKind::Link => match payload.filled("label").or_else(|| payload.filled("url")) {
            Some(what) => format!("Asked to link an environment: {what}"),
            None => "Asked to link an environment".to_owned(),
        },
    }
}

/// A question, its options with a check at each one picked, and what the user typed instead.
fn question_text(question: Object<'_>, answers: Option<Object<'_>>) -> Option<String> {
    let text = question.text("question")?;
    let id = question.text("id");
    let answer = id.zip(answers).and_then(|(id, answers)| {
        let several = answers.texts(id);
        several.or_else(|| answers.text(id).map(|one| vec![one]))
    });
    let given: Vec<_> = answer
        .unwrap_or_default()
        .into_iter()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect();
    let options: Vec<_> = question
        .objects("options")
        .filter_map(|option| option.text("label"))
        .collect();
    let mut lines = vec![text.to_owned()];
    lines.extend(options.iter().map(|option| {
        let mark = if given.contains(option) { '✓' } else { '•' };
        format!("{mark} {option}")
    }));
    let typed = given.iter().filter(|text| !options.contains(text));
    lines.extend(typed.map(|text| format!("✎ You wrote: {text}")));
    Some(lines.join("\n"))
}

/// The first line with something on it, cut after `limit` characters. "…" says there is more.
fn first_line(text: &str, limit: usize) -> String {
    let body = text.trim_start_matches('\n');
    let (line, more) = match body.split_once('\n') {
        Some((line, _)) => (line, true),
        None => (body, body.len() < text.len()),
    };
    let line = line.trim();
    match line.char_indices().nth(limit) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None if more => format!("{line} …"),
        None => line.to_owned(),
    }
}

fn code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'"))
}

/// `text` cut to [`OUTPUT_CAP`], or `None` when it is empty.
fn capped(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    Some(match text.char_indices().nth(OUTPUT_CAP) {
        Some((cut, _)) => {
            let (kept, rest) = text.split_at(cut);
            format!("{kept}\n… ({} more characters)", rest.chars().count())
        }
        None => text.to_owned(),
    })
}

/// Puts new and changed items into `items`, which stays in thread order. Whether anything changed.
pub fn merge(items: &mut Vec<ThreadItem>, changed: Vec<ThreadItem>) -> bool {
    let mut places: HashMap<TranscriptItemId, usize> = items
        .iter()
        .enumerate()
        .map(|(place, item)| (item.item.id.clone(), place))
        .collect();
    let mut any = false;
    for new in changed {
        let place = *places.entry(new.item.id.clone()).or_insert(items.len());
        match items.get_mut(place) {
            Some(old) if *old == new => continue,
            Some(old) => *old = new,
            None => items.push(new),
        }
        any = true;
    }
    if any {
        items.sort_by_key(|item| item.ordinal);
    }
    any
}

/// The newest request that waits and can be answered in Clawban.
pub fn pending_request(items: &[ThreadItem]) -> Option<&PendingRequest> {
    let mut waiting = items.iter().rev().filter_map(ThreadItem::waiting_request);
    waiting.find(|request| request.can_answer_here())
}

/// The newest questions that wait for an answer.
pub fn pending_questions(items: &[ThreadItem]) -> Option<&Questions> {
    let mut waiting = items.iter().rev().filter_map(ThreadItem::waiting_request);
    waiting.find_map(|request| match &request.form {
        Form::Questions(questions) => Some(questions),
        _ => None,
    })
}

/// A thread's latest run, as its chat shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunState {
    Idle,
    Running,
    WaitingForInput,
    Done,
    /// With the error, when the transcript ends in one.
    Failed(Option<String>),
    Interrupted,
}

/// The state to show, from the latest run's status and the requests in the transcript.
pub fn run_state(latest_run: Option<AgentStatus>, items: &[ThreadItem]) -> RunState {
    let is_request = |item: &ThreadItem| matches!(item.item.kind, ItemKind::Request(_));
    let mut requests = items.iter().filter(|item| is_request(item));
    if requests.any(|item| item.item.status == ItemStatus::Waiting) {
        return RunState::WaitingForInput;
    }
    match latest_run {
        Some(
            AgentStatus::Queued
            | AgentStatus::Preparing
            | AgentStatus::Starting
            | AgentStatus::Running,
        ) => RunState::Running,
        Some(AgentStatus::Waiting) => RunState::WaitingForInput,
        Some(AgentStatus::Completed) => RunState::Done,
        Some(AgentStatus::Failed) => {
            RunState::Failed(items.last().and_then(|last| match &last.item.kind {
                ItemKind::Notice {
                    text,
                    is_error: true,
                } => Some(text.clone()),
                _ => None,
            }))
        }
        Some(AgentStatus::Interrupted | AgentStatus::Cancelled) => RunState::Interrupted,
        _ => RunState::Idle,
    }
}

/// The canvas each tool call drew, by item. Only the latest call for a canvas counts: they all show the same live page.
pub fn inline_canvases(items: &[ThreadItem]) -> HashMap<TranscriptItemId, CanvasId> {
    let mut latest = HashMap::new();
    for item in items {
        let ItemKind::Tool(tool) = &item.item.kind else {
            continue;
        };
        let draws = ["clawban_canvas_publish", "clawban_sketch"];
        if !draws.iter().any(|name| tool.summary.contains(name)) {
            continue;
        }
        let output = tool.output.as_deref().unwrap_or_default();
        let id = output.split_once("Canvas id: ").map(|(_, rest)| {
            let end = rest.find(|c: char| !c.is_alphanumeric() && c != '-');
            &rest[..end.unwrap_or(rest.len())]
        });
        if let Some(id) = id.filter(|id| !id.is_empty()) {
            latest.insert(id.to_owned(), item.item.id.clone());
        }
    }
    latest
        .into_iter()
        .map(|(canvas, item)| (item, CanvasId::new(canvas)))
        .collect()
}

/// Follows a thread's transcript: each [`Self::read`] gets only what changed since the last,
/// without the secrets its redactor knows.
#[derive(Clone)]
pub struct TranscriptReader {
    rows: TurnItemReader,
    thread: ThreadId,
    redactor: Arc<Redactor>,
    /// The database and the latest run at the last [`Self::read_changes`].
    last: Option<(ChangeStamp, Option<AgentStatus>)>,
}

/// What changed in a thread since the last read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    /// For [`merge`].
    pub items: Vec<ThreadItem>,
    /// `None` when the thread never ran.
    pub latest_run: Option<AgentStatus>,
}

impl TranscriptReader {
    /// Reads `thread` from its newest [`super::db::turn_items::FIRST_READ`] items on.
    pub fn new(thread: ThreadId, redactor: Arc<Redactor>) -> Self {
        Self {
            rows: TurnItemReader::new(thread.clone(), super::db::turn_items::FIRST_READ),
            thread,
            redactor,
            last: None,
        }
    }

    /// `attachments` is [`super::paths::T3Paths::attachments`].
    pub fn read(&mut self, database: &Database, attachments: &Path) -> Result<Batch, DbError> {
        Ok(Batch {
            items: self.items(database, attachments)?,
            latest_run: database.latest_run_status(&self.thread)?,
        })
    }

    /// Like [`Self::read`], but says so when neither the items nor the latest run changed. While T3 has written
    /// nothing at all, that takes one small query and reads no row of the thread. The first one is always `Changed`.
    pub fn read_changes(
        &mut self,
        database: &Database,
        attachments: &Path,
    ) -> Result<Reading<Batch>, DbError> {
        let stamp = database.change_stamp()?;
        if self.last.is_some_and(|(last, _)| last == stamp) {
            return Ok(Reading::Unchanged);
        }
        // The items last: the reader has moved past them then, so nothing after it may fail.
        let latest_run = database.latest_run_status(&self.thread)?;
        let items = self.items(database, attachments)?;
        let last = self.last.replace((stamp, latest_run));
        if items.is_empty() && last.is_some_and(|(_, run)| run == latest_run) {
            return Ok(Reading::Unchanged);
        }
        Ok(Reading::Changed(Batch { items, latest_run }))
    }

    fn items(
        &mut self,
        database: &Database,
        attachments: &Path,
    ) -> Result<Vec<ThreadItem>, DbError> {
        let mut rows = self.rows.read(database)?;
        let items = rows.iter_mut().filter_map(|row| {
            row.payload = json::masked(&row.payload, &self.redactor);
            ThreadItem::read(row, attachments)
        });
        Ok(items.collect())
    }
}

#[cfg(test)]
mod tests;
