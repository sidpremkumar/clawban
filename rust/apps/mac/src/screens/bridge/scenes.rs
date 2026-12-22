//! States of the Bridge worth a picture.

use clawban_domain::bridge::{Item, ItemKind};
use clawban_domain::card::agent::{AgentStatus, CardAgent, RequestKind};
use clawban_domain::ids::TranscriptItemId;
use clawban_domain::mission::MissionEvent;
use clawban_domain::pr::{PrState, PullRequestRef};
use clawban_engine::command::{BoardCommand, CardCommand, Command, MissionCommand, UiCommand};
use clawban_integrations::t3::command::RequestId;
use clawban_integrations::t3::requests::{
    Form, PendingRequest, Question, QuestionOption, Questions,
};
use clawban_store::settings::ui_state::BridgeState;

use super::requests::Requests;
use crate::screens::Scene;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("bridge/empty", empty),
    ("bridge/request", |app| show(app, is_request)),
    ("bridge/request-reading", |app| {
        open_request(app, None);
    }),
    ("bridge/request-form", |app| {
        open_request(app, Some(Ok(vec![asked()])));
    }),
    ("bridge/request-gone", |app| {
        open_request(app, Some(Ok(Vec::new())));
    }),
    ("bridge/request-failed", |app| {
        let why = "T3 Code's database can't be read.".to_owned();
        open_request(app, Some(Err(why)));
    }),
    ("bridge/question", |app| {
        show(app, |kind| matches!(kind, ItemKind::MissionQuestion { .. }));
    }),
    ("bridge/continue", paused),
    ("bridge/inbox", |app| {
        show(app, |kind| matches!(kind, ItemKind::Inbox(_)));
        if let Some(id) = picked(app).map(|item| item.id()) {
            app.typed_mut(&id).shows_all = true;
        }
    }),
    ("bridge/card", finished),
    ("bridge/failed", |app| {
        show(
            app,
            |kind| matches!(kind, ItemKind::Card { need, .. } if need.failed),
        );
    }),
    ("bridge/by-board", |app| {
        let group_by_board = true;
        apply(app, UiCommand::Bridge(BridgeState { group_by_board }));
        app.show_route(Route::Bridge);
    }),
];

fn is_request(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::AgentRequest(_))
}

fn picked(app: &AppState) -> Option<Item> {
    app.picked(&app.bridge_items()).cloned()
}

fn show(app: &mut AppState, is_it: fn(&ItemKind) -> bool) {
    app.show_route(Route::Bridge);
    let items = app.bridge_items();
    if let Some(item) = items.iter().find(|item| is_it(&item.kind)) {
        app.pick_item(item.id());
    }
}

/// Changes the demo's boards. What can't be done shows in the picture.
fn apply(app: &AppState, command: impl Into<Command>) {
    if let Some(engine) = app.engine() {
        let _ = engine.apply(command);
    }
}

/// Nothing waits on any board.
fn empty(app: &mut AppState) {
    if let Some(view) = app.view() {
        for board in view.boards() {
            apply(app, BoardCommand::Delete(board.id));
        }
    }
    app.show_route(Route::Bridge);
}

fn asked() -> PendingRequest {
    PendingRequest {
        id: TranscriptItemId::new("ask-1"),
        kind: RequestKind::Question,
        title: "Which map style?".to_owned(),
        form: Form::Questions(Questions {
            request: RequestId::new("request-1"),
            questions: vec![Question {
                id: "style".to_owned(),
                text: "Which map style should the offline tiles use?".to_owned(),
                multi_select: false,
                options: [
                    ("Outdoors", "Contours and paths"),
                    ("Satellite", "Large tiles"),
                ]
                .map(|(label, detail)| QuestionOption {
                    label: label.to_owned(),
                    detail: Some(detail.to_owned()),
                })
                .to_vec(),
            }],
        }),
    }
}

fn open_request(app: &mut AppState, read: Option<Result<Vec<PendingRequest>, String>>) {
    show(app, is_request);
    let Some(ItemKind::AgentRequest(waiting)) = picked(app).map(|item| item.kind) else {
        return;
    };
    if let Some(bridge) = app.bridge_mut() {
        let requests = &mut bridge.requests;
        requests.insert(waiting.thread_id.clone(), Requests::Reading);
    }
    if let Some(read) = read {
        app.got_requests(&waiting.thread_id, read);
    }
}

fn agent(app: &AppState, state: PrState) -> CardAgent {
    let mut agent = CardAgent::new("demo-thread", AgentStatus::Completed, app.now());
    agent.last_finished_at = Some(app.now());
    agent.pull_requests = vec![PullRequestRef {
        number: 41,
        url: "https://github.com/trailhead/ios/pull/41".to_owned(),
        state: Some(state),
        repository: None,
    }];
    agent.last_message = Some(
        "The wishlist syncs between devices now, and the tests pass. Try it on the trail page: the heart next to the title saves a trail."
            .to_owned(),
    );
    agent
}

fn finished(app: &mut AppState) {
    show(app, |kind| matches!(kind, ItemKind::Card { .. }));
    let Some(ItemKind::Card { card_id, .. }) = picked(app).map(|item| item.kind) else {
        return;
    };
    let agent = agent(app, PrState::Closed);
    apply(app, CardCommand::SetAgent(card_id, Some(Box::new(agent))));
    show(app, |kind| matches!(kind, ItemKind::Card { .. }));
}

/// "Trail sharing" is approved and its first stage is up for review.
fn paused(app: &mut AppState) {
    let found = app.view().and_then(|view| {
        view.boards().iter().find_map(|board| {
            let missions = view.missions_on(board.id);
            let mission = missions.iter().find(|m| m.title == "Trail sharing")?;
            Some((board.id, mission.id))
        })
    });
    let Some((board, mission)) = found else {
        return;
    };
    let event = MissionEvent::Approved { skip_review: true };
    let approve = MissionCommand::Step {
        board,
        mission,
        event: Box::new(event),
        seen: Box::default(),
    };
    apply(app, approve);
    let first = app.view().and_then(|view| {
        let (_, mission) = view.mission(mission)?;
        mission.stages.first()?.card_id
    });
    if let Some(card) = first {
        let agent = agent(app, PrState::Open);
        apply(app, CardCommand::SetAgent(card, Some(Box::new(agent))));
    }
    show(app, |kind| matches!(kind, ItemKind::MissionContinue { .. }));
}
