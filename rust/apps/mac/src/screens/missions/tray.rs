//! What stands over the chat: on the board's tab every mission's waiting decision and each proposal, on a mission's tab
//! the mission itself.

use clawban_domain::board::Board;
use clawban_domain::board::mission_facts::{ContinueAsk, MissionAsk};
use clawban_domain::bridge::{Item, ItemKind, Tier};
use clawban_domain::mission::Mission;
use clawban_domain::mission::decisions::{MissionQuestion, waiting_asks};
use clawban_domain::mission::phase::MissionPhase;
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use clawban_kit::ui::rule;
use rune::{El, ScrollSpec, col};

use super::{approve, build, checks, header, overview, proposal};
use crate::screens::bridge::forms;
use crate::screens::captain::subject;
use crate::shell::state::AppState;

/// The most of the panel's height the tray takes. More while it asks for something to read and decide.
fn tallest(height: f32, asks: bool) -> f32 {
    (height * if asks { 0.54 } else { 0.34 }).max(140.0)
}

/// The item the Bridge has, or would have, for something a mission waits for: both draw it with the same form.
fn item(board: &Board, kind: ItemKind) -> Item {
    Item {
        board_id: board.id,
        board_name: board.name.clone(),
        tier: Tier::Blocking,
        since: None,
        kind,
    }
}

pub fn decision(
    app: &AppState,
    theme: &Theme,
    (board, mission): (&Board, &Mission),
    question: &MissionQuestion,
    waiting: usize,
) -> El {
    let ask = MissionAsk {
        id: question.id,
        question: question.question.clone(),
        asked_at: question.asked_at,
    };
    let kind = ItemKind::MissionQuestion {
        mission_id: mission.id,
        mission_title: mission.title.clone(),
        ask,
        waiting,
    };
    let of = (mission.id, question.id);
    forms::question(app, theme, &item(board, kind), of, waiting).key(format!("ask-{}", question.id))
}

/// `None` when there is nothing to say over the board's own chat.
pub fn view(
    app: &AppState,
    theme: &Theme,
    (view, board): (&View, &Board),
    mission: Option<&Mission>,
    height: f32,
    layer: &mut Vec<El>,
) -> Option<El> {
    match mission {
        Some(mission) => Some(on_mission(
            app,
            theme,
            (view, board, mission),
            height,
            layer,
        )),
        None => on_board(app, theme, (view, board), height),
    }
}

fn on_mission(
    app: &AppState,
    theme: &Theme,
    (view, board, mission): (&View, &Board, &Mission),
    height: f32,
    layer: &mut Vec<El>,
) -> El {
    let panel = subject::panel(app, board.id);
    let is_folded = panel.mission_collapsed;
    let state = view.mission_state(mission.id, app.seen_here());
    let state = state.as_ref();
    let head = state.map(|state| header::view(app, theme, state, (is_folded, panel.shipping_yard)));
    let body = (!is_folded).then(|| {
        let card = match mission.phase {
            MissionPhase::Approve => Some(approve::view(app, theme, board, mission, false, layer)),
            MissionPhase::Build => state.map(|state| build::view(app, theme, state, layer)),
            MissionPhase::Checks => Some(checks::view(theme, board, mission)),
            _ => None,
        };
        let questions = mission.questions.iter();
        let questions = questions.map(|q| decision(app, theme, (board, mission), q, 1));
        let asks = !mission.questions.is_empty() || mission.phase == MissionPhase::Approve;
        scroller(height, asks)
            .px(12.0)
            .pb(10.0)
            .child(overview::view(app, theme, board, mission))
            .children(card)
            .children(questions)
    });
    col()
        .key(format!("mission-{}", mission.id))
        .w_full()
        .shrink_by(0.0)
        .children(head)
        .children(body)
        .child(rule(theme))
}

fn scroller(height: f32, asks: bool) -> El {
    col()
        .key("mission-tray")
        .role("region")
        .label("Mission")
        .w_full()
        .gap(8.0)
        .max_h(tallest(height, asks))
        .scroll(ScrollSpec::default())
}

fn on_board(
    app: &AppState,
    theme: &Theme,
    (view, board): (&View, &Board),
    height: f32,
) -> Option<El> {
    let missions = view.missions_on(board.id);
    let asks = waiting_asks(missions);
    let asks = asks
        .iter()
        .map(|ask| decision(app, theme, (board, ask.mission), ask.question, ask.waiting));
    let continues = missions.iter().filter_map(|mission| {
        let state = view.mission_state(mission.id, app.seen_here())?;
        let wave = state.waits_on_continue?;
        let ask = ContinueAsk {
            wave: wave.number,
            stages: wave.stages,
        };
        let kind = ItemKind::MissionContinue {
            mission_id: mission.id,
            mission_title: mission.title.clone(),
            ask,
        };
        let card = forms::go_on(app, theme, &item(board, kind), mission.id);
        Some(card.key(format!("continue-{}", mission.id)))
    });
    let waiting: Vec<_> = asks.chain(continues).collect();
    let proposals = missions.iter();
    let proposals: Vec<_> = proposals
        .filter(|mission| mission.phase == MissionPhase::Proposed)
        .map(|mission| proposal::view(app, theme, board.id, mission))
        .collect();
    if waiting.is_empty() && proposals.is_empty() {
        return None;
    }
    let body = scroller(height, !waiting.is_empty())
        .label("Missions that wait on you")
        .padding(12.0)
        .children(waiting)
        .children(proposals);
    Some(col().w_full().shrink_by(0.0).child(body).child(rule(theme)))
}

#[cfg(test)]
mod tests {
    use clawban_domain::ids::{MissionId, QuestionId};
    use clawban_domain::time::Timestamp;

    use super::*;

    #[test]
    fn the_board_asks_the_first_decision_of_each_mission_under_way() {
        use MissionPhase::{Build, Done, Planning, Proposed};
        let now = Timestamp::from_unix(0);
        let mission = |n: u8, phase, questions: &[u8]| {
            let mut mission = Mission::new(MissionId::from_bytes([n; 16]), "Lake", "g", now);
            mission.phase = phase;
            let ask = |q: &u8| MissionQuestion::new(QuestionId::from_bytes([*q; 16]), "Cap?", now);
            mission.questions = questions.iter().map(ask).collect();
            mission
        };
        let missions = [
            mission(1, Planning, &[1, 2]),
            mission(2, Build, &[]),
            mission(3, Proposed, &[3]),
            mission(4, Done, &[4]),
        ];
        let asks = waiting_asks(&missions);
        let asks: Vec<_> = asks
            .iter()
            .map(|ask| (ask.question.id, ask.waiting))
            .collect();
        assert_eq!(asks, [(QuestionId::from_bytes([1; 16]), 2)]);
    }

    #[test]
    fn the_tray_leaves_the_chat_most_of_the_panel() {
        assert_eq!(tallest(700.0, false).round(), 238.0);
        assert_eq!(tallest(700.0, true).round(), 378.0);
        assert_eq!(tallest(200.0, false), 140.0);
    }
}
