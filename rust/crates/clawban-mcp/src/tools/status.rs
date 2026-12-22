//! What happens on a board, in words for its captain.

use std::collections::{BTreeMap, HashSet};

use clawban_domain::board::Board;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::chat::fence::Fence;
use clawban_domain::chat::text::one_line;
use clawban_domain::coordinator::report::reminder;
use clawban_domain::coordinator::standing_instructions;
use clawban_domain::ids::CardId;
use clawban_domain::pr::{PrState, PullRequestRef};
use clawban_domain::subtask::{Relations, Rollup};
use clawban_domain::time::Timestamp;
use clawban_engine::for_mcp::Day;
use clawban_engine::query::Seen;
use serde::Deserialize;

use super::show::column_name;
use super::{Answer, Ask, Tool, ToolError};
use crate::auth;

/// How many of the message board's last messages it tells.
const MESSAGES: usize = 10;

pub(super) struct BoardStatus;

#[derive(Deserialize)]
pub(super) struct StatusArgs {
    board: Option<String>,
}

/// The cards, by what is going on with them. A card can be in several.
#[derive(Default)]
struct Sorted<'a> {
    running: Vec<&'a Card>,
    waiting: Vec<&'a Card>,
    your_turn: Vec<&'a Card>,
    with_captain: Vec<&'a Card>,
    failed: Vec<(&'a Card, &'a CardAgent)>,
    open: Vec<(&'a Card, &'a PullRequestRef)>,
    merged: Vec<(&'a Card, &'a PullRequestRef)>,
    blocked: Vec<&'a Card>,
    overdue: Vec<(&'a Card, Day)>,
    parents: Vec<(&'a Card, Rollup)>,
    hands_off: Vec<&'a Card>,
}

/// What a parent's column should be when it doesn't match its subtasks.
fn hint(rollup: Rollup, role: Option<ColumnRole>) -> &'static str {
    use ColumnRole::{Backlog, Todo, Triage};
    if rollup.is_complete() && !role.is_some_and(ColumnRole::is_closed) {
        return " — all subtasks are done: move it to Done";
    }
    let waits = matches!(role, Some(Triage | Backlog | Todo));
    if rollup.is_started() && !rollup.is_complete() && waits {
        return " — subtasks are underway: move it to In Progress";
    }
    ""
}

struct Report<'a> {
    board: &'a Board,
    relations: BTreeMap<CardId, Relations>,
    now: Timestamp,
    fence: Fence,
    lines: Vec<String>,
}

impl Report<'_> {
    fn label(&self, card: &Card) -> String {
        let parent = self.relations.get(&card.id).and_then(|r| r.parent.as_ref());
        let parent = parent.map(|p| format!(" (subtask of {})", p.label()));
        format!("{}{}", card.label(), parent.unwrap_or_default())
    }

    /// Its name, its column and how long ago its agent finished.
    fn finished(&self, card: &Card, note: &str) -> String {
        let at = card.agent.as_ref().and_then(|a| a.last_finished_at);
        let ago = at.map(|at| format!(", finished {} ago", self.now.since(at).compact()));
        format!(
            "{}{note}{} {}",
            self.placed(card),
            ago.unwrap_or_default(),
            DeepLink::Card(card.id)
        )
    }

    fn placed(&self, card: &Card) -> String {
        let column = column_name(card.column_id, self.board);
        format!("{} [{column}]", self.label(card))
    }

    fn section<T>(&mut self, title: &str, items: &[T], say: impl Fn(&Self, &T) -> String) {
        if items.is_empty() {
            return;
        }
        let said: Vec<_> = items
            .iter()
            .map(|i| format!("  - {}", say(self, i)))
            .collect();
        self.lines.push(format!("{title} ({}):", items.len()));
        self.lines.extend(said);
    }
}

