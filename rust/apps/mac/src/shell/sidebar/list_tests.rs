//! What the sidebar lists, and that a keystroke or a redraw looks through no boards for it.

use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::inbox::messages::Responder;
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::time::{Span, Timestamp};
use clawban_engine::command::{
    BoardCommand, BoardDraft, CardCommand, ColumnsDraft, Command as EngineCommand, InboxCommand,
};
use clawban_engine::query::scans::{self, Scans};
use clawban_store::settings::ui_state::PanelTab;
use rune::{Key, KeyEvent, Mods};

use crate::screens::inbox::tests::trailhead;
use crate::shell::command::{Command, ZoomStep};
use crate::testing::Rig;

/// The captain's chat beside the board, with the keyboard in its message box.
fn writing() -> (Rig, BoardId) {
    let (mut rig, board) = trailhead(PanelTab::Chat);
    rig.click("composer");
    for _ in 0..20 {
        rig.frames();
    }
    (rig, board)
}

fn write(rig: &mut Rig, letter: &str) {
    let (key, mods) = (Key::Text(letter.into()), Mods::default());
    rig.rt.key(KeyEvent { key, mods });
    rig.rt.frame(1.0 / 60.0);
}

/// How the sidebar reads, top to bottom: the Bridge, the boards, and the groups with their agents.
fn listed(rig: &Rig) -> Vec<String> {
    let elements = rig.rt.elements();
    let of = elements.iter().filter(|e| {
        let key = e.key.as_deref().unwrap_or_default();
        let is_row = |start| key.starts_with(start) && !key.starts_with("agent-row-");
        key == "bridge" || ["board-", "fold-Active", "agent-"].into_iter().any(is_row)
    });
    let in_sidebar = of.filter(|e| e.path.contains("sidebar-list"));
    in_sidebar
        .filter_map(|e| e.accessible_name.clone())
        .collect()
}

/// The row that begins with this.
fn row(rig: &Rig, start: &str) -> Option<String> {
    listed(rig).into_iter().find(|row| row.starts_with(start))
}

/// What was made again while `act` ran and in the redraws after it: how often the sidebar was listed and the Bridge's
/// items looked for, and how many agents' rows were built.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> ([u64; 2], usize) {
    let so_far = |rig: &Rig| {
        let lists = &rig.app().sidebar.lists;
        ([lists.count(), rig.app().waits.count()], lists.built.get())
    };
    let before = so_far(rig);
    act(rig);
    rig.redraw();
    let now = so_far(rig);
    let made = std::array::from_fn(|at| now.0[at] - before.0[at]);
    (made, now.1 - before.1)
}

fn apply(rig: &mut Rig, command: impl Into<EngineCommand>) {
    let command = command.into();
    rig.update(|app, tx| {
        app.apply(command, tx).unwrap();
    });
}

fn card(rig: &Rig, board: BoardId, fits: impl Fn(&Card) -> bool) -> CardId {
    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(board);
    cards.find(|card| fits(card)).unwrap().id
}

fn agent(status: AgentStatus, at: Timestamp) -> CardAgent {
    CardAgent::new("new-thread", status, at)
}

fn draft(name: &str) -> BoardDraft {
    BoardDraft {
        name: name.to_owned(),
        columns: ColumnsDraft::Personal,
        fields: Vec::new(),
    }
}

/// How many items the Bridge has, looked for anew.
fn count(rig: &Rig) -> usize {
    let seen = rig.app().seen();
    rig.app().view().unwrap().bridge(seen).len()
}

#[test]
fn a_keystroke_in_the_captains_box_goes_through_no_boards() {
    let (mut rig, _) = writing();
    let inbox = |rig: &Rig| rig.app().inbox().unwrap().count();
    let was = (scans::so_far(), inbox(&rig));
    let made = redone(&mut rig, |rig| {
        for letter in ["h", "e", "l", "l", "o"] {
            write(rig, letter);
        }
    });
    assert_eq!(scans::so_far().workspace, was.0.workspace, "every board");
    assert_eq!(made, ([0; 2], 0), "the sidebar");
    assert_eq!(inbox(&rig), was.1, "the inbox");
    assert!(rig.says("hello"), "it was written");
}

/// The board on show may be looked at for its own panels. The others may not, however many there are.
#[test]
fn a_redraw_looks_at_no_more_boards_when_there_are_more() {
    let (mut rig, _) = writing();
    let each = |rig: &mut Rig| {
        let was = scans::so_far();
        write(rig, "a");
        let now = scans::so_far();
        Scans {
            workspace: now.workspace - was.workspace,
            board: now.board - was.board,
        }
    };
    let few = each(&mut rig);
    for at in 0..20 {
        let name = format!("Extra {at}");
        apply(&mut rig, BoardCommand::Create(Box::new(draft(&name))));
    }
    assert!(row(&rig, "Extra 19").is_some());
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    rig.click("composer");
    rig.redraw();
    assert_eq!(each(&mut rig), few);
}

