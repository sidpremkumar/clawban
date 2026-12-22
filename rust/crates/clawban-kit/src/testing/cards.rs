//! A card of every kind, for tests and for the gallery. Made up, all of it.

use crate::board::{
    AgentActions, AgentApp, Assignee, CardAction, CardFace, CardMeta, CardPr, CardStatus, Due,
    Issue, ParentLink, PrState, Priority, StuckLoop, Subtasks,
};

fn pr(number: u32, state: PrState) -> CardPr {
    CardPr {
        number,
        state,
        ..CardPr::default()
    }
}

fn issue(id: &str) -> Option<Issue> {
    Some(Issue {
        id: id.into(),
        assignee: Some(Assignee {
            name: "Ada King".into(),
            is_you: true,
        }),
    })
}

fn agent(prs: Vec<CardPr>, answer: bool) -> CardAction {
    CardAction::Agent(AgentActions {
        app: AgentApp::T3,
        answer: answer.then(|| "Approve or decline what the agent wants to run".into()),
        prs,
        chat: true,
    })
}

/// Every kind of card, by name.
pub fn cards() -> Vec<(&'static str, CardFace)> {
    let long = "Import a project and match its workflow states to columns, keeping the order people gave them, and \
                say which ones had no match and where their cards went";
    let mut backlog = CardFace::new("Add retry backoff to sync");
    backlog.meta = CardMeta {
        issue: issue("ENG-418"),
        priority: Priority::Medium,
        due: Some(Due {
            text: "Today".into(),
            late: false,
        }),
        labels: vec!["backend".into()],
        ..CardMeta::default()
    };
    backlog.action = CardAction::Start { app: AgentApp::T3 };

    let mut review = CardFace::new("Fix OAuth refresh race on background token renewal");
    review.meta = CardMeta {
        issue: issue("ENG-412"),
        priority: Priority::High,
        labels: vec!["auth".into()],
        linear_column: Some("Todo".into()),
        ..CardMeta::default()
    };
    review.status = Some(CardStatus::Quiet("Agent finished 2 hours ago".into()));
    review.action = agent(vec![pr(31, PrState::Open)], false);

    let mut waiting = CardFace::new("Run database migration for sessions");
    waiting.status = Some(CardStatus::NeedsYou {
        headline: "Needs your approval".into(),
        detail: Some("Run prisma migrate deploy against the staging database, then check that every session is still there".into()),
        failed: false,
        help: "".into(),
    });
    waiting.action = agent(vec![pr(32, PrState::Open)], true);

    let mut working = CardFace::new(long);
    working.status = Some(CardStatus::Working {
        text: "Agent working".into(),
        elapsed: "12m".into(),
        help: "".into(),
    });
    working.action = agent(Vec::new(), false);
    working.subtasks = Some(Subtasks {
        total: 3,
        done: 1,
        started: 1,
        canceled: 0,
    });

    let mut stuck = CardFace::new("Speed up the board switch");
    stuck.parent = Some(ParentLink {
        id: Some("PLA-1591".into()),
        title: None,
        on_board: true,
    });
    stuck.stuck = Some(StuckLoop {
        label: "CI failed 3 times".into(),
        paused: true,
        summary: Some("The snapshot test differs on the build Mac and passes here".into()),
        help: "".into(),
    });
    stuck.status = Some(CardStatus::NeedsYou {
        headline: "CI failed 3 times".into(),
        detail: None,
        failed: true,
        help: "".into(),
    });
    stuck.action = agent(vec![pr(7, PrState::Open)], false);

    let mut done = CardFace::new("Monorepo sweep");
    done.done = true;
    done.meta.settled = true;
    done.action = agent((1..=500).map(|n| pr(n, PrState::Merged)).collect(), false);

    let mut starting = CardFace::new("Say why a merge is blocked");
    starting.status = Some(CardStatus::Starting("Starting agent in T3…".into()));

    let mut holding = CardFace::new("Close the card panel on Escape");
    holding.meta.hands_off = true;
    holding.status = Some(CardStatus::Holding {
        text: "Watching PR #25296".into(),
        help: "".into(),
    });
    holding.action = agent(vec![pr(25_296, PrState::Merged)], false);

    vec![
        ("plain", CardFace::new("Plain card")),
        ("long", CardFace::new(long)),
        ("backlog", backlog),
        ("review", review),
        ("waiting", waiting),
        ("working", working),
        ("stuck", stuck),
        ("done", done),
        ("starting", starting),
        ("holding", holding),
    ]
}
