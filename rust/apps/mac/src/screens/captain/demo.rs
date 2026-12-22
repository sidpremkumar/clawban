//! The demo's staged chats: made of what a real one is made of, so the chat can be worked on without T3 Code.

use clawban_domain::board::link::DeepLink;
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, RequestKind};
use clawban_domain::chat::transcript::{Item, ItemKind, ItemStatus, Page, Tool, ToolKind};
use clawban_domain::ids::{BoardId, CanvasId, ThreadId, TranscriptItemId};
use clawban_domain::mission::Mission;
use clawban_engine::query::View;
use clawban_integrations::t3::command::RequestId;
use clawban_integrations::t3::db::queue::Queue;
use clawban_integrations::t3::db::threads::ThreadModelState;
use clawban_integrations::t3::models::{ModelSelection, OptionValue};
use clawban_integrations::t3::requests::{
    Approval, ApprovalOption, Form, PendingRequest, Question, QuestionOption, Questions,
    SecretPrompt,
};
use clawban_integrations::t3::transcript::RunState;

use super::source::{Batch, Facts, Lines, Read};
use super::thread::{Ask, Line};
use crate::screens::pr_review;

/// A pull request the captain writes about.
pub const PULL: &str = "https://github.com/demo/trailhead/pull/31";

/// A chat being written down.
#[derive(Default)]
struct Script {
    lines: Vec<Line>,
}

impl Script {
    fn add(&mut self, kind: ItemKind, status: ItemStatus) -> &mut Line {
        let at = self.lines.len();
        self.lines.push(Line {
            ordinal: i64::try_from(at).unwrap_or_default(),
            item: Item {
                id: TranscriptItemId::new(format!("demo-{at}")),
                status,
                streaming: false,
                kind,
            },
            ask: None,
        });
        &mut self.lines[at]
    }

    fn say(&mut self, is_user: bool, from_agent: bool, text: &str) {
        let kind = ItemKind::Message {
            is_user,
            text: text.to_owned(),
            images: Vec::new(),
            from_agent,
        };
        self.add(kind, ItemStatus::Completed);
    }

    fn user(&mut self, text: &str) {
        self.say(true, false, text);
    }

    /// From Clawban or a coordinator, not typed by the user.
    fn note(&mut self, text: &str) {
        self.say(true, true, text);
    }

    fn agent(&mut self, text: &str) {
        self.say(false, false, text);
    }

    fn think(&mut self, text: &str) {
        self.add(ItemKind::Reasoning(text.to_owned()), ItemStatus::Completed);
    }

    fn tool(&mut self, kind: ToolKind, summary: &str, detail: (&str, &str), status: ItemStatus) {
        let tool = Tool {
            kind,
            summary: summary.to_owned(),
            input: Some(detail.0.to_owned()),
            output: Some(detail.1.to_owned()),
            page: None,
        };
        self.add(ItemKind::Tool(tool), status);
    }

    fn read(self, facts: Facts) -> Read {
        let facts = Facts {
            model: Some(model()),
            ..facts
        };
        Read::Changed(Box::new(Batch {
            lines: Lines::All(self.lines),
            facts,
        }))
    }
}

/// The page of [`drawn`] that isn't a canvas.
pub const DRAWN: &str = "demo-page";

/// A chat in which the captain drew `canvas`, and a page in the chat itself.
pub fn drawn(canvas: &CanvasId) -> Read {
    let done = ItemStatus::Completed;
    let mut chat = Script::default();
    chat.user("How does an export run now? Draw it, please.");
    let asked = ("{\"title\":\"Trail export plan\"}", "Published version 2");
    chat.tool(ToolKind::Mcp, "Called clawban_canvas_publish", asked, done);
    let published = chat.lines[1].item.id.clone();
    chat.agent("The plan is up to date. Here are the two file formats side by side:");
    let asked = ("{\"title\":\"GPX and FIT\"}", "Rendered");
    chat.tool(ToolKind::Mcp, "Called html_render", asked, done);
    if let ItemKind::Tool(tool) = &mut chat.lines[3].item.kind {
        tool.page = Some(Page {
            attachment_id: DRAWN.to_owned(),
            title: "GPX and FIT".to_owned(),
            height: 180,
        });
    }
    chat.agent("GPX first: every app reads it.");
    chat.read(Facts {
        canvases: [(published, canvas.clone())].into(),
        ..Facts::default()
    })
}