fn sort<'a>(
    board: &'a Board,
    relations: &BTreeMap<CardId, Relations>,
    now: Timestamp,
    ask: &'a Ask<'_>,
) -> Sorted<'a> {
    let zone = &*ask.engine.ports().zone;
    let today = Day::of(now, zone);
    let missions = ask.view.facts(board, Seen::at(now));
    let on = board.with(&missions);
    let mut out = Sorted::default();
    for card in ask.view.cards_on(board.id) {
        if card.hands_off {
            out.hands_off.push(card);
            continue;
        }
        if let Some(agent) = &card.agent {
            if agent.awaits_user() {
                out.waiting.push(card);
            } else if agent.status.is_active() || agent.is_waiting_on_work() {
                // One that is held for its pull request or a background task is still on the job.
                out.running.push(card);
            }
            if agent.status.is_finished_badly() {
                out.failed.push((card, agent));
            }
            for pr in &agent.pull_requests {
                match pr.state {
                    Some(PrState::Open) => out.open.push((card, pr)),
                    Some(PrState::Merged) => out.merged.push((card, pr)),
                    _ => {}
                }
            }
        }
        if on.awaits_user(card, now) {
            out.your_turn.push(card);
        } else if on.is_with_coordinator(card, now) {
            out.with_captain.push(card);
        }
        if !board.is_closed_column(card.column_id) {
            if card
                .labels
                .iter()
                .any(|l| l.to_lowercase().contains("block"))
            {
                out.blocked.push(card);
            }
            if let Some(due) = card
                .due_date
                .map(|at| Day::of(at, zone))
                .filter(|d| *d < today)
            {
                out.overdue.push((card, due));
            }
        }
        if let Some(of) = relations.get(&card.id).filter(|r| !r.children.is_empty()) {
            out.parents.push((card, of.rollup));
        }
    }
    out
}

impl Tool for BoardStatus {
    type Args = StatusArgs;
    type Output = ();

    fn run(args: StatusArgs, ask: &Ask<'_>) -> Result<Answer<()>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let now = ask.engine.now();
        let shown = ask.view.board_columns(board.id, None);
        let relations = shown.map(|s| s.relations).unwrap_or_default();
        let sorted = sort(board, &relations, now, ask);
        let counts = board.columns.iter().filter(|c| !c.hidden).map(|column| {
            let count = ask.view.cards_in(column.id, None).len();
            format!("{}: {count}", column.name)
        });
        let counts = counts.collect::<Vec<_>>().join(" · ");
        let mut report = Report {
            board,
            relations,
            now,
            fence: Fence::random_from(auth::random()?),
            lines: vec![format!("Board \"{}\" — {counts}", board.name)],
        };
        report.agents(&sorted);
        report.work(&sorted);
        report.crew(ask);
        report.section(
            "Hands-off (the user handles these; do not act on them)",
            &sorted.hands_off,
            |r, c| format!("{} {}", r.placed(c), DeepLink::Card(c.id)),
        );
        let nobody_works = sorted.running.is_empty()
            && sorted.waiting.is_empty()
            && sorted.your_turn.is_empty()
            && sorted.with_captain.is_empty()
            && sorted.failed.is_empty();
        if nobody_works {
            report.lines.push("No agents running.".to_owned());
        }
        report.standing(ask);
        // Only when something is fenced, or it would explain tags that aren't there.
        if !Fence::found_in(&report.lines).is_empty() {
            report.lines.insert(0, report.fence.instruction());
        }
        Ok(Answer::Said(report.lines.join("\n")))
    }
}

