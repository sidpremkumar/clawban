//! What an agent in Rex said and did, for the chat beside its card.
//!
//! Claude Code keeps a transcript, whose place the hook reports. That report could name any file, so only one of the
//! agent's own project is read. For the other CLIs it's the text in the pane.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::fd::OwnedFd;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use clawban_domain::agent_runtime::{RexAgentRef, RexCli};
use clawban_domain::chat::transcript::{Item, ItemKind, ItemStatus, Tool, ToolKind};
use clawban_domain::ids::TranscriptItemId;
use clawban_domain::time::{Clock, Span, Timestamp};
use rustix::fs::{Mode, OFlags};
use serde_json::{Map, Value};

use super::client::RexClient;
use super::private_files;
use super::redact::Redactor;
use super::telemetry::Telemetry;

/// How much of a transcript is read at a time, and how much of a long one at first.
const CHUNK: u64 = 1024 * 1024;
const LONGEST_LINE: usize = 256 * 1024;
const MOST_ITEMS: usize = 300;
const LONGEST_TEXT: usize = 6000;
/// How often the pane's text is asked for.
const CAPTURE_EVERY: Span = Span::seconds(2);
const LONGEST_CAPTURE: usize = 64 * 1024;

/// The folder in `~/.claude/projects` where Claude Code keeps the transcripts of a workspace.
pub fn project_folder_name(workspace: &Path) -> String {
    let workspace = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_owned());
    let keep = |c: char| c.is_ascii_alphanumeric() || c == '-';
    workspace
        .to_string_lossy()
        .chars()
        .map(|c| if keep(c) { c } else { '-' })
        .collect()
}

/// Opens the transcript at `path` if it is in the folder of `workspace`. `None` for any other file, and for a link
/// anywhere below `projects`.
fn open_confined(path: &Path, workspace: &Path, projects: &Path) -> Option<OwnedFd> {
    let name = project_folder_name(workspace);
    // The folder above may be reached through a link, such as /var on a Mac.
    let relative = path.strip_prefix(projects).ok().or_else(|| {
        let projects = projects.canonicalize().ok()?;
        path.strip_prefix(projects).ok()
    })?;
    let mut parts = relative.components();
    if parts.next()? != Component::Normal(name.as_ref()) {
        return None;
    }
    let mut folder = private_files::open_folder(&projects.canonicalize().ok()?).ok()?;
    let mut next: &std::ffi::OsStr = name.as_ref();
    for part in parts {
        // Neither `..` nor anything else that isn't a plain name.
        let Component::Normal(part) = part else {
            return None;
        };
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        folder = rustix::fs::openat(&folder, next, flags, Mode::empty()).ok()?;
        next = part;
    }
    if next == std::ffi::OsStr::new(&name) {
        return None;
    }
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = rustix::fs::openat(&folder, next, flags, Mode::empty()).ok()?;
    private_files::checked(&file, path).ok()?;
    Some(file)
}

/// Reads a transcript as it grows.
#[derive(Default)]
struct Tail {
    path: PathBuf,
    at: u64,
    /// In the middle of a line that is left out.
    is_skipping: bool,
    lines: usize,
    items: Vec<Item>,
}

impl Tail {
    /// Takes in what was added since the last call, up to a chunk of it.
    fn read(&mut self, file: OwnedFd, path: &Path, redactor: &Redactor) -> std::io::Result<()> {
        let mut file = File::from(file);
        let size = file.metadata()?.len();
        if self.path != path || size < self.at {
            *self = Self {
                path: path.to_owned(),
                // Of a long transcript only the end is of interest. It starts within a line.
                at: size.saturating_sub(CHUNK),
                is_skipping: size > CHUNK,
                ..Self::default()
            };
        }
        file.seek(SeekFrom::Start(self.at))?;
        let mut chunk = Vec::new();
        file.take(CHUNK).read_to_end(&mut chunk)?;

        let mut rest = &chunk[..];
        while let Some(end) = rest.iter().position(|b| *b == b'\n') {
            let (line, after) = (&rest[..end], &rest[end + 1..]);
            self.at += end as u64 + 1;
            rest = after;
            if !std::mem::take(&mut self.is_skipping) && line.len() <= LONGEST_LINE {
                self.lines += 1;
                self.items.extend(items(line, self.lines, redactor));
            }
        }
        // What is left is the start of a line. It's read again once the line has ended, unless it's too long anyway.
        if self.is_skipping || rest.len() > LONGEST_LINE {
            self.is_skipping = true;
            self.at += rest.len() as u64;
        }
        let extra = self.items.len().saturating_sub(MOST_ITEMS);
        self.items.drain(..extra);
        Ok(())
    }
}

