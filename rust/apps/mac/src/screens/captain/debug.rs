//! "Copy debug info": what Clawban knows about a board's inbox and its captain and minion, as plain text for a bug
//! report. Never a token or a key; the chat's words are cut short.

use std::fmt::Write as _;

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::{Board, BoardContext};
use clawban_domain::chat::text::clip;
use clawban_domain::chat::transcript::{Item, ItemKind};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::coordinator::obligations::{self, DeadLetter};
use clawban_domain::coordinator::updates;
use clawban_domain::ids::ThreadId;
use clawban_domain::inbox::review::{LatestRun, WATCHING_FOR};
use clawban_domain::time::Timestamp;
use clawban_engine::monitor::Reach;
use clawban_engine::services::Desk;
use clawban_integrations::rex::hooks::{HookError, HookStatus, TRUST_HINT};
use clawban_kit::ui::{Toast, ToastTone};
use rune::Tx;

use super::subject::Subject;
use crate::screens::settings::outside::Outside;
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
    /// When Rex's hook last said something about the captain.
    pub hook_spoke_at: Option<Timestamp>,
    /// Whether Codex runs that hook.
    pub codex_hook: Option<&'static str>,
    /// Why nothing is asked of GitHub now.
    pub github_pause: Option<String>,
    pub dead_letters: Vec<DeadLetter>,
    /// How full each thread's context is, in words.
    pub context: Vec<(ThreadId, String)>,
    /// The pull request events sent since Clawban started, newest first.
    pub pr_events: Vec<String>,
}

