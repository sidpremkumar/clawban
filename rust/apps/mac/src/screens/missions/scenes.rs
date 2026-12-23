//! The states of a mission worth a picture. Each is reached the way the user and the agents reach it, by the engine's
//! commands on the demo's boards.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::{CrewMember, CrewMessage, Minion, MissionMate};
use clawban_domain::ids::{BoardId, MessageId, MissionId};
use clawban_domain::mission::amendment::{AmendmentDraft, SupersessionDraft};
use clawban_domain::mission::build::NoteKind;
use clawban_domain::mission::checks::{CheckDraft, RunBy};
use clawban_domain::mission::dag;
use clawban_domain::mission::decisions::QuestionDraft;
use clawban_domain::mission::plan::{PlanDraft, StageDraft, stage_tag};
use clawban_domain::mission::proof::ProofDraft;
use clawban_domain::mission::step::MissionEvent;
use clawban_domain::pr::{PrDetails, PrState, PullRequestRef};
use clawban_domain::time::Span;
use clawban_engine::command::{
    By, CardCommand, Command, CoordinatorCommand, MissionCommand, MoveTo, Observed, PanelEdit,
    UiCommand,
};
use clawban_store::settings::ui_state::PanelTab;

use super::state::Ask;
use crate::screens::Scene;
use crate::screens::captain::subject;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const PLANNING: &str = "Offline mode";
pub const PROPOSED: &str = "Search overhaul";
pub const PLANNED: &str = "Trail sharing";

pub const ALL: &[Scene] = &[
    ("missions/board", |app| {
        open(app, None);
    }),
    ("missions/planning", |app| {
        open(app, Some(PLANNING));
    }),
    ("missions/details", |app| {
        if let Some((_, id)) = open(app, Some(PLANNING)) {
            app.missions_mut().details.insert(id);
        }
    }),
    ("missions/folded", |app| {
        if let Some((board, _)) = open(app, Some(PLANNED)) {
            panel(app, board, PanelEdit::FoldMission(true));
        }
    }),
    ("missions/approve", |app| {
        open(app, Some(PLANNED));
    }),
    ("missions/awaits-review", |app| {
        awaits_review(app);
    }),
    ("missions/build", |app| {
        building(app);
    }),
    ("missions/amendment", |app| {
        amended(app);
    }),
    ("missions/checks", |app| {
        checking(app);
    }),
    ("missions/cancel", |app| {
        if let Some((_, id)) = building(app) {
            app.ask_to_cancel(id);
        }
    }),
    ("missions/crew", |app| {
        posted(app);
    }),
    ("missions/crew-empty", |app| {
        if let Some((board, _)) = open(app, None) {
            panel(app, board, PanelEdit::ShowCrew(true));
        }
    }),
    ("missions/approve-anyway", |app| {
        if let Some((_, id)) = awaits_review(app) {
            app.missions_mut().ask = Some(Ask::ApproveAnyway(id));
        }
    }),
    ("missions/workbench", |app| {
        in_yard(app, |app| open(app, Some(PLANNING)));
    }),
    ("missions/workbench-queue", |app| {
        in_yard(app, queued);
    }),
    ("missions/workbench-approve", |app| {
        in_yard(app, |app| open(app, Some(PLANNED)));
    }),
    ("missions/workbench-build", |app| {
        in_yard(app, amended);
    }),
    ("missions/workbench-checks", |app| {
        in_yard(app, checking);
    }),
    ("missions/workbench-caught-up", |app| {
        in_yard(app, caught_up);
    }),
];

fn run(app: &AppState, command: impl Into<Command>) {
    if let Some(engine) = app.engine() {
        let done = engine.apply(command);
        debug_assert!(done.is_ok(), "{:?}", done.err());
    }
}

fn panel(app: &AppState, board: BoardId, edit: PanelEdit) {
    run(app, UiCommand::Panel { board, edit });
}

pub fn step(app: &AppState, (board, mission): (BoardId, MissionId), event: MissionEvent) {
    let known = app.seen_here();
    let seen = Observed {
        pulls: known.pulls.to_vec(),
        starting: Vec::new(),
        files: None,
        ..Observed::default()
    };
    let command = MissionCommand::Step {
        board,
        mission,
        event: Box::new(event),
        seen: Box::new(seen),
    };
    run(app, command);
}

/// The chat with the mission called `title` picked, or with the board's own tab.
pub fn open(app: &mut AppState, title: Option<&str>) -> Option<(BoardId, MissionId)> {
    let view = app.view()?;
    let boards = view.boards();
    let board = boards.iter().find(|board| board.captain.is_some())?;
    let missions = view.missions_on(board.id);
    let of = |title| missions.iter().find(|m| m.title == title).map(|m| m.id);
    let picked = of(title.unwrap_or(PROPOSED))?;
    let board = board.id;
    app.selected = Some(board);
    app.sheet = None;
    app.card = None;
    panel(app, board, PanelEdit::Select(title.map(|_| picked)));
    panel(app, board, PanelEdit::OpenOn(PanelTab::Chat));
    fill(app);
    Some((board, picked))
}