/// The items in one line of a transcript of Claude Code.
fn items(line: &[u8], number: usize, redactor: &Redactor) -> Vec<Item> {
    let Ok(line) = serde_json::from_slice::<Map<String, Value>>(line) else {
        return Vec::new();
    };
    let text = |object: &Map<String, Value>, key: &str| {
        object.get(key).and_then(Value::as_str).map(str::to_owned)
    };
    let Some(message) = line.get("message").and_then(Value::as_object) else {
        return Vec::new();
    };
    let id = text(&line, "uuid").unwrap_or_else(|| format!("line-{number}"));
    let role = text(message, "role").or_else(|| text(&line, "type"));
    let is_user = role.as_deref() == Some("user");
    let clean = |raw: &str| {
        let clean = capped(redactor.redact(raw).trim());
        (!clean.is_empty()).then_some(clean)
    };
    let said = |text: String| ItemKind::Message {
        is_user,
        text,
        images: Vec::new(),
        from_agent: false,
    };
    let kind = |block: &Map<String, Value>| {
        let part = |key: &str| clean(block.get(key)?.as_str()?);
        match block.get("type")?.as_str()? {
            "text" => part("text").map(said),
            "thinking" => part("thinking").map(ItemKind::Reasoning),
            "tool_use" => {
                let name = text(block, "name").unwrap_or_else(|| "tool".to_owned());
                let input = block
                    .get("input")
                    .filter(|input| input.is_object() || input.is_array());
                Some(ItemKind::Tool(Tool {
                    kind: tool_kind(&name),
                    summary: name,
                    input: input.map(|input| capped(&redactor.redact(&input.to_string()))),
                    output: None,
                    page: None,
                }))
            }
            "tool_result" => {
                let output = match block.get("content")? {
                    Value::String(output) => output.clone(),
                    Value::Array(parts) => {
                        let parts = parts.iter().filter_map(|part| part.get("text")?.as_str());
                        parts.collect::<Vec<_>>().join("\n")
                    }
                    _ => return None,
                };
                Some(ItemKind::Tool(Tool {
                    kind: ToolKind::Other,
                    summary: "Tool result".to_owned(),
                    input: None,
                    output: Some(clean(&output)?),
                    page: None,
                }))
            }
            _ => None,
        }
    };
    let item = |index: usize, kind: ItemKind| Item {
        id: TranscriptItemId::new(format!("{id}-{index}")),
        status: ItemStatus::Completed,
        streaming: false,
        kind,
    };
    match message.get("content") {
        Some(Value::String(text)) => clean(text)
            .map(|text| item(0, said(text)))
            .into_iter()
            .collect(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .enumerate()
            .filter_map(|(index, block)| Some(item(index, kind(block.as_object()?)?)))
            .collect(),
        _ => Vec::new(),
    }
}

fn tool_kind(name: &str) -> ToolKind {
    let lower = name.to_lowercase();
    if lower.contains("bash") {
        ToolKind::Command
    } else if lower.contains("edit") || lower.contains("write") {
        ToolKind::Edit
    } else if name.starts_with("mcp__") || name.starts_with("clawban_") {
        ToolKind::Mcp
    } else {
        ToolKind::Other
    }
}

fn capped(text: &str) -> String {
    match text.char_indices().nth(LONGEST_TEXT) {
        Some((end, _)) => {
            let more = text[end..].chars().count();
            format!("{}\n… ({more} more characters)", &text[..end])
        }
        None => text.to_owned(),
    }
}

/// The transcript of one agent.
pub struct TranscriptReader {
    agent: RexAgentRef,
    workspace: PathBuf,
    projects: PathBuf,
    client: RexClient,
    telemetry: Arc<Telemetry>,
    redactor: Arc<Redactor>,
    clock: Arc<dyn Clock>,
    tail: Tail,
    captured: Option<(Timestamp, Vec<Item>)>,
}

/// What reading a transcript needs.
#[derive(Clone)]
pub struct TranscriptSources {
    /// `~/.claude/projects`.
    pub projects: PathBuf,
    pub client: RexClient,
    pub telemetry: Arc<Telemetry>,
    pub redactor: Arc<Redactor>,
    pub clock: Arc<dyn Clock>,
}

impl TranscriptReader {
    /// `workspace` is the folder `agent` works in.
    pub fn new(
        agent: RexAgentRef,
        workspace: impl Into<PathBuf>,
        sources: TranscriptSources,
    ) -> Self {
        Self {
            agent,
            workspace: workspace.into(),
            projects: sources.projects,
            client: sources.client,
            telemetry: sources.telemetry,
            redactor: sources.redactor,
            clock: sources.clock,
            tail: Tail::default(),
            captured: None,
        }
    }

    /// The newest items, oldest first. Blocks.
    pub fn read(&mut self) -> Vec<Item> {
        if self.agent.cli == RexCli::Claude {
            let (agent, block) = (&self.agent.agent_id, &self.agent.block_id);
            let hook = self.telemetry.snapshot(agent, block);
            if let Some(path) = hook.and_then(|hook| hook.transcript_path) {
                let path = Path::new(&path);
                let file = open_confined(path, &self.workspace, &self.projects);
                if file.is_some_and(|file| self.tail.read(file, path, &self.redactor).is_ok()) {
                    return self.tail.items.clone();
                }
            }
        }
        self.capture()
    }

    /// The text in the pane, asked for only every so often.
    fn capture(&mut self) -> Vec<Item> {
        let now = Timestamp::from(self.clock.now());
        let last = self.captured.clone();
        if let Some((at, items)) = &last
            && now.since(*at) < CAPTURE_EVERY
        {
            return items.clone();
        }
        let Ok(text) = self
            .client
            .capture(&self.agent.session_id, &self.agent.block_id)
        else {
            return last.map(|(_, items)| items).unwrap_or_default();
        };
        let mut start = text.len().saturating_sub(LONGEST_CAPTURE);
        while !text.is_char_boundary(start) {
            start += 1;
        }
        let text = self.redactor.redact(&text[start..]).trim().to_owned();
        let item = Item {
            id: TranscriptItemId::new(format!("rex-capture-{}", self.agent.block_id)),
            status: ItemStatus::Running,
            streaming: true,
            kind: ItemKind::Message {
                is_user: false,
                text,
                images: Vec::new(),
                from_agent: false,
            },
        };
        let is_blank = matches!(&item.kind, ItemKind::Message { text, .. } if text.is_empty());
        let items = if is_blank { Vec::new() } else { vec![item] };
        self.captured = Some((now, items.clone()));
        items
    }
}

#[cfg(test)]
mod tests;
