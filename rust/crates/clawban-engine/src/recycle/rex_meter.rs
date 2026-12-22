//! Measures the context of a coordinator in a Rex pane. Claude Code counts its tokens in the transcript it writes; for
//! the other agents they are estimated from the text since the context was last compacted.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use clawban_domain::time::Timestamp;
use clawban_integrations::rex::telemetry::{HookSnapshot, HookState};
use clawban_integrations::rex::transcript::project_folder_name;
use serde::Deserialize;

use super::pressure::{ContextHealth, limit_of};

/// During a turn, a transcript is read again only once it grew by this much.
const WORTH_READING: u64 = 20 * 1024;
/// How far back from the end to look for the last count.
const TAIL: u64 = 512 * 1024;

/// What to measure.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// The project folder the pane works in.
    pub workspace: &'a Path,
    /// The folder with Claude Code's transcripts, `~/.claude/projects`.
    pub projects: &'a Path,
    /// What the hook last said about the pane.
    pub hook: Option<&'a HookSnapshot>,
    pub model: Option<&'a str>,
    /// The turn just ended, so the count is worth a look however little was added.
    pub turn_ended: bool,
}

/// The transcript as it was last read.
#[derive(Clone, Debug)]
struct LastRead {
    file: (PathBuf, u64),
    size: u64,
    hook: Option<(HookState, Timestamp)>,
    health: Option<ContextHealth>,
}

/// Follows one pane.
#[derive(Clone, Debug, Default)]
pub struct RexMeter {
    last: Option<LastRead>,
    reads: usize,
}

impl RexMeter {
    /// How often it read the transcript itself, rather than only looked at its size.
    pub const fn reads(&self) -> usize {
        self.reads
    }

    /// The pane's context now, as its transcript counts it. `None` when there is no transcript in the pane's own
    /// project folder.
    pub fn measure(&mut self, request: &Request<'_>) -> Option<ContextHealth> {
        let path = request.hook?.transcript_path.as_deref()?;
        let path = Path::new(path);
        let mut file = open_confined(path, request.workspace, request.projects)?;
        let found = file.metadata().ok()?;
        let hook = request.hook.map(|hook| (hook.state, hook.updated_at));
        let now = LastRead {
            file: (path.to_owned(), found.ino()),
            size: found.len(),
            hook,
            health: None,
        };
        if let Some(last) = &mut self.last
            && !is_worth_reading(last, &now, request.turn_ended)
        {
            last.hook = hook;
            return last.health;
        }
        let tail = read_tail(&mut file, now.size).ok()?;
        self.reads += 1;
        let before = self.last.take().and_then(|last| last.health);
        let health = last_usage(&tail).map(|(tokens, model)| {
            let model = model.as_deref().or(request.model);
            ContextHealth::exact(tokens, limit_of(model, Some("claude")))
        });
        let health = health.or(before);
        self.last = Some(LastRead { health, ..now });
        health
    }
}

fn is_worth_reading(last: &LastRead, now: &LastRead, turn_ended: bool) -> bool {
    let Some(grown) = now.size.checked_sub(last.size) else {
        return true;
    };
    last.file != now.file
        || last.health.is_none()
        || grown >= WORTH_READING
        || (grown > 0 && (turn_ended || hook_ended_a_turn(last.hook, now.hook)))
}

fn hook_ended_a_turn(
    last: Option<(HookState, Timestamp)>,
    now: Option<(HookState, Timestamp)>,
) -> bool {
    let (Some((before, since)), Some((state, at))) = (last, now) else {
        return false;
    };
    let is_at_rest = matches!(
        state,
        HookState::Completed | HookState::Waiting | HookState::Failed
    );
    is_at_rest && (before == HookState::Running || at > since)
}

/// Opens the transcript at `path` if it is a plain file in the project folder of `workspace`. The hook's state file
/// names it, and any program can write that, so a link or a path elsewhere is refused.
fn open_confined(path: &Path, workspace: &Path, projects: &Path) -> Option<File> {
    let projects = projects.canonicalize().ok()?;
    let folder = projects.join(project_folder_name(workspace));
    let resolves_inside = |file: &File| {
        let real = path.canonicalize().ok()?;
        let relative = real.strip_prefix(&folder).ok()?;
        let named = path.ends_with(Path::new(folder.file_name()?).join(relative));
        let on_disk = fs::symlink_metadata(&real).ok()?;
        let opened = file.metadata().ok()?;
        let is_same = (on_disk.dev(), on_disk.ino()) == (opened.dev(), opened.ino());
        (named && is_same && opened.is_file()).then_some(())
    };
    // Before it is opened, since opening a pipe waits for its other end.
    if !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    resolves_inside(&file)?;
    Some(file)
}

/// The whole lines in the last part of the file.
fn read_tail(file: &mut File, size: u64) -> std::io::Result<Vec<u8>> {
    let start = size.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::new();
    file.take(TAIL).read_to_end(&mut tail)?;
    if start > 0 {
        let line_end = tail.iter().position(|byte| *byte == b'\n');
        tail.drain(..line_end.map_or(tail.len(), |at| at + 1));
    }
    Ok(tail)
}

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type", default)]
    kind: String,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    role: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
}

/// The tokens and the model of the last answer that says them.
fn last_usage(tail: &[u8]) -> Option<(u64, Option<String>)> {
    tail.rsplit(|byte| *byte == b'\n').find_map(|line| {
        let line = serde_json::from_slice::<Line>(line).ok()?;
        let message = line.message?;
        let is_answer = line.kind == "assistant" || message.role.as_deref() == Some("assistant");
        let usage = message.usage.filter(|_| is_answer)?;
        let counts = [
            usage.input_tokens,
            usage.cache_read_input_tokens,
            usage.cache_creation_input_tokens,
        ];
        let is_told = counts.iter().any(Option::is_some);
        is_told.then(|| (counts.iter().flatten().sum(), message.model))
    })
}

/// An estimate for an agent whose transcript has no counts, from the lines of its session.
pub fn estimate_from_lines<S: AsRef<str>>(lines: &[S], model: Option<&str>) -> ContextHealth {
    let start = lines.iter().rposition(|line| is_reset(line.as_ref()));
    let live = lines[start.unwrap_or(0)..].iter().map(AsRef::as_ref);
    let bytes = live
        .filter(|line| !is_failed_compaction(line))
        .map(|line| u64::try_from(line.len()).unwrap_or(u64::MAX))
        .sum();
    ContextHealth::estimate(bytes, limit_of(model, None))
}

fn is_failed_compaction(line: &str) -> bool {
    let line = line.to_lowercase();
    line.contains("compact")
        && [
            r#""status":"failed""#,
            r#""status": "failed""#,
            r#""failed":true"#,
            "compaction failed",
        ]
        .iter()
        .any(|sign| line.contains(sign))
}

fn is_reset(line: &str) -> bool {
    if is_failed_compaction(line) {
        return false;
    }
    let line = line.trim().to_lowercase();
    let is_command = matches!(line.split_whitespace().next(), Some("/compact" | "/clear"));
    let has = |sign: &&str| line.contains(*sign);
    let is_record = [
        r#""type":"compaction""#,
        r#""type": "compaction""#,
        r#""type":"context_reset""#,
        r#""type":"session_reset""#,
    ]
    .iter()
    .any(has);
    let is_under_way = [r#""status":"running""#, r#""status":"pending""#]
        .iter()
        .any(has);
    is_command
        || ["context compacted", "conversation compacted"]
            .iter()
            .any(has)
        || (is_record && !is_under_way)
}
