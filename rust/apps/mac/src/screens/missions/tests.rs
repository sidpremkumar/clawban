//! Missions in the whole app, on the demo's boards: what each control does, and that all of them can be reached.

use std::sync::atomic::Ordering;

use clawban_domain::board::link::DeepLink;
use clawban_domain::bridge::ItemKind;
use clawban_domain::ids::{BoardId, MissionId};
use clawban_domain::mission::Mission;
use clawban_domain::mission::amendment::AmendmentStatus;
use clawban_domain::mission::checks::RunBy;
use clawban_domain::mission::phase::{MissionAutonomy, MissionPhase};
use clawban_domain::mission::plan::{PlanDraft, StageDraft};
use clawban_domain::mission::step::MissionEvent;
use rune::{Key, Mods};

use super::scenes::{self, PLANNED, PLANNING, PROPOSED, amended, building, checking, open, step};
use super::state::Ask;
use crate::screens::bridge::forms::main_key;
use crate::screens::bridge::tests::{command_click, has, is_off, settle, tab_reaches_everything};
use crate::screens::captain::subject;
use crate::screens::captain::tests::toasts;
use crate::screens::card::hands::live_rig;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use crate::testing::Rig;

pub const NONE: Mods = Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};
const NOT_SENT: &str = "Dry run: nothing was sent";

pub type At = (BoardId, MissionId);

pub fn rig(set: impl FnOnce(&mut AppState) -> Option<At>) -> (Rig, At) {
    let mut rig = Rig::new();
    let mut at = None;
    rig.update(|app, _| at = set(app));
    rig.frames();
    (rig, at.unwrap())
}

pub fn mission(rig: &Rig, (_, id): At) -> Mission {
    let view = rig.app().view().unwrap();
    view.mission(id).unwrap().1.clone()
}

pub fn focused(rig: &Rig) -> Option<String> {
    let elements = rig.rt.elements();
    elements.into_iter().find(|e| e.focused)?.key
}

/// Goes to a control with Tab, wherever it is scrolled to, and presses Return.
pub fn press(rig: &mut Rig, key: &str) {
    for _ in 0..200 {
        if focused(rig).as_deref() == Some(key) {
            rig.key(Key::Enter, NONE);
            return;
        }
        rig.key(Key::Tab, NONE);
    }
    panic!("Tab never reaches {key}");
}

/// The dry run's notice says what would have left the Mac. Clears it.
pub fn was_withheld(rig: &mut Rig, what: &str) {
    let said = toasts(rig);
    let is_said = said
        .iter()
        .any(|t| t.contains(NOT_SENT) && t.contains(what));
    assert!(is_said, "no notice of {what:?}: {said:?}");
    rig.update(|app, _| app.toasts = Default::default());
}

#[test]
fn a_mission_goes_from_its_proposal_to_an_approved_plan() {
    let (mut rig, (board, _)) = rig(|app| open(app, None));
    let (id, brief) = {
        let view = rig.app().view().unwrap();
        let of = |title| {
            view.missions_on(board)
                .iter()
                .find(move |m| m.title == title)
        };
        let planned = of(PLANNED).unwrap();
        (of(PROPOSED).unwrap().id, planned.stages[0].brief.clone())
    };
    let at = (board, id);
    assert_eq!(mission(&rig, at).phase, MissionPhase::Proposed);

    press(&mut rig, &format!("start-{id}"));
    assert_eq!(mission(&rig, at).phase, MissionPhase::Planning);
    was_withheld(
        &mut rig,
        "start a mission mate that plans “Search overhaul”",
    );

    // Its mate asks nothing and submits a plan.
    let stage = |title: &str| StageDraft {
        title: title.to_owned(),
        brief: brief.clone(),
        ..StageDraft::default()
    };
    let plan = PlanDraft {
        summary: "Index first, then the results".to_owned(),
        stages: vec![stage("Index the trails"), stage("Show the results")],
        ..PlanDraft::default()
    };
    rig.update(|app, tx| {
        step(app, at, MissionEvent::PlanSubmitted(plan));
        app.switch_mission(board, Some(id), tx);
    });
    assert_eq!(mission(&rig, at).phase, MissionPhase::Approve);
    assert!(has(&rig, "Index the trails"));
    rig.update(|app, _| app.toasts = Default::default());

    press(&mut rig, "approve");
    let approved = mission(&rig, at);
    assert_eq!(approved.phase, MissionPhase::Build);
    assert!(approved.stages.iter().all(|stage| stage.card_id.is_some()));
    was_withheld(&mut rig, "“Search overhaul” is approved");
}

