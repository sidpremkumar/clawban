//! "Copy debug info": what Clawban knows about a board's inbox and its captain and minion, as plain text for a bug
//! report. Never a token or a key; the chat's words are cut short.

use std::fmt::Write as _;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::{Board, BoardContext};
use clawban_domain::chat::transcript::{Item, ItemKind};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::coordinator::obligations::{self, DeadLetter};
use clawban_domain::coordinator::updates;
use clawban_domain::ids::ThreadId;
use clawban_domain::inbox::review::{LatestRun, WATCHING_FOR};
use clawban_domain::time::Timestamp;
use rune::Tx;

use super::subject::Subject;
use crate::shell::state::AppState;

/// How many of the inbox's and the chat's last things are in it.
const ITEMS: usize = 15;
const LINES: usize = 12;

/// What the background services know. Until this window has them, most of it is unknown.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub t3_reachable: Option<bool>,
    pub can_message: Option<bool>,
    pub last_digest_check: Option<Timestamp>,
    pub last_digest_attempt: Option<Timestamp>,
    /// Since when the captain's chat is in view.
    pub in_view_since: Option<Timestamp>,
    pub captain_run: Option<LatestRun>,
    pub minion_run: Option<LatestRun>,
    pub rex_reachable: Option<bool>,
    pub dead_letters: Vec<DeadLetter>,
    /// How full each thread's context is, in words.
    pub context: Vec<(ThreadId, String)>,
    /// The pull request events sent since Clawban started, newest first.
    pub pr_events: Vec<String>,
}

fn clip(text: &str, limit: usize) -> String {
    let flat = text.replace('\n', " ⏎ ");
    let flat = flat.trim();
    if flat.chars().count() <= limit {
        return flat.to_owned();
    }
    flat.chars().take(limit).chain(['…']).collect()
}

fn ago(then: Option<Timestamp>, now: Timestamp) -> String {
    let Some(then) = then else {
        return "never".to_owned();
    };
    match now.since(then).as_seconds().max(0) {
        s @ 0..90 => format!("{s}s ago"),
        s @ 90..5400 => format!("{}m ago", s / 60),
        s => format!("{}h ago", s / 3600),
    }
}

fn yes(known: Option<bool>) -> &'static str {
    match known {
        Some(true) => "yes",
        Some(false) => "NO",
        None => "unknown",
    }
}

fn run(run: Option<LatestRun>, now: Timestamp, in_rex: bool) -> String {
    match run {
        None if in_rex => "no hook state".to_owned(),
        None => "unreadable (T3 database)".to_owned(),
        Some(LatestRun::Active) => "running".to_owned(),
        Some(LatestRun::Ended { at, .. }) => format!("idle, last run ended {}", ago(at, now)),
    }
}

/// The report about `on`, with the end of the chat that is on show.
pub fn report(on: BoardContext<'_>, chat: &[Item], known: &Known, now: Timestamp) -> String {
    let board = on.board;
    let captain = board.captain.as_ref().map(|captain| &captain.thread);
    let minion = board.minion.as_ref().map(|minion| &minion.thread);
    let mut out = String::new();
    let mut line = |text: String| {
        let _ = writeln!(out, "{text}");
    };
    line(format!("Clawban debug · board \"{}\" · {now}", board.name));
    let version = |thread: Option<&CoordinatorThread>| {
        let version = thread.and_then(|thread| thread.instructions_version);
        version.map_or_else(|| "nil".to_owned(), |version| version.to_string())
    };
    line(format!(
        "instructions: current v{}; captain v{}, minion v{}",
        updates::CURRENT_VERSION,
        version(captain),
        version(minion)
    ));
    let thread = |name: &str, thread: Option<&CoordinatorThread>, latest| {
        let id = thread.map_or("none", |thread| thread.thread_id.as_str());
        let in_rex = thread.is_some_and(|t| t.effective_runtime() == RuntimeKind::Rex);
        format!("{name} thread: {id} · {}", run(latest, now, in_rex))
    };
    line(thread("captain", captain, known.captain_run));
    line(thread("minion", minion, known.minion_run));
    let context = |thread: Option<&CoordinatorThread>, unknown: &'static str| {
        let found = known
            .context
            .iter()
            .find(|(id, _)| thread.is_some_and(|thread| thread.thread_id == *id));
        found.map_or(unknown, |(_, health)| health.as_str())
    };
    line(format!(
        "context health: captain {}; minion {}",
        context(captain, "unknown"),
        context(minion, "none")
    ));
    line(match &board.handoff_digest {
        Some(digest) => format!(
            "handoff digest (captain): session {} · written {} · {}",
            digest.session_id,
            ago(Some(digest.written_at), now),
            digest.path_or_canvas_id
        ),
        None => "handoff digest (captain): none".to_owned(),
    });
    line(format!(
        "T3 reachable: {} · can message threads: {}",
        yes(known.t3_reachable),
        yes(known.can_message)
    ));
    if board.rex.is_some() || known.rex_reachable.is_some() {
        line(format!("Rex reachable: {}", yes(known.rex_reachable)));
        for (name, thread) in [("captain", captain), ("minion", minion)] {
            if let Some(rex) = thread.and_then(|thread| thread.rex.as_ref()) {
                line(format!(
                    "Rex {name}: session {} · block {} · cli {}",
                    rex.session_id,
                    rex.block_id,
                    rex.cli.display_name()
                ));
            }
        }
    }
    let quiet = known.captain_run.map(|run| run.is_lull(now));
    line(format!(
        "digests: last check {}, last send attempt {}; captain quiet now: {}",
        ago(known.last_digest_check, now),
        ago(known.last_digest_attempt, now),
        quiet.map_or("unknown", |quiet| if quiet { "yes" } else { "no" })
    ));
    line(format!(
        "captain chat in view: {}",
        known.in_view_since.map_or_else(
            || "no".to_owned(),
            |since| format!(
                "since {} (waiting items are raised after {}s)",
                ago(Some(since), now),
                WATCHING_FOR.as_seconds()
            )
        )
    ));
    inbox(board, now, &mut line);
    owed(on, known, now, &mut line);
    line(String::new());
    line("PR events sent (newest first):".to_owned());
    if known.pr_events.is_empty() {
        line("- unknown".to_owned());
    }
    known.pr_events.iter().for_each(|event| line(event.clone()));
    line(String::new());
    line("last chat items (this thread):".to_owned());
    for item in chat.iter().skip(chat.len().saturating_sub(LINES)) {
        line(said(&item.kind));
    }
    out.trim_end().to_owned()
}

