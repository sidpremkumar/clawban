//! The demo's staged chats: made of what a real one is made of, so the chat can be worked on without T3 Code.

use clawban_domain::board::link::DeepLink;
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, RequestKind};
use clawban_domain::chat::transcript::{Item, ItemKind, ItemStatus, Tool, ToolKind};
use clawban_domain::ids::{BoardId, ProjectId, ThreadId, TranscriptItemId};
use clawban_engine::query::View;
use clawban_integrations::t3::command::RequestId;
use clawban_integrations::t3::db::queue::Queue;
use clawban_integrations::t3::db::threads::{ThreadModelState, ThreadRow};
use clawban_integrations::t3::models::{
    Choice, Model, ModelOption, ModelSelection, OptionKind, OptionValue, Provider,
};
use clawban_integrations::t3::requests::{
    Approval, ApprovalOption, Form, PendingRequest, Question, QuestionOption, Questions,
    SecretPrompt,
};
use clawban_integrations::t3::skills::{Skill, SkillKind, SkillSource};
use clawban_integrations::t3::transcript::RunState;

use super::source::{Batch, Facts, Lines, Read};
use super::thread::{Ask, Line};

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

/// What the demo has in this thread.
pub fn read(view: &View, thread: &ThreadId) -> Read {
    asking(view, thread, RequestKind::Approval)
}

/// The same, where an agent that waits does so with a request of `kind`.
pub fn asking(view: &View, thread: &ThreadId, kind: RequestKind) -> Read {
    let boards = view.boards();
    let board = boards.iter().find(|board| {
        let captain = board.captain.as_ref();
        captain.is_some_and(|captain| captain.thread.thread_id == *thread)
    });
    if let Some(board) = board {
        return captain(board.id);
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
         https://github.com/demo/trailhead/pull/31.\n\n{open}"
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

/// The models of the demo's T3.
pub fn providers() -> Vec<Provider> {
    let level = |id: &str, label: &str, is_default| Choice {
        id: id.to_owned(),
        label: label.to_owned(),
        description: None,
        is_default,
    };
    let model = |slug: &str, name: &str, levels| Model {
        slug: slug.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        hidden: false,
        options: vec![ModelOption {
            id: "effort".to_owned(),
            label: "Reasoning".to_owned(),
            role: None,
            kind: OptionKind::Select(levels),
            current: None,
            prompt_only: Vec::new(),
        }],
    };
    let opus = vec![
        level("low", "Low", false),
        level("medium", "Medium", true),
        level("high", "High", false),
        level("max", "Max", false),
    ];
    let sonnet = vec![
        level("low", "Low", false),
        level("medium", "Medium", false),
        level("high", "High", true),
    ];
    vec![Provider {
        id: "claudeAgent".to_owned(),
        name: "Claude".to_owned(),
        models: vec![
            model("claude-opus-5-5", "Claude Opus 5.5", opus),
            model("claude-sonnet-5-5", "Claude Sonnet 5.5", sonnet),
        ],
    }]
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

/// What a "/" offers.
pub fn skills() -> Vec<Skill> {
    let skill = |name: &str, description: &str, kind, source| Skill {
        name: name.to_owned(),
        description: description.to_owned(),
        kind,
        source,
    };
    vec![
        skill(
            "review",
            "Reviews the changes on this branch",
            SkillKind::Skill,
            SkillSource::User,
        ),
        skill(
            "release-notes",
            "Writes what changed since the last release",
            SkillKind::Skill,
            SkillSource::Project,
        ),
        skill(
            "compact",
            "Shortens the conversation so far",
            SkillKind::Command,
            SkillSource::User,
        ),
    ]
}

/// What "Use Another Thread…" lists.
pub fn threads() -> Vec<ThreadRow> {
    let thread = |id: &str, title: &str, status| ThreadRow {
        id: ThreadId::new(id),
        project: ProjectId::new("demo-project"),
        title: title.to_owned(),
        status,
        branch: None,
        settled: false,
        updated_at: None,
    };
    vec![
        thread(
            "demo-thread-plan",
            "Plan the trail map release",
            AgentStatus::Running,
        ),
        thread(
            "demo-thread-notes",
            "Notes on offline tiles",
            AgentStatus::Completed,
        ),
    ]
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
