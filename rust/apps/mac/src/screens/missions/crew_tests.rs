//! The message board in the whole app: writing to the captain and to a mission's mate, and finding the way there.

use clawban_domain::coordinator::{CrewMember, CrewMessage};
use clawban_domain::ids::BoardId;
use clawban_domain::mission::mates::recipients;
use rune::{Key, Mods};

use super::crew::FIELD;
use super::scenes::{PLANNED, PLANNING, open, posted};
use crate::screens::bridge::act::Sent;
use crate::screens::bridge::tests::has;
use crate::screens::captain::tests::toasts;
use crate::testing::Rig;

/// The box of the captain's chat.
const CHAT: &str = "composer";
const NONE: Mods = Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};

fn board_with_posts() -> (Rig, BoardId) {
    let mut rig = Rig::new();
    let mut at = None;
    rig.update(|app, _| at = posted(app));
    rig.frames();
    (rig, at.unwrap().0)
}

fn posts(rig: &Rig, board: BoardId) -> Vec<CrewMessage> {
    let view = rig.app().view().unwrap();
    view.board(board).unwrap().crew_messages.clone()
}

fn draft(rig: &Rig, board: BoardId) -> String {
    let desk = rig.app().missions().and_then(|m| m.crew.get(&board));
    desk.map(|desk| desk.draft.text.clone()).unwrap_or_default()
}

fn write(rig: &mut Rig, words: &str) {
    rig.click(FIELD);
    rig.rt.paste(words);
    rig.frames();
}

#[test]
fn a_message_stays_on_the_board_and_goes_to_the_captain() {
    let (mut rig, board) = board_with_posts();
    let before = posts(&rig, board).len();
    write(&mut rig, "  Hold the release  ");
    rig.key(Key::Enter, NONE);
    let all = posts(&rig, board);
    assert_eq!(all.len(), before + 1);
    let last = all.last().unwrap();
    assert_eq!(last.text, "Hold the release");
    assert_eq!(last.from, CrewMember::User);
    assert_eq!(last.to, Some(CrewMember::Captain));
    assert_eq!(last.mission_id, None);
    assert_eq!(draft(&rig, board), "");
    let said = toasts(&rig);
    let is_said = said.iter().any(|t| {
        t.contains("Dry run: nothing was sent") && t.contains("your message to the board's captain")
    });
    assert!(is_said, "{said:?}");
}

#[test]
fn a_message_to_a_missions_mate_is_tagged_with_the_mission() {
    let (mut rig, board) = board_with_posts();
    let view = rig.app().view().unwrap();
    let mission = view.missions_on(board).iter().find(|m| m.title == PLANNED);
    let mission = mission.unwrap().id;
    rig.click("crew-to-trigger");
    assert!(has(&rig, "Mission: Trail sharing"));
    rig.click(&format!("crew-to-option-{mission}"));
    write(&mut rig, "Use the short links");
    rig.click("crew-send");
    let last = posts(&rig, board).pop().unwrap();
    assert_eq!(last.to, Some(CrewMember::MissionMate(PLANNED.to_owned())));
    assert_eq!(last.mission_id, Some(mission));
    let said = toasts(&rig);
    assert!(
        said.iter()
            .any(|t| t.contains("the mate of “Trail sharing”")),
        "{said:?}"
    );
}

#[test]
fn a_blank_message_is_neither_kept_nor_sent() {
    let (mut rig, board) = board_with_posts();
    let before = posts(&rig, board);
    write(&mut rig, "   ");
    rig.key(Key::Enter, NONE);
    assert_eq!(posts(&rig, board), before);
    assert!(toasts(&rig).is_empty());
}

#[test]
fn a_message_that_couldnt_be_sent_comes_back_to_the_box() {
    let (mut rig, board) = board_with_posts();
    let view = rig.app().view().unwrap();
    let all = recipients(view.board(board).unwrap(), view.missions_on(board));
    let fail = |rig: &mut Rig, words: &str| {
        let outcome = Sent::Failed("T3 Code isn't running.".to_owned());
        rig.update(|app, tx| app.crew_sent(board, (&all[0], words.to_owned()), outcome, tx));
    };
    fail(&mut rig, "Hold the release");
    assert_eq!(draft(&rig, board), "Hold the release");
    assert!(
        toasts(&rig)
            .iter()
            .any(|t| t.contains("T3 Code isn't running."))
    );
    // What was typed since is not lost to it.
    fail(&mut rig, "Another");
    assert_eq!(draft(&rig, board), "Hold the release");
}

#[test]
fn the_tab_opens_the_message_board_and_another_tab_closes_it() {
    let mut rig = Rig::new();
    let mut at = None;
    rig.update(|app, _| at = open(app, Some(PLANNING)));
    rig.frames();
    let (_, mission) = at.unwrap();
    assert!(rig.rt.find(CHAT).is_some());
    rig.click("tab-crew");
    assert!(has(&rig, "Nothing on the message board yet."));
    assert!(rig.rt.find(CHAT).is_none());
    rig.click(&format!("tab-{mission}"));
    assert!(rig.rt.find(FIELD).is_none());
    assert!(rig.rt.find(CHAT).is_some());
}
