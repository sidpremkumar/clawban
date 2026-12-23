//! The gauge of a nearly full conversation, and a new session in its place.

use clawban_domain::coordinator::HandoffDigest;
use clawban_engine::command::{CoordinatorCommand, Seat};
use clawban_engine::outbound::Act;
use clawban_engine::recycle::digest::{Digests, Status};
use clawban_engine::recycle::pressure::ContextHealth;
use clawban_engine::recycle::swap::Recycled;

use super::*;
use crate::screens::bridge::tests::has;
use crate::screens::canvases::scenes::forget_page;
use crate::screens::captain::pressure::Swap;
use crate::screens::captain::scenes::filling;
use crate::screens::missions::tests::press;

const PILL: &str = "context-pressure-pill";

fn at(rig: &Rig) -> (clawban_domain::ids::BoardId, Who) {
    (rig.app().selected.unwrap(), Who::Captain)
}

fn swap(rig: &Rig) -> Swap {
    let swaps = &rig.app().chats().unwrap().pressure.swaps;
    swaps.get(&at(rig)).cloned().unwrap_or_default()
}

fn is_open(rig: &Rig) -> bool {
    rig.app().chats().unwrap().pressure.open.is_some()
}

/// Leaves the captain's digest where it is told to write it.
fn write_digest(rig: &Rig) {
    let digest = "# Handoff\nSession: demo-mate\n\n## Goal\nTrail search\n\n## Current state\nHalf done\n\n\
                  ## Open items\nFilters\n\n## Next action\nShip it\n\n## Blockers\nNone";
    let thread = shown(rig);
    let digest = digest.replace("demo-mate", thread.as_str());
    let digests = Digests::of(rig.app().engine().unwrap());
    std::fs::create_dir_all(&digests.folder).unwrap();
    let file = digests.file(at(rig).0);
    std::fs::write(&file, digest).unwrap();
    // The demo has a time of its own.
    let now = u64::try_from(rig.app().now().unix_millis()).unwrap();
    let now = std::time::UNIX_EPOCH + Duration::from_millis(now);
    let file = std::fs::File::options().write(true).open(file).unwrap();
    file.set_modified(now).unwrap();
}

#[test]
fn the_gauge_shows_only_when_a_conversation_is_nearly_full() {
    let mut rig = scene("captain/chat");
    assert!(rig.rt.find(PILL).is_none());
    let thread = shown(&rig);
    for (tokens, shows) in [(129_000, false), (130_000, true), (190_000, true)] {
        let health = ContextHealth::exact(tokens, 200_000);
        let thread = thread.clone();
        rig.update(|app, _| {
            app.chats_mut().pressure.staged.insert(thread, health);
        });
        rig.frames();
        assert_eq!(rig.rt.find(PILL).is_some(), shows, "{tokens}");
    }
    assert!(has(&rig, "Context pressure: Context 95%"));

    // The inbox is the captain's too; an agent's chat isn't.
    let board = rig.app().selected.unwrap();
    for tab in [PanelTab::Inbox, PanelTab::Canvas] {
        rig.update(|app, tx| {
            let edit = PanelEdit::Tab(tab);
            app.apply(UiCommand::Panel { board, edit }, tx);
        });
        rig.frames();
        assert!(rig.rt.find(PILL).is_some(), "{tab:?}");
    }
}

#[test]
fn the_panel_is_used_from_the_keyboard_and_a_dry_run_says_what_it_would_do() {
    let mut rig = outside::rig();
    rig.update(|app, _| {
        forget_page(app, &"demo-board-handoff".into());
        filling(app, ContextHealth::exact(172_000, 200_000), |_| {});
        app.chats_mut().pressure.open = None;
    });
    rig.frames();
    press(&mut rig, PILL);
    assert!(is_open(&rig));
    assert!(has(&rig, "No handoff digest written by this session yet."));
    press(&mut rig, "recycle-with-digest");
    let said = toasts(&rig);
    let ask = "Ask the captain for a fresh handoff digest";
    assert!(said.iter().any(|said| said.contains(ask)), "{said:?}");
    assert_eq!(swap(&rig).asked_at, None, "nobody was asked");
    assert!(!swap(&rig).is_running);
    let held = outside::withheld(&rig);
    let asks = held.iter().filter(|act| matches!(act, Act::Send { .. }));
    assert_eq!(asks.count(), 1, "{held:?}");

    write_digest(&rig);
    press(&mut rig, "recheck-digest");
    assert!(has(&rig, "Session-bound handoff digest ready"));
    rig.update(|app, _| app.toasts.dismiss_all());
    press(&mut rig, "recycle-with-digest");
    let said = toasts(&rig);
    let start = "Start a new captain session from its handoff digest";
    assert!(said.iter().any(|said| said.contains(start)), "{said:?}");

    rig.key(Key::Escape, NONE);
    assert!(!is_open(&rig));
    let elements = rig.rt.elements();
    let focused = elements.iter().find(|e| e.focused).unwrap();
    assert_eq!(focused.key.as_deref(), Some(PILL));
}

#[test]
fn a_session_that_was_asked_is_waited_for_until_its_digest_is_there() {
    let mut rig = scene("captain/pressure");
    assert!(has(&rig, "Waiting for fresh digest…"));
    assert!(has(&rig, "prompted 20s ago"));
    // The board notes another digest: it is looked at by itself.
    write_digest(&rig);
    let (board, _) = at(&rig);
    let digest = HandoffDigest {
        session_id: shown(&rig),
        written_at: rig.app().now(),
        path_or_canvas_id: "canvas:gone".to_owned(),
    };
    rig.update(|app, tx| {
        let note = CoordinatorCommand::SetHandoffDigest {
            board,
            seat: Seat::Captain,
            digest: Some(Box::new(digest)),
        };
        app.apply(note, tx);
        app.chats_changed(&clawban_engine::events::Change::BoardChanged(board), tx);
    });
    rig.frames();
    assert!(matches!(swap(&rig).digest, Some(Status::Fresh { .. })));
    assert_eq!(swap(&rig).asked_at, None);
}

#[test]
fn what_came_of_it_is_said_and_a_draft_goes_to_the_new_session() {
    let mut rig = scene("captain/pressure-ready");
    let (old, now) = (shown(&rig), rig.app().now());
    let whose = at(&rig);
    let came = |rig: &mut Rig, what: Result<Recycled, String>| {
        rig.update(|app, tx| app.recycled(&whose, what, now, tx));
        rig.frames();
    };
    came(&mut rig, Err("T3 Code can't be reached".to_owned()));
    assert!(has(&rig, "T3 Code can't be reached"));
    came(&mut rig, Ok(Recycled::Overtaken { by: None }));
    assert!(has(
        &rig,
        "Coordinator changed before cutover; recycle aborted safely."
    ));

    rig.update(|app, _| app.chats_mut().chat(&old).draft.set("Ship it"));
    let new = ThreadId::new("m-2");
    let replaced = Recycled::Replaced {
        old: old.clone(),
        new: new.clone(),
        is_old_retired: true,
    };
    came(&mut rig, Ok(replaced));
    assert!(!is_open(&rig));
    let said = toasts(&rig);
    let words = format!("Recycled to m-2 (old session {old} settled).");
    assert!(said.iter().any(|said| said.starts_with(&words)), "{said:?}");
    let chats = chats(&rig);
    assert_eq!(chats.get(&new).unwrap().draft.markdown(), "Ship it");
}