/// What the demo has in this thread.
pub fn read(view: &View, thread: &ThreadId) -> Read {
    asking(view, thread, RequestKind::Approval)
}

/// The same, where an agent that waits does so with a request of `kind`.
pub fn asking(view: &View, thread: &ThreadId, kind: RequestKind) -> Read {
    if is_review(view, thread) {
        return review();
    }
    let boards = view.boards();
    let board = boards.iter().find(|board| {
        let captain = board.captain.as_ref();
        captain.is_some_and(|captain| captain.thread.thread_id == *thread)
    });
    if let Some(board) = board {
        return captain(board.id);
    }
    let missions = boards.iter().flat_map(|board| view.missions_on(board.id));
    let mate = missions.filter_map(|mission| Some((mission, mission.mate.as_ref()?)));
    if let Some((mission, _)) = mate
        .into_iter()
        .find(|(_, mate)| mate.thread.thread_id == *thread)
    {
        return mission_mate(mission);
    }
    let card = view.card_with_thread(thread);
    card.map_or(Read::Missing, |card| agent(card, kind))
}

fn captain(board: BoardId) -> Read {
    let inbox = DeepLink::Inbox(board);
    let open = format!("[Open in Clawban]({inbox})");
    let mut chat = Script::default();
    let done = ItemStatus::Completed;
    chat.user("What's left before we can ship trail search?");
    chat.think("Check the board and the open PRs for the search card.");
    let status = ("{\"board\":\"Trailhead\"}", "12 cards, 2 in progress");
    chat.tool(ToolKind::Mcp, "Called clawban_board_status", status, done);
    let agent = ("{\"card\":\"TRL-15\"}", "All checks pass on #36.");
    chat.tool(ToolKind::Mcp, "Called clawban_read_agent", agent, done);
    let checks = ("gh pr checks 34", "ios-tests  fail  4m12s");
    chat.tool(
        ToolKind::Command,
        "Ran `gh pr checks 34`",
        checks,
        ItemStatus::Failed,
    );
    chat.agent(
        "Two things, both on TRL-15:\n\n\
         - **PR #36** (saved queries) is green and waiting on your review.\n\
         - demo/trailhead#34 fails `ios-tests`. The agent is on it.\n\n\
         TRL-42 can wait: it only changes the empty state, and it isn't on this board yet.",
    );
    chat.note(
        "[Clawban] Inbox triage: 1 new item from the minion.\n\
         - ib-66382a [Decision] TRL-42 draft fix #41: mark it ready?",
    );
    chat.think("The fix posts to Linear, so it's the user's call.");
    let asked = ("{\"board\":\"Trailhead\"}", "ib-66382a [Decision] TRL-42");
    chat.tool(ToolKind::Mcp, "Called clawban_inbox", asked, done);
    chat.agent(&format!(
        "I left TRL-42 open for you because it posts to Linear. It's a real bug: with the Day/Night setting on, the \
         filter (`TrailFilterShift.tsx`) still shows the old tabs. The fix is small: use `useTimeFilterSetup` the same way \
         the planner does. Answer in the [inbox]({inbox}).\n\n\
         | PR | Checks | What it needs |\n|---|---|---|\n\
         | #36 | passing | your review |\n| #34 | `ios-tests` fails | nothing from you |\n\n{open}"
    ));
    chat.note(
        "[Clawban] Inbox triage: 1 new item from the minion.\n\
         - ib-71b03c [Decision] TRL-4 #31: ready for review?",
    );
    let asked = ("{\"board\":\"Trailhead\"}", "ib-71b03c [Decision] TRL-4");
    chat.tool(ToolKind::Mcp, "Called clawban_inbox", asked, done);
    chat.think("It touched AGENTS.md, which is outside the brief.");
    chat.agent(&format!(
        "I left the TRL-4 fix (PR #31) for you: mark it ready, or keep it a draft while you review? One thing to check: the \
         agent went past the brief and added a rule to the root AGENTS.md. Details are in \
         https://linear.app/demo/issue/TRL-4/trail-page-with-an-elevation-chart and \
         {PULL}.\n\n{open}"
    ));
    chat.read(Facts {
        run: RunState::Done,
        ..Facts::default()
    })
}