fn ago(then: Option<Timestamp>, now: Timestamp) -> String {
    then.map_or_else(|| "never".to_owned(), |then| now.since(then).ago())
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

fn trust(status: Result<HookStatus, HookError>) -> &'static str {
    match status {
        Ok(HookStatus::Installed) => "trusted",
        Ok(HookStatus::Untrusted) => TRUST_HINT,
        Ok(HookStatus::NotInstalled) => "not installed",
        Ok(HookStatus::Outdated) => "outdated, install it again",
        Err(_) => "unknown, its settings can't be read",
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
    let health = |thread: &CoordinatorThread| {
        let mut known = known.context.iter();
        let found = known.find(|(id, _)| thread.thread_id == *id);
        found.map(|(_, health)| health.as_str())
    };
    let context = |thread: Option<&CoordinatorThread>, unknown: &'static str| {
        thread.and_then(health).unwrap_or(unknown)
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
    for mission in on.missions.iter().filter(|mission| mission.is_open()) {
        let mate = mission.mate.as_ref().map(|mate| &mate.thread);
        if let Some(health) = mate.and_then(health) {
            let title = clip(&mission.title, 60);
            line(format!("context health (mission \"{title}\"): {health}"));
        }
    }
    line(format!(
        "T3 reachable: {} · can message threads: {}",
        yes(known.t3_reachable),
        yes(known.can_message)
    ));
    if board.rex.is_some() || known.rex_reachable.is_some() {
        // What the hook says comes by itself. Without it Clawban has to look at the pane.
        let tier = match known.hook_spoke_at {
            Some(_) => "Tier 1 (hook)",
            None => "Tier 3 (poll)",
        };
        line(format!(
            "Rex reachable: {} · tier: {tier} · hook age: {}",
            yes(known.rex_reachable),
            ago(known.hook_spoke_at, now)
        ));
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
    if let Some(status) = known.codex_hook {
        line(format!("Codex /hooks trust: {status}"));
    }
    if let Some(why) = &known.github_pause {
        line(format!("GitHub paused: {}", clip(why, 140)));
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

/// What the services know about `on`. Reads the threads' latest runs, so it blocks.
fn known(
    desk: &Desk,
    outside: &Outside,
    on: BoardContext<'_>,
    is_live: bool,
    now: Timestamp,
) -> Known {
    let health = desk.monitor.health();
    let reached = |reach: &Reach| match reach {
        Reach::NotAsked => None,
        Reach::Answers => Some(true),
        Reach::Silent(_) => Some(false),
    };
    let run = |thread: Option<&CoordinatorThread>| desk.tools.eyes.latest_run(thread?);
    let roles = on.coordinator_roles();
    let roles = roles
        .iter()
        .map(|(thread, role)| ((*thread).clone(), role.as_str()))
        .collect();
    let mail = desk.tools.mail.lock();
    let (dead_letters, pr_events) = (
        mail.outbox.dead_letters(),
        mail.log.report(&roles, now, ITEMS),
    );
    drop(mail);
    let threads = roles.keys().cloned();
    let context = threads.filter_map(|thread| {
        let health = desk.gauge.health(&thread)?;
        Some((thread, health.summary()))
    });
    let captain = on.board.captain.as_ref().map(|captain| &captain.thread);
    let eyes = &desk.tools.eyes;
    let rounds = desk.triage.rounds(on.board.id);
    let in_rex = |thread: &CoordinatorThread| thread.effective_runtime() == RuntimeKind::Rex;
    let has_rex = on.board.rex.is_some() || captain.is_some_and(in_rex);
    let codex = has_rex
        .then(|| outside.hook_status(RexCli::Codex))
        .flatten();
    Known {
        context: context.collect(),
        last_digest_check: rounds.checked_at,
        last_digest_attempt: rounds.tried_at,
        in_view_since: rounds.in_view_since,
        hook_spoke_at: captain.and_then(|captain| eyes.hook_spoke_at(captain)),
        codex_hook: codex.map(trust),
        github_pause: eyes.github_pause().map(|why| why.to_string()),
        t3_reachable: reached(&health.t3),
        rex_reachable: reached(&health.rex),
        can_message: Some(is_live),
        captain_run: run(captain),
        minion_run: run(on.board.minion.as_ref().map(|minion| &minion.thread)),
        dead_letters,
        pr_events,
    }
}

impl AppState {
    pub fn copy_debug_info(&mut self, subject: &Subject, tx: &mut Tx) {
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let (board, seen, outside) = (subject.board, self.seen(), Outside::of(self));
        let chat = self.chats().and_then(|chats| chats.get(subject.thread()));
        let items = chat.map_or_else(Vec::new, |chat| chat.thread.items().to_vec());
        let is_live = self.is_live();
        let write = move || {
            let view = engine.view();
            let board = view.board(board)?;
            let facts = view.facts(board, seen);
            let on = board.with(&facts);
            let known = engine
                .services()
                .map(|desk| known(&desk, &outside, on, is_live, seen.now));
            Some(report(on, &items, &known.unwrap_or_default(), seen.now))
        };
        let copy = |app: &mut Self, text: Option<String>, tx: &mut Tx| {
            if let Some(text) = text {
                tx.copy(text);
                let copied = Toast::new(ToastTone::Success, "Copied debug info");
                app.show_toast(copied, tx);
            }
        };
        self.in_background(write, copy, tx);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use clawban_domain::agent_runtime::{RexAgentRef, WorktreeKind};
    use clawban_domain::board::mission_facts::{MissionFacts, MissionStanding};
    use clawban_domain::coordinator::{Captain, HandoffDigest, Minion, MissionMate};
    use clawban_domain::ids::{
        AgentId, BatchId, BoardId, InboxItemId, MissionId, RexBlockId, RexSessionId, RexWindowId,
    };
    use clawban_domain::inbox::{InboxItem, InboxKind};
    use clawban_domain::pr::events::{EventLog, Outcome, Via};
    use clawban_engine::recycle::pressure::ContextHealth;

    use super::*;

    const NOW: Timestamp = Timestamp::from_unix(1_800_000_000);

    const fn before(seconds: i64) -> Timestamp {
        Timestamp::from_unix(1_800_000_000 - seconds)
    }

    fn board() -> Board {
        let mut board = Board::new(
            BoardId::from_bytes([1; 16]),
            "Infra",
            Vec::new(),
            before(9000),
        );
        let thread = |id: &str| CoordinatorThread::new(ThreadId::new(id), before(9000));
        board.captain = Some(Captain {
            thread: thread("m-1"),
        });
        board.minion = Some(Minion {
            thread: thread("n-1"),
        });
        board
    }

    fn item(kind: InboxKind, summary: &str, created: i64) -> InboxItem {
        InboxItem::new(
            InboxItemId::new("ib-1"),
            kind,
            summary,
            "x",
            before(created),
        )
    }

    fn written(board: &Board, known: &Known) -> String {
        report(board.with(&[]), &[], known, NOW)
    }

    #[test]
    fn the_inboxs_state_is_in_it_and_that_it_was_never_digested() {
        let mut board = board();
        board.inbox = vec![item(InboxKind::Action, "Apply it", 60)];
        let known = Known {
            captain_run: Some(LatestRun::Ended {
                at: Some(before(600)),
                cleanly: true,
            }),
            ..Known::default()
        };
        let text = written(&board, &known);
        for words in [
            "\"Infra\"",
            "NOT digested to captain",
            "captain quiet now: yes",
            "m-1",
        ] {
            assert!(text.contains(words), "{words} isn't in {text}");
        }
    }

    #[test]
    fn it_says_how_full_the_captains_session_is_and_who_wrote_its_digest() {
        let mut board = board();
        board.handoff_digest = Some(HandoffDigest {
            session_id: "m-1".into(),
            written_at: before(600),
            path_or_canvas_id: "canvas:handoff-1".to_owned(),
        });
        let health = ContextHealth::exact(172_000, 200_000);
        let known = Known {
            context: vec![(ThreadId::new("m-1"), health.summary())],
            ..Known::default()
        };
        let text = written(&board, &known);
        for words in [
            "context health: captain 86% high (172k / 200k, exact); minion none",
            "handoff digest (captain): session m-1 · written 10m ago · canvas:handoff-1",
        ] {
            assert!(text.contains(words), "{words} isn't in {text}");
        }
    }

    #[test]
    fn a_board_in_rex_says_how_clawban_hears_of_it() {
        let mut board = board();
        let thread = board.captain.as_mut().map(|captain| &mut captain.thread);
        let thread = thread.unwrap();
        thread.runtime = Some(RuntimeKind::Rex);
        thread.rex = Some(RexAgentRef {
            agent_id: AgentId::new("cb_0123456789abcdef0123456789abcdef"),
            session_id: RexSessionId::new("session-1"),
            window_id: RexWindowId::new("window:1111"),
            block_id: RexBlockId::new("block-1"),
            cli: RexCli::Claude,
            model: None,
            worktree_kind: WorktreeKind::Git,
            pane_count: None,
        });
        let hears = Known {
            rex_reachable: Some(true),
            hook_spoke_at: Some(before(60)),
            codex_hook: Some(trust(Ok(HookStatus::Untrusted))),
            github_pause: Some("GitHub's rate limit is used up.".to_owned()),
            ..Known::default()
        };
        let text = written(&board, &hears);
        for words in [
            "Rex reachable: yes · tier: Tier 1 (hook) · hook age: 60s ago",
            "Rex captain: session session-1 · block block-1 · cli Claude",
            "Codex /hooks trust: Run /hooks in codex to trust Clawban's hooks",
            "GitHub paused: GitHub's rate limit is used up.",
        ] {
            assert!(text.contains(words), "{words} isn't in {text}");
        }
        let looks = Known {
            rex_reachable: Some(false),
            ..Known::default()
        };
        let text = written(&board, &looks);
        let words = "Rex reachable: NO · tier: Tier 3 (poll) · hook age: never";
        assert!(text.contains(words), "{text}");
        assert!(
            !text.contains("Codex") && !text.contains("GitHub"),
            "{text}"
        );
    }

    #[test]
    fn it_says_how_full_the_mates_of_open_missions_are() {
        let mission = |title: &str, mate: &str, standing| MissionFacts {
            mate: Some(MissionMate::new(mate, before(9000))),
            ..MissionFacts::new(MissionId::from_bytes([2; 16]), title, "g", standing)
        };
        let missions = [
            mission("Services", "s-1", MissionStanding::Planning),
            mission("Not measured", "s-2", MissionStanding::Planning),
            mission("Over", "s-3", MissionStanding::Closed),
        ];
        let health = ContextHealth::exact(172_000, 200_000).summary();
        let known = Known {
            context: ["s-1", "s-3"]
                .map(|id| (ThreadId::new(id), health.clone()))
                .into(),
            ..Known::default()
        };
        let text = report(board().with(&missions), &[], &known, NOW);
        let words = "context health (mission \"Services\"): 86% high (172k / 200k, exact)";
        assert!(text.contains(words), "{text}");
        assert_eq!(text.matches("context health (mission").count(), 1, "{text}");
    }

    #[test]
    fn it_lists_the_pull_request_events_it_is_given() {
        let mut log = EventLog::new(before(7200));
        let mut add = |ago, thread: &str, number, via, outcome| {
            let id = log.add(before(ago), ThreadId::new(thread), number, "merged", via);
            log.set(&[id], outcome);
        };
        add(600, "n-1", 7, Via::Card, Outcome::Delivered);
        add(300, "n-1", 8, Via::Watch, Outcome::Failed);
        add(60, "another-board", 9, Via::Card, Outcome::Queued);
        let roles = HashMap::from([(ThreadId::new("n-1"), "minion")]);
        let known = Known {
            pr_events: log.report(&roles, NOW, ITEMS),
            ..Known::default()
        };
        let text = written(&board(), &known);
        let first = "PR events sent (newest first):\n- #8 merged → minion · 5m ago";
        assert!(text.contains(first), "{text}");
        assert!(
            text.contains("· watch · failed\n- #7 merged → minion · 10m ago"),
            "{text}"
        );
        assert!(!text.contains("#9"), "{text}");

        let known = Known {
            pr_events: EventLog::new(before(7200)).report(&roles, NOW, ITEMS),
            ..Known::default()
        };
        let text = written(&board(), &known);
        assert!(
            text.contains("- none since Clawban started 2h ago"),
            "{text}"
        );
    }

    #[test]
    fn the_log_keeps_the_newest_events() {
        let mut log = EventLog::new(NOW);
        for number in 0..500 {
            log.add(NOW, ThreadId::new("t"), number, "merged", Via::Card);
        }
        let kept: Vec<_> = log.events().map(|event| event.number).collect();
        assert!(kept.len() < 500);
        let first = 500 - kept.len() as u64;
        assert_eq!(kept, (first..500).collect::<Vec<_>>());
    }

    #[test]
    fn a_long_text_is_one_short_line() {
        assert_eq!(clip("a\nb", 10), "a ⏎ b");
        assert_eq!(clip(&"x".repeat(30), 5), "xxxxx…");
    }

    #[test]
    fn it_lists_what_is_owed_and_what_was_given_up_on() {
        let mut board = board();
        let mut asked = item(InboxKind::Decision, "Which DB?", 1300);
        asked.digested_at = Some(before(1200));
        board.inbox = vec![asked];
        let letter = |thread: &str, events, error: &str, failed| DeadLetter {
            id: BatchId::from_bytes([1; 16]),
            thread_id: ThreadId::new(thread),
            events,
            attempts: 5,
            last_error: Some(error.to_owned()),
            first_failed_at: Some(before(failed)),
        };
        let known = Known {
            dead_letters: vec![
                letter("n-1", 2, "connection refused", 300),
                letter("another-board", 1, "x", 0),
            ],
            ..Known::default()
        };
        let text = written(&board, &known);
        for words in [
            "obligations (2 open, 1 dead-lettered batch, 2 undelivered events):",
            "- 2 events never reached the minion · Failed 5 sends: connection refused · since 5m ago",
            "- Decision awaits captain triage: Which DB? · Sent to the captain 20m ago, not triaged",
            "dead letter → minion (n-1): 2 lines · 5 attempts · first failed 5m ago",
        ] {
            assert!(text.contains(words), "{words} isn't in {text}");
        }
        assert!(!text.contains("another-board"), "{text}");
    }

    #[test]
    fn it_says_when_nothing_is_owed() {
        let text = written(&board(), &Known::default());
        let words = "obligations (0 open, 0 dead-lettered batches, 0 undelivered events):\n- none";
        assert!(text.contains(words), "{text}");
    }
}