#[test]
fn a_proposal_runs_as_picked_or_is_declined() {
    let (mut rig, (board, id)) = rig(|app| open(app, None));
    let at = (board, id);
    let other = MissionAutonomy::ALL
        .iter()
        .copied()
        .find(|each| *each != mission(&rig, at).autonomy)
        .unwrap();
    rig.update(|app, _| app.missions_mut().pick_autonomy(id, other));
    press(&mut rig, &format!("start-{id}"));
    assert_eq!(mission(&rig, at).autonomy, other);

    let (mut rig, at) = self::rig(|app| open(app, None));
    press(&mut rig, &format!("decline-{}", at.1));
    assert_eq!(mission(&rig, at).phase, MissionPhase::Cancelled);
    settle(&mut rig);
    assert_eq!(rig.rt.find(&format!("start-{}", at.1)), None);
}

#[test]
fn a_plan_goes_back_with_what_is_missing() {
    let (mut rig, at) = rig(|app| open(app, Some(PLANNED)));
    rig.update(|app, _| {
        let note = rune::TextEdit::new("  Say who may renew a link  ");
        app.missions_mut().notes.insert(at.1, note);
    });
    press(&mut rig, "keep-planning");
    assert_eq!(mission(&rig, at).phase, MissionPhase::Planning);
    was_withheld(&mut rig, "“Trail sharing” needs more planning");
    let missions = rig.app().missions().unwrap();
    assert!(missions.notes.is_empty(), "it was sent");
}

#[test]
fn a_plan_is_only_approved_without_its_review_after_asking() {
    let set = scenes::ALL.iter().find(|s| s.0 == "missions/awaits-review");
    let (mut rig, at) = rig(|app| {
        set.unwrap().1(app);
        open(app, Some(PLANNED))
    });
    press(&mut rig, "approve-anyway");
    assert_eq!(mission(&rig, at).phase, MissionPhase::Approve);
    assert!(has(&rig, "before the 5-lens review finishes?"));
    rig.key(Key::Escape, NONE);
    assert_eq!(rig.app().missions().unwrap().ask, None);
    assert_eq!(mission(&rig, at).phase, MissionPhase::Approve);

    press(&mut rig, "approve-anyway");
    press(&mut rig, "mission-ask-yes");
    assert_eq!(mission(&rig, at).phase, MissionPhase::Build);
}

/// Nothing but these two buttons resolves an amendment: no tool of the MCP server does.
#[test]
fn an_amendment_is_approved_or_rejected_by_the_user() {
    for (key, status, says) in [
        ("approve", AmendmentStatus::Approved, "amendment approved"),
        ("reject", AmendmentStatus::Rejected, "amendment rejected"),
    ] {
        let (mut rig, at) = rig(amended);
        let seq = mission(&rig, at).pending_amendments().next().unwrap().seq;
        press(&mut rig, &format!("{key}-amendment-{seq}"));
        let after = mission(&rig, at);
        assert_eq!(after.pending_amendments().count(), 0);
        assert_eq!(after.amendments[0].status, status);
        was_withheld(&mut rig, says);
    }
}

#[test]
fn a_paused_build_goes_on_when_the_user_says_so() {
    let (mut rig, at) = rig(building);
    let paused = |rig: &Rig| {
        let view = rig.app().view().unwrap();
        view.mission_state(at.1, rig.app().seen_here())
            .unwrap()
            .waits_on_continue
            .is_some()
    };
    let was_paused = paused(&rig);
    press(&mut rig, "continue-build");
    was_withheld(&mut rig, "“Trail sharing” goes on to its next stage");
    assert!(!was_paused || !paused(&rig));
}

