//! The boards, missions and chats the app shows until it can reach a Mac.

use clawban_domain::agent_runtime::RuntimeKind::{self, Rex, T3};
use clawban_domain::card::Priority;
use clawban_domain::mission::phase::{MissionAutonomy, MissionPhase};

use super::model::{
    Attachment, Board, BoardSection, ChatMessage, Column, Decision, Mission, PullRequest, Question,
    WorkItem,
};
use crate::theme::{PALETTE, SKY};

pub const FIRST_BOARD: &str = "clawban";

/// What an agent on a card answers, in turn.
pub const CARD_REPLIES: [&str; 3] = [
    "Got it. I'll pick that up now.",
    "On it. I'll post here when the change is pushed.",
    "Makes sense. Updating the PR.",
];

/// What the captain answers, in turn.
pub const REPLIES: [&str; 3] = [
    "On it. I'll update the canvas with that in a minute.",
    "Good question. I'll check the card and get back to you here.",
    "Noted. I've added that to the explainer.",
];

pub const CANVAS_TITLE: &str = "How a card gets shipped";
pub const CANVAS_SUBTITLE: &str = "Built by the captain · explains CLW-212";
pub const CANVAS_FOLLOW_UP: &str = "Explain the review step in more detail";
pub const CANVAS_HTML: &str = include_str!("canvas.html");

fn item(
    id: &str,
    title: &str,
    column: Column,
    summary: &str,
    runtime: RuntimeKind,
    latest: Option<&str>,
) -> WorkItem {
    WorkItem {
        id: id.into(),
        title: title.into(),
        column,
        summary: summary.into(),
        runtime,
        priority: Priority::None,
        pr: None,
        question: None,
        latest: latest.map(Into::into),
    }
}

const fn pr(number: u32, additions: u32, deletions: u32) -> Option<PullRequest> {
    Some(PullRequest {
        number,
        additions,
        deletions,
        checks_pass: true,
    })
}

fn question(prompt: &str, options: [&str; 2]) -> Option<Question> {
    Some(Question {
        prompt: prompt.into(),
        options: options.map(Into::into).to_vec(),
    })
}

fn clawban() -> Vec<WorkItem> {
    vec![
        WorkItem {
            priority: Priority::High,
            pr: pr(170, 214, 38),
            question: question(
                "Should the review step block merging, or only warn?",
                [
                    "Block the merge until it's reviewed",
                    "Only warn, and let me merge anyway",
                ],
            ),
            ..item(
                "CLW-212",
                "Add review step to the ship flow",
                Column::NeedsYou,
                "Should the review step block merging, or only warn?",
                T3,
                Some(
                    "I added the review step after the PR opens. Before I wire the merge gate I need to know which behaviour you want.",
                ),
            )
        },
        WorkItem {
            pr: pr(168, 42, 11),
            ..item(
                "CLW-208",
                "Canvas links open in the wrong board",
                Column::Review,
                "PR is ready: fixes the board lookup when a canvas is linked twice.",
                Rex,
                Some(
                    "PR is up. The lookup now prefers the board the canvas was opened from. Added a test for the double link.",
                ),
            )
        },
        WorkItem {
            pr: pr(172, 64, 9),
            ..item(
                "CLW-215",
                "Move cards to Review when a PR opens",
                Column::Review,
                "PR is ready: cards move to Review as soon as their PR opens.",
                T3,
                Some(
                    "PR is up. Cards now move to Review when the agent opens a PR, and back to In Progress if it's closed.",
                ),
            )
        },
        item(
            "CLW-219",
            "Sparkle feed for the beta track",
            Column::Working,
            "Writing the appcast generator.",
            Rex,
            Some("Writing the appcast generator. Next I'll point the beta feed at it."),
        ),
        item(
            "CLW-221",
            "Show who reviewed on the card",
            Column::Backlog,
            "Not started.",
            T3,
            None,
        ),
        item(
            "CLW-224",
            "Beta updates switch in Settings",
            Column::Backlog,
            "Not started.",
            Rex,
            None,
        ),
        WorkItem {
            pr: pr(161, 88, 12),
            ..item(
                "CLW-201",
                "Add a Review column to boards",
                Column::Done,
                "Merged.",
                T3,
                Some("Merged. Boards now have a Review column between In Progress and Done."),
            )
        },
    ]
}

fn rex() -> Vec<WorkItem> {
    vec![
        item(
            "REX-31",
            "Stream tool output to the card",
            Column::Working,
            "Wiring the event bus.",
            Rex,
            Some("Wiring the event bus."),
        ),
        item(
            "REX-34",
            "Sandbox the shell tool",
            Column::Working,
            "Running the escape tests.",
            Rex,
            Some("Running the escape tests."),
        ),
        item(
            "REX-29",
            "Retry failed tool calls",
            Column::Done,
            "Merged.",
            Rex,
            None,
        ),
    ]
}

