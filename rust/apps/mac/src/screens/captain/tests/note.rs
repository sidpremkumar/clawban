//! What rides along with a message to the captain or to a mission's mate.

use std::path::Path;

use clawban_domain::chat::transcript::ItemKind;
use clawban_domain::coordinator::{Minion, MissionMate};
use clawban_domain::ids::ThreadId;
use clawban_domain::mission::strings::notes::BOARD_QUESTIONS_MARKER;
use clawban_engine::command::CoordinatorCommand;
use clawban_integrations::t3::db::turn_items::TurnItem;
use clawban_integrations::t3::transcript::ThreadItem;

use crate::screens::captain::note::note;
use crate::screens::missions::scenes::{PLANNING, open};
use crate::screens::missions::tests::{mission, rig};

/// `text` as the transcript shows it once the user has sent it.
fn as_shown(text: &str) -> String {
    let row = TurnItem {
        id: "1".into(),
        ordinal: 1,
        kind: "user_message".to_owned(),
        status: "completed".to_owned(),
        updated_at: "2026-01-01T00:00:00.000Z".to_owned(),
        payload: serde_json::json!({"text": text}).to_string(),
    };
    let read = ThreadItem::read(&row, Path::new("/nonexistent")).unwrap();
    match read.item.kind {
        ItemKind::Message { text, .. } => text,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_captain_hears_the_missions_open_decisions_with_or_without_a_minion() {
    let (mut rig, at) = rig(|app| open(app, Some(PLANNING)));
    let (board, id) = at;
    let asked = mission(&rig, at).questions[0].question.clone();
    let captain = {
        let view = rig.app().view().unwrap();
        let captain = view.board(board).unwrap().captain.clone();
        captain.unwrap().thread
    };
    let mate = MissionMate::new("mission-mate", rig.app().now());
    let of_mission = mate.thread.thread_id.clone();
    rig.update(|app, tx| {
        let seat = CoordinatorCommand::SetMissionMate {
            board,
            mission: id,
            mate: Some(Box::new(mate)),
        };
        app.apply(seat, tx);
    });
    let heard = |rig: &crate::testing::Rig, thread: &ThreadId| {
        let app = rig.app();
        note(&app.view().unwrap(), board, thread, app.seen_here()).text
    };
    for minion in [Some(captain.clone()), None] {
        let minion = minion.map(|thread| Box::new(Minion { thread }));
        rig.update(|app, tx| {
            app.apply(CoordinatorCommand::SetMinion(board, minion), tx);
        });
        let text = heard(&rig, &captain.thread_id);
        assert!(text.contains(BOARD_QUESTIONS_MARKER), "{text}");
        assert!(text.contains(&format!("Q1 {asked}")), "{text}");
        assert!(text.contains(&id.to_string()), "{text}");
        assert_eq!(as_shown(&format!("16GB.{text}")), "16GB.");
        // Its own note says it already.
        let to_mate = heard(&rig, &of_mission);
        assert!(!to_mate.contains(BOARD_QUESTIONS_MARKER), "{to_mate}");
        assert!(to_mate.contains(&format!("Q1 {asked}")), "{to_mate}");
    }
}