/// Pressed twice while the mate is being asked, it is asked once. When that failed it can be asked again.
#[test]
fn a_mate_is_asked_for_the_plans_canvas_once() {
    let (mut rig, written) = live_rig();
    let mut at = None;
    rig.update(|app, _| at = building(app));
    rig.frames();
    let (_, id) = at.unwrap();
    let make = "make-plan-canvas";
    let asked = || {
        let told = written.told.lock().unwrap();
        told.iter()
            .filter(|(_, said)| said.contains("canvas"))
            .count()
    };
    let before = asked();
    let held = rig.hold_back();
    for (tries, is_heard) in [(1, false), (2, true)] {
        written.is_heard.store(is_heard, Ordering::SeqCst);
        assert!(!is_off(&rig, make), "try {tries}");
        rig.click(make);
        assert!(is_off(&rig, make));
        rig.click(make);
        rig.update(|app, tx| app.ask_for_plan_canvas(id, tx));
        held.catch_up();
        rig.frames();
        assert_eq!(asked() - before, tries);
    }
    assert!(!is_off(&rig, make));
}

#[test]
fn the_closing_checks_run_again_or_are_waived() {
    let (mut rig, at) = rig(checking);
    press(&mut rig, "rerun-checks");
    was_withheld(
        &mut rig,
        "ask for the closing checks of “Trail sharing” again",
    );
    // Not twice, before the mate has heard of it.
    assert!(is_off(&rig, "rerun-checks"));
    rig.update(|app, _| {
        let by = RunBy::Coordinator;
        step(app, at, MissionEvent::ChecksRequested { by });
    });
    assert!(!is_off(&rig, "rerun-checks"), "the mate has the request");

    let (mut rig, at) = self::rig(checking);
    press(&mut rig, "finish-anyway");
    assert_eq!(
        mission(&rig, at).phase,
        MissionPhase::Checks,
        "it asks first"
    );
    press(&mut rig, "mission-ask-yes");
    assert_eq!(mission(&rig, at).phase, MissionPhase::Done);
    was_withheld(&mut rig, "“Trail sharing” is finished");
}

#[test]
fn a_mission_is_cancelled_from_any_open_phase() {
    let sets: [fn(&mut AppState) -> Option<At>; 4] = [
        |app| open(app, Some(PLANNING)),
        |app| open(app, Some(PLANNED)),
        building,
        checking,
    ];
    for set in sets {
        let (mut rig, at) = rig(set);
        let phase = mission(&rig, at).phase;
        press(&mut rig, "mission-actions");
        rig.rt.resolve_popup(Some("cancel")).unwrap();
        rig.frames();
        let ask = rig.app().missions().unwrap().ask;
        assert!(matches!(ask, Some(Ask::Cancel { mission, .. }) if mission == at.1));
        press(&mut rig, "mission-ask-yes");
        assert_eq!(
            mission(&rig, at).phase,
            MissionPhase::Cancelled,
            "{phase:?}"
        );
        was_withheld(&mut rig, "is cancelled");
        assert_eq!(
            subject::panel(rig.app(), at.0).mission,
            None,
            "its tab is gone"
        );
    }
}

#[test]
fn a_tab_shows_its_mission_and_the_filter_goes_with_it() {
    let (mut rig, (board, id)) = rig(|app| open(app, Some(PLANNING)));
    let other = {
        let view = rig.app().view().unwrap();
        let of = view.missions_on(board).iter().find(|m| m.title == PLANNED);
        of.unwrap().id
    };
    let panel = |rig: &Rig| {
        let panel = subject::panel(rig.app(), board);
        (panel.mission, panel.filter_mission)
    };
    assert_eq!(panel(&rig), (Some(id), None));
    press(&mut rig, "show-on-board");
    assert_eq!(panel(&rig), (Some(id), Some(id)));
    press(&mut rig, &format!("tab-{other}"));
    assert_eq!(panel(&rig), (Some(other), Some(other)));
    press(&mut rig, "show-on-board");
    assert_eq!(panel(&rig), (Some(other), None));
    press(&mut rig, "show-on-board");
    press(&mut rig, "tab-board");
    assert_eq!(panel(&rig), (None, None));
}