/// The mate of a mission that is being built.
fn mission_mate(mission: &Mission) -> Read {
    let mut chat = Script::default();
    let title = &mission.title;
    chat.note(&format!(
        "[Clawban] The user approved the plan of \"{title}\". Start its first wave."
    ));
    let done = ItemStatus::Completed;
    let started = ("{\"card\":\"S1\"}", "The agent is at work.");
    chat.tool(ToolKind::Mcp, "Called clawban_start_agent", started, done);
    let first = mission.stages.first().map_or("", |stage| &stage.title);
    chat.agent(&format!(
        "**S1, {first},** is up for review as #61 and its proof is recorded. S2 and S3 build on it: press Continue and I \
         start both once it is merged."
    ));
    chat.read(Facts {
        run: RunState::Done,
        ..Facts::default()
    })
}

/// A card's agent, ending on what the card shows: at work, done, failed, or waiting on the user.
fn agent(card: &Card, asks: RequestKind) -> Read {
    let Some(agent) = &card.agent else {
        return Read::Missing;
    };
    let mut chat = Script::default();
    let ok = |summary| (summary, "ok");
    let done = ItemStatus::Completed;
    chat.note(&format!("{}\n\n{}", card.label(), card.notes));
    chat.think("Find where trips are stored first.");
    let search = "Searched `TripStore`";
    chat.tool(ToolKind::Search, search, ok(search), done);
    let edit = "Edited `TripStore.swift`";
    chat.tool(ToolKind::Edit, edit, ok(edit), done);
    let test = "Ran `swift test`";
    chat.tool(ToolKind::Command, test, ok(test), done);
    chat.agent("The store side is in and its tests pass. Next is the screen.");
    let mut facts = Facts::default();
    if agent.needs_input() {
        let request = request(asks);
        let line = chat.add(
            ItemKind::Request(request.title.clone()),
            ItemStatus::Waiting,
        );
        line.item.id = request.id.clone();
        line.ask = Some(Ask {
            kind: request.kind,
            form: Some(1),
        });
        facts.run = RunState::WaitingForInput;
        facts.request = Some(request);
    } else if agent.status == AgentStatus::Running {
        let build = "Ran `xcodebuild -scheme Trailhead build`";
        chat.tool(ToolKind::Command, build, ok(build), ItemStatus::Running);
        facts.run = RunState::Running;
    } else if agent.status == AgentStatus::Failed {
        let text = agent.failure.as_deref().unwrap_or("The run failed.");
        let notice = ItemKind::Notice {
            text: text.to_owned(),
            is_error: true,
        };
        chat.add(notice, done);
        facts.run = RunState::Failed(Some(text.to_owned()));
    } else {
        let numbers = agent
            .pull_requests
            .iter()
            .map(|pr| format!("#{}", pr.number));
        let numbers: Vec<_> = numbers.collect();
        let up = if numbers.is_empty() {
            String::new()
        } else {
            format!(" PR {} is up for review.", numbers.join(", "))
        };
        chat.agent(&format!("Done.{up}"));
        facts.run = RunState::Done;
    }
    facts.queue = Queue::default();
    chat.read(facts)
}