fn vitalize() -> Vec<WorkItem> {
    let options = ["Rotate now", "After the deploy window"];
    vec![WorkItem {
        question: question("Rotate now, or after tonight's deploy window?", options),
        ..item(
            "OPS-77",
            "Rotate the staging credentials",
            Column::NeedsYou,
            "Rotate now, or after tonight's deploy window?",
            T3,
            Some("New credentials are staged. Rotating now would restart the staging API."),
        )
    }]
}

fn studio() -> Vec<WorkItem> {
    vec![item(
        "STU-12",
        "Nightly digest workflow",
        Column::Working,
        "Drafting the digest template.",
        T3,
        Some("Drafting the digest template."),
    )]
}

pub fn boards() -> Vec<Board> {
    use BoardSection::{Personal, Pinned, Work};
    let board = |id: &str, name: &str, color, section, items| Board {
        id: id.into(),
        name: name.into(),
        color,
        section,
        items,
    };
    vec![
        board(FIRST_BOARD, "Clawban", PALETTE.accent, Pinned, clawban()),
        board("rex", "Rex Runtime", PALETTE.purple, Pinned, rex()),
        board("vitalize", "Vitalize Ops", PALETTE.green, Work, vitalize()),
        board("studio", "Studio Workflows", SKY, Work, studio()),
        board("personal", "Personal", PALETTE.amber, Personal, Vec::new()),
        board("home", "House Projects", PALETTE.red, Personal, Vec::new()),
    ]
}

fn decision(id: &str, text: &str, by_owner: bool) -> Decision {
    Decision {
        id: id.into(),
        text: text.into(),
        by_owner,
    }
}

pub fn missions() -> Vec<Mission> {
    let cards = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    vec![
        Mission {
            id: "review-gate".into(),
            board: FIRST_BOARD.into(),
            title: "Review before merge".into(),
            goal: "Every PR gets a human review step before it can merge.".into(),
            phase: MissionPhase::Build,
            cards: cards(&["CLW-201", "CLW-212", "CLW-215", "CLW-221"]),
            decisions: vec![
                decision("D1", "Review happens after checks pass, not before.", true),
                decision("D2", "A review nobody picks up nags after 2 days.", false),
            ],
            question: None,
            autonomy: MissionAutonomy::PauseEachStage,
            status: "Stage 2 of 4. The agent on CLW-212 needs one answer from you; CLW-215 is ready to review.".into(),
        },
        Mission {
            id: "beta-track".into(),
            board: FIRST_BOARD.into(),
            title: "Beta update track".into(),
            goal: "Beta testers get every build; everyone else only gets releases.".into(),
            phase: MissionPhase::Build,
            cards: cards(&["CLW-219", "CLW-224"]),
            decisions: vec![decision(
                "D1",
                "Beta is opt-in from Settings, off by default.",
                true,
            )],
            question: None,
            autonomy: MissionAutonomy::RunToEnd,
            status: "Stage 1 of 2. Writing the appcast generator; nothing needs you.".into(),
        },
        Mission {
            id: "canvas-everywhere".into(),
            board: FIRST_BOARD.into(),
            title: "Canvases on the phone".into(),
            goal: "Read and share any board or mission canvas from the iPhone app.".into(),
            phase: MissionPhase::Planning,
            cards: Vec::new(),
            decisions: Vec::new(),
            question: question(
                "When you open a canvas on the phone, should it take the whole screen or open as a sheet you can swipe away?",
                ["Whole screen", "A sheet I can swipe away"],
            ),
            autonomy: MissionAutonomy::PauseEachStage,
            status: "Planning. One decision from you, then I'll write the stages.".into(),
        },
        Mission {
            id: "live-output".into(),
            board: "rex".into(),
            title: "Live tool output".into(),
            goal: "Stream every tool call's output to its card as it happens.".into(),
            phase: MissionPhase::Build,
            cards: cards(&["REX-29", "REX-31", "REX-34"]),
            decisions: vec![decision("D1", "Keep the last 500 lines per card.", false)],
            question: None,
            autonomy: MissionAutonomy::RunToEnd,
            status: "Stage 2 of 3. Two agents working; nothing needs you.".into(),
        },
    ]
}

/// The captain's chat on the first board.
pub fn opening() -> Vec<ChatMessage> {
    let mission = |id: &str| Attachment::Mission(id.into());
    let card = |id: &str| Attachment::Card(id.into());
    vec![
        ChatMessage::user("Where are we?"),
        ChatMessage::agent(
            "Three missions on this board. Beta update track is running on its own; the other two need you.",
        )
        .with(vec![
            mission("review-gate"),
            mission("beta-track"),
            mission("canvas-everywhere"),
        ]),
        ChatMessage::agent("First, the agent on CLW-212 is stuck until you pick one:")
            .with(vec![card("CLW-212")]),
        ChatMessage::agent(
            "And before I write the stages for Canvases on the phone, one decision:",
        )
        .with(vec![Attachment::Decision("canvas-everywhere".into())]),
        ChatMessage::agent(
            "Two PRs are ready for you. Both have green checks; say \"approve both\" and I'll merge them.",
        )
        .with(vec![card("CLW-215"), card("CLW-208")]),
    ]
}