/// The same mission in the Shipping Yard's workbench.
pub fn in_yard(
    app: &mut AppState,
    scene: impl FnOnce(&mut AppState) -> Option<(BoardId, MissionId)>,
) -> Option<(BoardId, MissionId)> {
    let at = scene(app)?;
    app.show_route(Route::Board);
    app.selected = Some(at.0);
    panel(app, at.0, PanelEdit::ShippingYard(true));
    Some(at)
}

/// A mission that asks for three decisions at once.
pub fn queued(app: &mut AppState) -> Option<(BoardId, MissionId)> {
    let at = open(app, Some(PLANNING))?;
    let asked = [
        (
            "What happens to a map that is too old?",
            ["Refresh it on Wi-Fi (Recommended)", "Ask first"],
        ),
        (
            "Where are saved maps listed?",
            ["In the profile", "In a tab of their own"],
        ),
    ];
    for (question, options) in asked {
        let question = QuestionDraft {
            question: question.to_owned(),
            options: options.map(str::to_owned).to_vec(),
            ..QuestionDraft::default()
        };
        step(app, at, MissionEvent::DecisionAsked(question));
    }
    Some(at)
}

/// Everything asked is answered, and there is no plan yet.
pub fn caught_up(app: &mut AppState) -> Option<(BoardId, MissionId)> {
    let at = open(app, Some(PLANNING))?;
    let view = app.view()?;
    for asked in &view.mission(at.1)?.1.questions {
        let (question, answer) = (asked.id, asked.options.first()?.clone());
        step(app, at, MissionEvent::DecisionAnswered { question, answer });
    }
    Some(at)
}

/// Cancels every mission of the board, for a picture of what stands under them.
pub fn cancel_all(app: &AppState, board: BoardId) {
    let Some(view) = app.view() else { return };
    let open = view.missions_on(board).iter();
    for mission in open.filter(|mission| mission.phase.is_open()) {
        let event = MissionEvent::CancelConfirmed {
            delete_unstarted: false,
        };
        step(app, (board, mission.id), event);
    }
}

fn fill(app: &mut AppState) {
    if let Some(chat) = subject::on_show(app) {
        app.fill_demo_chat(chat.thread());
    }
}

/// The plan again, now that the board has a minion to review it.
fn awaits_review(app: &mut AppState) -> Option<(BoardId, MissionId)> {
    let at = open(app, Some(PLANNED))?;
    let minion = Box::new(Minion::new("demo-minion", app.now()));
    run(app, CoordinatorCommand::SetMinion(at.0, Some(minion)));
    let view = app.view()?;
    let (_, mission) = view.mission(at.1)?;
    let tags = |of: Vec<usize>| of.into_iter().map(stage_tag).collect();
    let stages = mission.stages.iter().enumerate();
    let stages = stages.map(|(at, stage)| StageDraft {
        title: stage.title.clone(),
        brief: stage.brief.clone(),
        deps: Some(tags(dag::direct_prerequisites(&mission.stages, at))),
        write_scopes: stage.write_scopes.clone(),
        size: stage.size.map(|size| size.as_str().to_owned()),
    });
    let plan = PlanDraft {
        summary: mission.plan.clone().unwrap_or_default(),
        stages: stages.collect(),
        ..PlanDraft::default()
    };
    step(app, at, MissionEvent::PlanSubmitted(plan));
    Some(at)
}

const PULL: &str = "https://github.com/trailhead/app/pull/61";
/// The commit its proof was seen on.
const PROVEN: &str = "4c1d9e2a7b";

/// A mission with a mate of its own: its first stage is up for review and proven, the next can go on.
pub fn building(app: &mut AppState) -> Option<(BoardId, MissionId)> {
    let at = open(app, Some(PLANNED))?;
    let mate = Box::new(MissionMate::new("demo-mission-mate", app.now()));
    run(
        app,
        CoordinatorCommand::SetMissionMate {
            board: at.0,
            mission: at.1,
            mate: Some(mate),
        },
    );
    step(app, at, MissionEvent::Approved { skip_review: true });
    deliver(app, at)?;
    fill(app);
    let proof = ProofDraft {
        stage: Some("S1".to_owned()),
        proof: "Made a share link for Eagle Peak, opened it in a private window and saw the trail.\n- [x] AC-1: the link \
                opens the trail without an account"
            .to_owned(),
        head_sha: Some(PROVEN.to_owned()),
        ..ProofDraft::default()
    };
    step(app, at, MissionEvent::ProofRecorded(proof));
    Some(at)
}