/// A staged request of each kind.
pub fn request(kind: RequestKind) -> PendingRequest {
    let text = str::to_owned;
    let (id, title, form) = match kind {
        RequestKind::Approval => {
            let option = |decision, label| ApprovalOption {
                decision: text(decision),
                label: text(label),
                warning: None,
            };
            let approval = Approval {
                request: RequestId::new("demo-approval"),
                about: text("command"),
                prompt: text("rm -rf build/TestDD && xcodebuild test -scheme Trailhead"),
                reason: Some(text(
                    "Claude Code can't be sure it read this command the way the shell will.",
                )),
                options: vec![option("accept", "Approve"), option("decline", "Decline")],
            };
            let title = format!("Approve: {}", approval.prompt);
            ("demo-approval", title, Form::Approval(approval))
        }
        RequestKind::Question | RequestKind::Link => {
            let option = |label, detail| QuestionOption {
                label: text(label),
                detail: Some(text(detail)),
            };
            let question = Question {
                id: text("q1"),
                text: text("Should deleting a trip ask first, or offer Undo?"),
                options: vec![
                    option("Ask first", "A confirmation dialog"),
                    option("Offer Undo", "A toast with Undo for 10 s"),
                ],
                multi_select: false,
            };
            let title = question.text.clone();
            let questions = Questions {
                request: RequestId::new("demo-question"),
                questions: vec![question],
            };
            ("demo-question", title, Form::Questions(questions))
        }
        RequestKind::Secret => {
            let secret = SecretPrompt {
                label: text("MAPBOX_TOKEN (read-only)"),
                reason: text("The elevation chart reads Mapbox's terrain API."),
                placeholder: Some(text("pk.…")),
                url: url::Url::parse("https://account.mapbox.com/access-tokens/").ok(),
            };
            ("demo-secret", secret.label.clone(), Form::Secret(secret))
        }
    };
    PendingRequest {
        id: TranscriptItemId::new(id),
        kind,
        title,
        form,
    }
}

/// What every staged thread runs with.
pub fn model() -> ThreadModelState {
    let mut selection = ModelSelection {
        model: ThreadModel {
            provider: "claudeAgent".to_owned(),
            model: "claude-opus-5-5".to_owned(),
        },
        options: Vec::new(),
    };
    selection.set_option("effort", OptionValue::Choice("high".to_owned()));
    ThreadModelState {
        selection,
        reported: None,
    }
}

/// A chat in which the agent said only this.
#[cfg(test)]
pub fn said(text: &str) -> Read {
    let mut chat = Script::default();
    chat.agent(text);
    chat.read(Facts::default())
}

/// A chat as long as they get, for measuring.
#[cfg(test)]
pub fn long(items: usize) -> Read {
    let mut chat = Script::default();
    for at in 0..items {
        match at % 4 {
            0 => chat.user(&format!("Question {at}: what about `TripStore`?")),
            1 => {
                let run = "Ran `swift test`";
                chat.tool(ToolKind::Command, run, (run, "ok"), ItemStatus::Completed);
            }
            2 => chat.agent(&format!(
                "Answer {at}:\n\n- **PR #{at}** is green\n- see `TrailFilter.tsx`\n\n| PR | Checks |\n|---|---|\n| #{at} | passing |"
            )),
            _ => chat.think("Hm."),
        }
    }
    chat.read(Facts {
        run: RunState::Done,
        ..Facts::default()
    })
}

/// Whether a review board has this thread, for a pull request or with a buddy.
fn is_review(view: &View, thread: &ThreadId) -> bool {
    let boards = view.boards();
    let mut reviews = boards.iter().filter_map(|board| board.review.as_ref());
    reviews.any(|review| {
        let buddies = review.buddies.iter().map(|buddy| &buddy.thread);
        let mut threads = review.threads.values().chain(buddies);
        threads.any(|own| own.thread_id == *thread)
    })
}

/// What PR Review's demo has to say about its pull request.
fn review() -> Read {
    let mut chat = Script::default();
    for message in pr_review::demo::chat() {
        chat.say(!message.by_agent, false, &message.text);
    }
    chat.read(Facts {
        run: RunState::Done,
        ..Facts::default()
    })
}