fn inbox(board: &Board, now: Timestamp, line: &mut impl FnMut(String)) {
    let open = board.inbox.iter().filter(|item| item.is_open()).count();
    line(String::new());
    line(format!(
        "inbox ({open} open, {} resolved):",
        board.inbox.len() - open
    ));
    let mut items: Vec<_> = board.inbox.iter().collect();
    items.sort_by_key(|item| item.created_at);
    for item in items.iter().skip(items.len().saturating_sub(ITEMS)) {
        let mut state = match (item.is_open(), item.is_held()) {
            (false, _) => "RESOLVED",
            (true, true) => "open/with-mate",
            (true, false) => "open",
        }
        .to_owned();
        if item.is_open() {
            if item.digested_at.is_none() {
                state += " · NOT digested to captain";
            } else if board.is_pending_captain_review(item) {
                state += " · awaiting captain review";
            }
            if item.should_notify(now, board.captain_reviews_inbox()) {
                state += " · due to notify user";
            }
        }
        line(format!(
            "- {} [{}] {} · {state}",
            item.id,
            item.kind.label(),
            clip(item.display_summary(), 90)
        ));
        let mut dates = format!(
            "    created {} · digested {} · reviewed {} · notified {}",
            ago(Some(item.created_at), now),
            ago(item.digested_at, now),
            ago(item.reviewed_at, now),
            ago(item.notified_at, now)
        );
        if item.discussed_at.is_some() {
            let _ = write!(dates, " · discussed {}", ago(item.discussed_at, now));
        }
        if item.presented_at.is_some() {
            let _ = write!(
                dates,
                " · raised while you watched {}",
                ago(item.presented_at, now)
            );
        }
        if let Some(how) = &item.resolution {
            let _ = write!(dates, " · resolution: {}", clip(how, 100));
        }
        line(dates);
    }
}

fn owed(on: BoardContext<'_>, known: &Known, now: Timestamp, line: &mut impl FnMut(String)) {
    let owed = obligations::open(on, &known.dead_letters, known.captain_run, now);
    let roles = on.coordinator_roles();
    let dead = known.dead_letters.iter();
    let dead: Vec<_> = dead
        .filter_map(|letter| Some((roles.get(&letter.thread_id)?, letter)))
        .collect();
    let batches = if dead.len() == 1 { "batch" } else { "batches" };
    let events: usize = dead.iter().map(|(_, letter)| letter.events).sum();
    line(String::new());
    line(format!(
        "obligations ({} open, {} dead-lettered {batches}, {events} undelivered events):",
        owed.len(),
        dead.len()
    ));
    if owed.is_empty() {
        line("- none".to_owned());
    }
    for each in &owed {
        line(format!(
            "- {} · {} · since {}",
            clip(&each.title, 140),
            clip(&each.detail, 160),
            ago(Some(each.since), now)
        ));
    }
    for (role, letter) in dead {
        line(format!(
            "    dead letter → {role} ({}): {} lines · {} attempts · first failed {}",
            letter.thread_id,
            letter.events,
            letter.attempts,
            ago(letter.first_failed_at, now)
        ));
    }
}

fn said(kind: &ItemKind) -> String {
    match kind {
        ItemKind::Message {
            is_user,
            text,
            from_agent,
            ..
        } => {
            let who = match (is_user, from_agent) {
                (true, true) => "agent→",
                (true, false) => "user",
                (false, _) => "assistant",
            };
            format!("- {who}: {}", clip(text, 220))
        }
        ItemKind::Tool(tool) => {
            let output = tool.output.as_ref();
            let output = output.map(|output| format!(" → {}", clip(output, 100)));
            let summary = clip(&tool.summary, 120);
            format!("- tool: {summary}{}", output.unwrap_or_default())
        }
        ItemKind::Request(text) => format!("- request: {}", clip(text, 220)),
        ItemKind::Notice { text, is_error } => {
            let kind = if *is_error { "error" } else { "notice" };
            format!("- {kind}: {}", clip(text, 220))
        }
        ItemKind::Reasoning(_) => "- (reasoning)".to_owned(),
    }
}

impl AppState {
    pub fn copy_debug_info(&mut self, subject: &Subject, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let Some(board) = view.board(subject.board) else {
            return;
        };
        let facts = view.facts(board, self.seen());
        let chat = self.chats().and_then(|chats| chats.get(subject.thread()));
        let items = chat.map_or(&[][..], |chat| chat.thread.items());
        let known = Known::default();
        let text = report(board.with(&facts), items, &known, self.now());
        tx.copy(text);
        let copied = clawban_kit::ui::Toast::new(
            clawban_kit::ui::ToastTone::Success,
            "Copied debug info",
        );
        self.show_toast(copied, tx);
    }
}