/// The message board of a mission being built, after its mate and the captain wrote to each other.
pub fn posted(app: &mut AppState) -> Option<(BoardId, MissionId)> {
    let at = building(app)?;
    post_crew(app, at.0, Some(at.1));
    panel(app, at.0, PanelEdit::ShowCrew(true));
    Some(at)
}

/// What a mission's mate, the captain and the user told each other.
pub fn post_crew(app: &AppState, board: BoardId, mission: Option<MissionId>) {
    let mate = CrewMember::MissionMate(PLANNED.to_owned());
    let said = [
        (
            mate.clone(),
            Some(CrewMember::Captain),
            mission,
            "S1 is up for review as #61. S2 can start once it merges.",
        ),
        (
            CrewMember::Captain,
            Some(mate.clone()),
            mission,
            "Thanks. Offline mode touches the same store, so tell me before S3 changes how links are saved.",
        ),
        (
            CrewMember::User,
            Some(mate),
            mission,
            "Please keep the public page free of the app's fonts.",
        ),
        (
            CrewMember::Captain,
            None,
            None,
            "CI is slow today: run the tests here before you push.",
        ),
    ];
    for ((from, to, mission_id, text), n) in said.into_iter().zip(1u8..) {
        let message = CrewMessage {
            id: MessageId::random_from([n; 16]),
            from,
            mission_id,
            to,
            text: text.to_owned(),
            created_at: app.now() - Span::minutes(i64::from(5 - n) * 9),
        };
        run(app, CoordinatorCommand::Post(board, Box::new(message)));
    }
}

/// The first stage's agent put its pull request up.
fn deliver(app: &mut AppState, at: (BoardId, MissionId)) -> Option<()> {
    let view = app.view()?;
    let card = view.mission(at.1)?.1.stages.first()?.card_id?;
    let mut agent = CardAgent::new("demo-stage", AgentStatus::Completed, app.now());
    agent.pull_requests = vec![PullRequestRef {
        number: 61,
        url: PULL.to_owned(),
        state: Some(PrState::Open),
        repository: None,
    }];
    run(app, CardCommand::SetAgent(card, Some(Box::new(agent))));
    push(app, PROVEN)
}

/// The pull request's newest commit is `head` now.
fn push(app: &mut AppState, head: &str) -> Option<()> {
    let mut pull = PrDetails::open(61, PULL, "Share links");
    pull.head_sha = Some(head.to_owned());
    app.agents_mut()?.pulls = [pull].into();
    Some(())
}

/// Commits came after the proof, and the build wants to change the plan.
pub fn amended(app: &mut AppState) -> Option<(BoardId, MissionId)> {
    let at = building(app)?;
    push(app, "9f3ab201c4")?;
    let amendment = AmendmentDraft {
        reason: "The store keeps links by trail, so an expired one would come back when the trail is edited.".to_owned(),
        affected_stages: vec!["S3".to_owned()],
        summary: "Keep expired links until the trail's owner removes them".to_owned(),
        supersedes: vec![SupersessionDraft {
            id: "AC-3".to_owned(),
            replacement_id: "AC-3b".to_owned(),
            replacement_text: "An expired link says so, also after the trail was edited".to_owned(),
            stage: "S3".to_owned(),
            proof_signal: "Edit a trail with an expired link and open the link".to_owned(),
        }],
        updated_briefs: Vec::new(),
    };
    step(app, at, MissionEvent::AmendmentProposed(amendment));
    Some(at)
}

/// Every stage merged; one of the closing checks found something.
pub fn checking(app: &mut AppState) -> Option<(BoardId, MissionId)> {
    let at = building(app)?;
    let view = app.view()?;
    for stage in &view.mission(at.1)?.1.stages {
        let card = stage.card_id?;
        let to = MoveTo::Role(ColumnRole::Done);
        run(
            app,
            CardCommand::Move {
                card,
                to,
                by: By::User,
            },
        );
    }
    step(app, at, MissionEvent::NoteDelivered(NoteKind::AllMerged));
    step(
        app,
        at,
        MissionEvent::ChecksRequested {
            by: RunBy::Coordinator,
        },
    );
    let report = |check: &str, result: &str, summary: &str, findings: &[&str]| {
        MissionEvent::CheckReported(CheckDraft {
            by: RunBy::Coordinator,
            check: check.to_owned(),
            result: result.to_owned(),
            summary: summary.to_owned(),
            findings: findings.iter().map(|each| (*each).to_owned()).collect(),
        })
    };
    let slow = "Opening a shared trail reads every photo at full size";
    let summary = "The public page takes four seconds on a trail with 40 photos.";
    step(app, at, report("performance", "fail", summary, &[slow]));
    let fine = "Nothing broke in sharing, renewing or removing a link.";
    step(app, at, report("bugs", "pass", fine, &[]));
    Some(at)
}