#[test]
fn a_redraw_lists_nothing_again() {
    let (mut rig, _) = writing();
    let agents = rig.app().sidebar_listing(&rig.app().view().unwrap());
    let agents: usize = agents.agents.iter().map(|group| group.agents.len()).sum();
    assert!(agents > 3);
    assert_eq!(redone(&mut rig, |_| {}), ([0; 2], 0), "drawn again");
    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Bigger));
    assert_eq!(redone(&mut rig, zoom), ([0; 2], agents), "another look");
    let other = |rig: &mut Rig| rig.run(Command::OpenBoard(rig.board("Chores")));
    let (lists, _) = redone(&mut rig, other);
    assert!(lists[0] <= 1, "another board on show: {lists:?}");
}

#[test]
fn a_new_inbox_item_is_counted() {
    let (mut rig, board) = writing();
    let before = count(&rig);
    assert_eq!(
        row(&rig, "The Bridge"),
        Some(format!("The Bridge, {before} waiting"))
    );
    let at = rig.app().now();
    let item = InboxItem::new("ib-000009".into(), InboxKind::Decision, "Which?", "", at);
    let id = item.id.clone();
    let item = Box::new(item);
    apply(&mut rig, InboxCommand::Add { board, item });
    assert_eq!(count(&rig), before + 1);
    let said = format!("The Bridge, {} waiting", before + 1);
    assert_eq!(row(&rig, "The Bridge"), Some(said));
    assert!(rig.says("Inbox: 1 agent waiting · 2 need you"), "the tray");

    let dismissed = InboxCommand::Dismiss {
        board,
        item: id,
        by: Responder::User,
    };
    apply(&mut rig, dismissed);
    let said = format!("The Bridge, {before} waiting");
    assert_eq!(row(&rig, "The Bridge"), Some(said));
    assert!(rig.says("Inbox: 1 agent waiting · 1 need you"), "the tray");
}

#[test]
fn an_agent_is_listed_as_it_starts_and_moves_when_it_finishes() {
    let (mut rig, board) = writing();
    let id = card(&rig, board, |card| card.title.starts_with("Offline"));
    assert_eq!(row(&rig, "Offline mode for saved trails,"), None);
    let now = rig.app().now();
    let set = |rig: &mut Rig, agent| {
        apply(rig, CardCommand::SetAgent(id, Some(Box::new(agent))));
    };
    set(&mut rig, agent(AgentStatus::Running, now));
    let name = "Offline mode for saved trails";
    assert_eq!(row(&rig, name), Some(format!("{name}, Running")));

    let mut done = agent(AgentStatus::Completed, now);
    done.last_finished_at = Some(now);
    set(&mut rig, done);
    let said = row(&rig, name).unwrap();
    assert_ne!(said, format!("{name}, Running"));
    apply(&mut rig, CardCommand::SetAgent(id, None));
    assert_eq!(row(&rig, name), None);
}

#[test]
fn a_board_comes_and_goes() {
    let (mut rig, _) = writing();
    apply(&mut rig, BoardCommand::Create(Box::new(draft("Zeppelin"))));
    assert_eq!(row(&rig, "Zeppelin").as_deref(), Some("Zeppelin"));
    let id = rig.board("Zeppelin");
    apply(&mut rig, BoardCommand::Rename(id, "Airship".to_owned()));
    assert_eq!(row(&rig, "Zeppelin"), None);
    assert_eq!(row(&rig, "Airship").as_deref(), Some("Airship"));
    apply(&mut rig, BoardCommand::Delete(id));
    assert_eq!(row(&rig, "Airship"), None);
}

/// Nothing is written when a finish gets old, and what an agent's row says of its time goes on.
#[test]
fn time_alone_changes_the_rows() {
    let (mut rig, board) = writing();
    let id = card(&rig, board, |card| card.title.starts_with("Offline"));
    let now = rig.app().now();
    apply(
        &mut rig,
        CardCommand::SetAgent(id, Some(Box::new(agent(AgentStatus::Running, now)))),
    );
    let ran = |rig: &Rig, words: &str| {
        let row = format!("agent-row-{id}");
        let elements = rig.rt.elements();
        let mut in_row = elements.iter().filter(|e| e.path.contains(&row));
        in_row.any(|e| e.text.as_deref() == Some(words))
    };
    assert!(ran(&rig, "<1m"));
    let wait = |span| move |rig: &mut Rig| rig.fakes().clock.advance(span);
    let half = redone(&mut rig, wait(Span::seconds(30)));
    assert_eq!(half, ([0; 2], 0), "in the same minute");
    let (lists, _) = redone(&mut rig, wait(Span::minutes(12)));
    assert_eq!(lists, [1; 2], "once, not for each redraw");
    assert!(ran(&rig, "12m"));
}
