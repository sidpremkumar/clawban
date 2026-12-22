//! The chat in the whole app, on the demo's boards.

use clawban_domain::ids::{CardId, ThreadId};
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_store::settings::ui_state::PanelTab;
use rune::{Key, Mods};

use super::chat::{Fate, Status};
use super::chats::{Chats, FIELD};
use super::{demo, scenes};
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::testing::Rig;

/// The app in one of this screen's scenes.
fn scene(name: &str) -> Rig {
    let mut rig = Rig::new();
    let (_, set) = scenes::ALL
        .iter()
        .find(|(scene, _)| *scene == name)
        .unwrap_or_else(|| panic!("no scene `{name}`"));
    rig.update(|app, _| set(app));
    rig
}

fn chats(rig: &Rig) -> &Chats {
    rig.app().chats().unwrap()
}

fn shown(rig: &Rig) -> ThreadId {
    chats(rig).shown.as_ref().unwrap().thread().clone()
}

#[test]
fn a_chat_opens_at_its_end() {
    let mut rig = scene("captain/chat");
    rig.frames();
    let last = chats(&rig).get(&shown(&rig)).unwrap().rows().rows();
    let last = format!("row-{}", last.last().unwrap().block.id());
    let elements = rig.rt.elements();
    for element in elements.iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("row-") || k == "transcript")) {
        println!("{:?} {:?}", element.key, element.rect);
    }
    let row = elements.iter().find(|e| e.key.as_deref() == Some(&last)).unwrap();
    assert!(row.rect[1] + row.rect[3] <= 800.0, "{:?}", row.rect);
    let _ = (Command::ClosePanel, Route::Captain, Key::Tab, Mods::default(), FIELD, PanelTab::Chat);
    let _ = (Status::Ready, Fate::Sent, demo::skills as fn() -> _);
    let _: Option<(CardId, PanelEdit, UiCommand)> = None;
}
