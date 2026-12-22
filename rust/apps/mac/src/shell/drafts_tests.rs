//! Each place that keeps typed words counts as a draft, on show or not.

use clawban_domain::ids::ThreadId;
use clawban_engine::command::BoardCommand;

use super::*;
use crate::shell::command::Command;
use crate::testing::Rig;

fn typed() -> TextEdit {
    TextEdit::new("Half a thought")
}

#[test]
fn what_is_typed_outside_a_sheet_is_a_draft_until_it_is_gone() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    let mission = rig.app().view().unwrap().missions_on(board)[0].id;
    let thread = ThreadId::new("thread-1");
    assert!(!rig.app().has_open_draft());

    rig.update(|app, _| app.chats_mut().chat(&thread).draft.set("Half a thought"));
    rig.run(Command::ToggleBridge);
    assert!(rig.app().has_open_draft(), "a chat that isn't on show");
    rig.update(|app, _| app.chats_mut().chat(&thread).drop_draft());
    assert!(!rig.app().has_open_draft());

    rig.update(|app, _| {
        app.missions_mut().notes.insert(mission, typed());
    });
    assert!(rig.app().has_open_draft(), "a note on a plan");
    rig.update(|app, _| app.missions_mut().notes.clear());
    rig.update(|app, _| app.missions_mut().crew.entry(board).or_default().draft = typed());
    assert!(rig.app().has_open_draft(), "a message to the crew");
    rig.update(|app, tx| {
        app.apply(BoardCommand::Delete(board), tx);
    });
    let is_open = rig.app().has_open_draft();
    assert!(!is_open, "nobody can go back to it once its board is gone");
}