#[test]
fn a_question_says_whose_it_is_except_on_its_missions_own_tab() {
    let (mut rig, (board, _)) = rig(|app| open(app, None));
    let id = planning(&rig, board);
    assert!(has(&rig, "Open mission"), "on the board's tab");
    rig.update(|app, tx| app.switch_mission(board, Some(id), tx));
    settle(&mut rig);
    assert!(has(&rig, "DECISION D2"));
    assert!(!has(&rig, "Open mission"), "on its own tab");
    // The panel still has the mission picked, but the Bridge isn't its tab.
    rig.run(Command::Show(Route::Bridge));
    settle(&mut rig);
    let rows = rig.rt.elements().into_iter();
    let mut rows = rows.filter(|e| {
        e.accessible_name
            .as_ref()
            .is_some_and(|n| n.contains(PLANNING))
    });
    let row = rows.find_map(|e| e.key.filter(|key| key.starts_with("bridge-")));
    rig.click(&row.expect("the Bridge lists the question"));
    assert!(has(&rig, "Open mission"), "on the Bridge");
}

#[test]
fn a_command_click_on_a_tab_mentions_the_mission() {
    let (mut rig, (board, _)) = rig(|app| open(app, None));
    let id = planning(&rig, board);
    command_click(&mut rig, &format!("tab-{id}"));
    let chats = rig.app().chats().unwrap();
    let thread = chats.shown.as_ref().unwrap().thread().clone();
    let draft = chats.get(&thread).unwrap().draft.markdown().to_owned();
    assert!(draft.contains("clawban://mission/"), "{draft}");
    assert_eq!(subject::panel(rig.app(), board).mission, None);
}

fn live(rig: &Rig, board: BoardId) -> Option<MissionId> {
    let view = rig.app().view().unwrap();
    view.board(board).unwrap().live_mission_id
}

/// Each way to a mission's chat does what its tab does. A dry run says that no mate was started.
#[test]
fn a_link_and_the_yard_make_a_mission_the_live_one() {
    for by_link in [true, false] {
        let (mut rig, (board, _)) = rig(|app| open(app, None));
        let id = planning(&rig, board);
        assert_ne!(live(&rig, board), Some(id));
        if by_link {
            rig.run(Command::OpenLink(DeepLink::Mission(id)));
        } else {
            rig.run(Command::ToggleShippingYard);
            rig.click(&format!("yard-mission-{id}"));
        }
        assert_eq!(live(&rig, board), Some(id), "by link: {by_link}");
        assert_eq!(subject::panel(rig.app(), board).mission, Some(id));
        was_withheld(&mut rig, "start a mission mate for “Offline mode”");
        assert!(mission(&rig, (board, id)).mate.is_none());
    }
}

#[test]
fn a_link_to_a_proposal_does_not_make_it_the_live_one() {
    let (mut rig, (board, id)) = rig(|app| open(app, None));
    let before = live(&rig, board);
    rig.run(Command::OpenLink(DeepLink::Mission(id)));
    assert_eq!(live(&rig, board), before);
    assert_eq!(toasts(&rig), Vec::<String>::new());
}

#[test]
fn the_yard_shows_the_boards_chat_once_a_mission_is_over() {
    let (mut rig, at) = rig(building);
    rig.run(Command::ToggleShippingYard);
    assert!(has(&rig, "mission mate"));
    rig.update(|app, _| {
        let delete_unstarted = false;
        step(app, at, MissionEvent::CancelConfirmed { delete_unstarted });
    });
    settle(&mut rig);
    let mut texts = rig.rt.elements().into_iter().filter_map(|e| e.text);
    assert!(texts.any(|text| text == "Board chat"));
    assert!(!has(&rig, "mission mate"));
}

