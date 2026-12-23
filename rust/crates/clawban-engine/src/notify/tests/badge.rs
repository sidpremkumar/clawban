//! The number on the app's icon.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, RequestKind};
use clawban_domain::ids::{BoardId, QuestionId};
use clawban_domain::inbox::messages::Responder;
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::mission::MissionPhase;
use clawban_domain::mission::decisions::MissionQuestion;

use crate::command::{BoardCommand, InboxCommand, SettingsCommand};
use crate::notify::Badge;
use crate::testing::{Rig, T0, agent};

struct Dock {
    rig: Rig,
    badge: Badge,
}

impl Dock {
    fn new() -> Self {
        Self {
            rig: Rig::new(),
            badge: Badge::default(),
        }
    }

    fn says(&self) -> usize {
        self.badge.update(&self.rig.engine);
        self.rig.fakes.notifier.badge()
    }

    fn file(&self, board: BoardId, id: &str, kind: InboxKind) {
        let item = Box::new(InboxItem::new(id.into(), kind, "Pick", "Which one?", T0));
        self.rig.run(InboxCommand::Add { board, item });
    }

    fn shows(&self, on: bool) {
        let mut app = self.rig.engine.settings().app.clone();
        app.dock_badge = on;
        self.rig.run(SettingsCommand::App(Box::new(app)));
    }
}

#[test]
fn it_follows_what_the_bridge_lists() {
    let dock = Dock::new();
    let rig = &dock.rig;
    let one = rig.project("One");
    assert_eq!(dock.says(), 0);

    let mut asks = agent("t-ask", AgentStatus::Waiting);
    asks.waiting_request = Some("Use Postgres 16?".to_owned());
    asks.waiting_kind = Some(RequestKind::Question);
    let card = rig.add_agent(one, ColumnRole::InProgress, asks);
    assert_eq!(dock.says(), 1);
    rig.add(one, ColumnRole::InProgress, "Write docs");
    dock.file(one, "ib-000001", InboxKind::Fyi);
    assert_eq!(dock.says(), 1, "neither waits on anybody");
    dock.file(one, "ib-000002", InboxKind::Decision);
    assert_eq!(dock.says(), 2);

    let two = rig.project("Two");
    rig.propose(two, "Rollout");
    rig.put(|work| {
        let mission = &mut work.missions.get_mut(&two).unwrap().edit()[0];
        mission.phase = MissionPhase::Planning;
        mission.questions = vec![MissionQuestion {
            id: QuestionId::from_bytes([1; 16]),
            question: "Canary 10%?".to_owned(),
            context: None,
            options: Vec::new(),
            blocks: None,
            asked_at: T0,
        }];
    });
    assert_eq!(dock.says(), 3);
    rig.run(BoardCommand::SetCompleted(two, true));
    assert_eq!(dock.says(), 2);

    rig.run(InboxCommand::Answer {
        board: one,
        item: "ib-000002".into(),
        answer: "us-east-1".to_owned(),
        by: Responder::User,
    });
    rig.set_agent(card, agent("t-ask", AgentStatus::Running));
    assert_eq!(dock.says(), 0);
}

/// Where the sidebar's row for the Bridge counts one thing, the icon doesn't count two.
#[test]
fn finished_work_the_inbox_asks_about_counts_once() {
    let dock = Dock::new();
    let board = dock.rig.project("Work");
    let mut done = agent("t-1", AgentStatus::Completed);
    done.last_finished_at = Some(T0);
    let card = dock.rig.add_agent(board, ColumnRole::InProgress, done);
    assert_eq!(dock.says(), 1);
    let item = InboxItem {
        card_id: Some(card),
        ..InboxItem::new("ib-1".into(), InboxKind::Decision, "Merge it?", "", T0)
    };
    let item = Box::new(item);
    dock.rig.run(InboxCommand::Add { board, item });
    assert_eq!(dock.says(), 1);
}

#[test]
fn what_the_captain_has_yet_to_review_is_not_counted() {
    let dock = Dock::new();
    let board = dock.rig.project("Triaged");
    dock.rig.set_captain(board, "captain-1");
    dock.rig.set_minion(board, "minion-1");
    dock.file(board, "ib-000001", InboxKind::Decision);
    assert_eq!(dock.says(), 0);
    dock.rig.put(|work| {
        let board = work.boards.get_mut(board).unwrap();
        board.inbox[0].reviewed_at = Some(T0);
    });
    assert_eq!(dock.says(), 1);
}

#[test]
fn it_is_gone_while_the_user_has_it_off() {
    let dock = Dock::new();
    let board = dock.rig.project("Alpha");
    dock.file(board, "ib-000001", InboxKind::Decision);
    assert_eq!(dock.says(), 1, "it is on until the user says otherwise");
    dock.shows(false);
    assert_eq!(dock.says(), 0);
    dock.file(board, "ib-000002", InboxKind::Decision);
    assert_eq!(dock.says(), 0);
    dock.shows(true);
    assert_eq!(dock.says(), 2);
}