impl Report<'_> {
    fn agents(&mut self, sorted: &Sorted<'_>) {
        self.section("Running agents", &sorted.running, |r, c| r.placed(c));
        self.section("Waiting on the user", &sorted.waiting, |r, c| {
            let link = c.agent.as_ref().and_then(|a| a.link.as_deref());
            format!("{} — {}", r.label(c), link.unwrap_or_default())
        });
        let in_inbox: HashSet<CardId> = self
            .board
            .open_inbox()
            .filter_map(|i| i.linked_card_id())
            .collect();
        self.section(
            "Your turn (the agent finished and handed the work back; it is idle until someone messages it)",
            &sorted.your_turn,
            |r, c| {
                let is_in = in_inbox.contains(&c.id);
                r.finished(c, if is_in { " (in the Inbox)" } else { " (not in the Inbox)" })
            },
        );
        self.section(
            "Finished and handed back, yours (captain/minion) before the user's: not shown to the user as their turn \
             until you raise it in the Inbox or the nudges run out. Read the agent, then send it on, settle it, move \
             it to Done, or raise what the user must decide",
            &sorted.with_captain,
            |r, c| r.finished(c, ""),
        );
        self.section(
            "Agents that stopped badly",
            &sorted.failed,
            |r, (c, agent)| {
                let why = agent.failure.as_ref();
                let why = why.map(|w| format!(" — {}", r.fence.inline(&one_line(w, 200))));
                let status = agent.status.as_str();
                format!("{}: {status}{}", r.label(c), why.unwrap_or_default())
            },
        );
    }

    fn work(&mut self, sorted: &Sorted<'_>) {
        self.section("Open PRs", &sorted.open, |r, (c, pr)| {
            format!("#{} {} ({})", pr.number, pr.url, r.label(c))
        });
        self.section("Merged PRs", &sorted.merged, |r, (c, pr)| {
            format!("#{} ({})", pr.number, r.label(c))
        });
        self.section("Blocked", &sorted.blocked, |r, c| r.label(c));
        self.section("Overdue", &sorted.overdue, |r, (c, day)| {
            format!("{} (due {day})", r.label(c))
        });
        self.section(
            "Subtasks (the work happens on the subtasks; the parent's column follows them)",
            &sorted.parents,
            |r, (card, rollup)| {
                let mut line = format!("{} — {}", r.placed(card), rollup.summary());
                if rollup.in_progress > 0 {
                    line += &format!(", {} in progress", rollup.in_progress);
                }
                if rollup.canceled > 0 {
                    line += &format!(", {} canceled", rollup.canceled);
                }
                let column = r.board.columns.iter().find(|c| c.id == card.column_id);
                line + hint(*rollup, column.map(|c| c.role))
            },
        );
    }

    fn crew(&mut self, ask: &Ask<'_>) {
        let inbox: Vec<_> = self.board.open_inbox().collect();
        self.section("Inbox (waiting on the user)", &inbox, |r, item| {
            let card = item.card_id.and_then(|id| ask.view.card(id));
            let card = card.map(|c| format!(" ({})", r.label(c)));
            let kind = item.kind.label().to_lowercase();
            let summary = r.fence.inline(&item.summary);
            let age = r.now.since(item.created_at).compact();
            format!(
                "{} [{kind}] {summary}{} — {age} old",
                item.id,
                card.unwrap_or_default()
            )
        });
        let missions = ask.view.missions_on(self.board.id).iter();
        let open: Vec<_> = missions.filter(|m| m.phase.is_open()).collect();
        self.section("Missions (open)", &open, |_, m| {
            format!(
                "\"{}\" {} — {}{}{}",
                m.title,
                DeepLink::Mission(m.id),
                m.shown_phase().label(),
                if m.is_waiting_on_user() {
                    ", waiting on the user"
                } else {
                    ""
                },
                if m.mate.is_some() {
                    ", has its own mate"
                } else {
                    ", no mate of its own (the board's captain runs it)"
                }
            )
        });
        let all = &self.board.crew_messages;
        let last = &all[all.len().saturating_sub(MESSAGES)..];
        self.section(
            "Message board (oldest first; mission mates and the board's captain)",
            last,
            |r, m| {
                let from = String::from(m.from.clone());
                let to = m.to.clone().map(|to| format!(" -> {}", String::from(to)));
                let text = r.fence.inline(&one_line(&m.text, 240));
                format!("{from}{}: {text}", to.unwrap_or_default())
            },
        );
    }

    /// What always holds on the board.
    fn standing(&mut self, ask: &Ask<'_>) {
        let board = self.board;
        let error = board
            .linear
            .as_ref()
            .and_then(|l| l.last_sync_error.as_ref());
        if let Some(error) = error {
            let error = self.fence.inline(error);
            self.lines.push(format!("Linear sync error: {error}"));
        }
        if !board.linked_canvases.is_empty() {
            let pages = board.linked_canvases.iter();
            let pages = pages.map(|c| format!("{} {}", c.title, c.url()));
            let pages = pages.collect::<Vec<_>>().join(", ");
            self.lines.push(format!(
                "Board canvas (the tracking page; keep it current): {pages}"
            ));
        }
        let settings = ask.engine.settings();
        let of_this_board = board.captain_instructions.as_deref();
        let text = standing_instructions(Some(&settings.captain.instructions), of_this_board);
        if let Some(text) = text {
            self.lines.push(format!(
                "The user's standing instructions (follow them):\n{text}"
            ));
        }
        if let Some(captain) = &board.captain {
            let thread = &captain.thread.thread_id;
            self.lines.push(format!("Captain thread: {thread}"));
        }
        if let Some(minion) = &board.minion {
            let thread = &minion.thread.thread_id;
            self.lines.push(format!("Minion thread: {thread}"));
        }
        self.lines
            .push(reminder(board, ask.thread).trim_end().to_owned());
        self.lines.push(DeepLink::Board(board.id).markdown());
    }
}