#[test]
fn the_bridge_moves_a_mission_on_as_its_own_tab_does() {
    let (mut rig, at) = rig(building);
    rig.update(|app, _| {
        app.missions_mut()
            .details
            .insert(MissionId::from_bytes([9; 16]));
        app.show_route(Route::Bridge);
    });
    let view = rig.app().view().unwrap();
    let items = view.bridge(rig.app().seen());
    let is_ours = |kind: &ItemKind| matches!(kind, ItemKind::MissionContinue { mission_id, .. } if *mission_id == at.1);
    let item = items.iter().find(|item| is_ours(&item.kind)).unwrap();
    let button = main_key(&item.id());
    rig.click(&button.replacen("main-", "bridge-", 1));
    press(&mut rig, &button);
    was_withheld(&mut rig, "“Trail sharing” goes on to its next stage");
    assert!(
        !rig.app()
            .missions()
            .unwrap()
            .details
            .contains(&MissionId::from_bytes([9; 16]))
    );
}

fn planning(rig: &Rig, board: BoardId) -> MissionId {
    let view = rig.app().view().unwrap();
    let of = view.missions_on(board).iter().find(|m| m.title == PLANNING);
    of.unwrap().id
}

#[test]
fn a_folded_mission_keeps_what_it_waits_for() {
    let (mut rig, at) = rig(|app| open(app, Some(PLANNED)));
    assert!(rig.rt.find("approve").is_some());
    press(&mut rig, "mission-fold");
    assert!(subject::panel(rig.app(), at.0).mission_collapsed);
    assert!(rig.rt.find("approve").is_none());
    press(&mut rig, "review-plan");
    assert!(rig.rt.find("approve").is_some());
}

#[test]
fn each_question_of_a_mission_keeps_its_own_answer() {
    let (mut rig, (board, _)) = rig(|app| open(app, None));
    let at = (board, planning(&rig, board));
    let question = mission(&rig, at).questions[0].id;
    let field = rig.rt.elements().into_iter().filter_map(|e| e.key);
    let mut field = field.filter(|key| key.starts_with("field-"));
    let field = field.next_back().expect("the board's own tab asks it too");
    rig.click(&field);
    rig.rt.paste("Ask, and keep both");
    rig.frames();
    rig.key(Key::Enter, NONE);
    let after = mission(&rig, at);
    assert!(after.questions.iter().all(|q| q.id != question));
    let decided = after.decisions.last().unwrap();
    assert_eq!(decided.answer, "Ask, and keep both");
    was_withheld(&mut rig, "");
}

/// Every control in the scene has a name, and Tab gets to it. A test for each, so that they run at the same time.
fn reaches(scene: &str) {
    let set = scenes::ALL.iter().find(|(name, _)| *name == scene);
    let mut rig = Rig::new();
    rig.update(|app, _| set.unwrap().1(app));
    rig.frames();
    let visited = tab_reaches_everything(&mut rig);
    assert!(!visited.is_empty());
}

macro_rules! reached_with_tab {
    ($($name:ident => $scene:literal);+ $(;)?) => {
        $(#[test]
        fn $name() {
            reaches($scene);
        })+
    };
}

reached_with_tab! {
    tab_reaches_the_boards_own_tab => "missions/board";
    tab_reaches_what_a_mission_asks => "missions/details";
    tab_reaches_a_folded_mission => "missions/folded";
    tab_reaches_a_plan_to_approve => "missions/awaits-review";
    tab_reaches_an_amendment => "missions/amendment";
    tab_reaches_the_closing_checks => "missions/checks";
    tab_reaches_the_message_board => "missions/crew";
    tab_reaches_what_is_asked_first => "missions/cancel";
}

#[test]
fn a_popover_opens_and_closes_with_the_keyboard() {
    let (mut rig, _) = rig(building);
    let stage = mission(&rig, {
        let on = subject::panel(rig.app(), rig.board("Trailhead"));
        (rig.board("Trailhead"), on.mission.unwrap())
    })
    .stages[0]
        .id;
    press(&mut rig, &format!("proof-{stage}-button"));
    assert!(has(&rig, "Made a share link for Eagle Peak"));
    rig.key(Key::Escape, NONE);
    assert_eq!(rig.app().missions().unwrap().peek, None);
}
