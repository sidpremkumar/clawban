use super::messages::*;
use super::review::*;
use super::*;
use crate::board::fixtures::*;
use crate::card::agent::AgentStatus;
use crate::chat::provenance::{Note, NoteKind, Provenance};
use crate::coordinator::updates::{self, CURRENT_VERSION, Role};
use crate::time::Span;

const HOUR: i64 = 3600;

// InboxTests

#[test]
fn notification_only_for_decisions_and_actions_still_open_after_mate_review() {
    let [mut d, mut a, mut f] =
        [InboxKind::Decision, InboxKind::Action, InboxKind::Fyi].map(|kind| item(kind, "x", T0));
    assert!(
        !d.should_notify(after(HOUR), true),
        "never before the captain has received it"
    );
    for i in [&mut d, &mut a, &mut f] {
        i.digested_at = Some(T0);
    }
    assert!(
        !d.should_notify(after(HOUR), true),
        "never while the captain hasn't finished reviewing it"
    );
    for i in [&mut d, &mut a, &mut f] {
        i.reviewed_at = Some(after(60));
    }
    assert!(d.should_notify(after(60), true));
    assert!(a.should_notify(after(60), true));
    assert!(!f.should_notify(after(HOUR), true), "FYIs never notify");
    d.resolved_at = Some(after(60));
    assert!(
        !d.should_notify(after(HOUR), true),
        "settled by the captain"
    );

    let mut alone = item(InboxKind::Decision, "U", T0);
    let due = T0 + NOTIFY_ANYWAY_AFTER;
    assert!(!alone.should_notify(due - Span::seconds(1), false));
    assert!(
        alone.should_notify(due, false),
        "a board with no captain falls back"
    );
    alone.notified_at = Some(due);
    assert!(!alone.should_notify(after(HOUR), false), "only once");
}

#[test]
fn inbox_chat_note() {
    let mut it = item(InboxKind::Decision, "Which DB?", T0);
    it.detail = "Postgres or SQLite".into();
    let text = discuss(&it, None, &fence());
    let note = Note::parse(&text, true).unwrap();
    assert_eq!(note.kind, NoteKind::From(Provenance::Inbox));
    assert_eq!(note.kind.label(), "Inbox");
    assert!(note.body.starts_with("Which DB?"));
    assert!(
        !note.body.contains("brought this from their inbox"),
        "Clawban's hint to the captain is cut"
    );
    assert_eq!(Note::parse("[Inbox] typed by hand", false), None);
    let digest = digest(&[&it], &[], board_id(), &[], false, &fence());
    assert_eq!(
        Note::parse(&digest, true).unwrap().kind,
        NoteKind::From(Provenance::Clawban)
    );
}

#[test]
fn an_inbox_item_from_before_auto_resend_still_decodes() {
    let mut it = item(InboxKind::Decision, "Pick", after(1_000));
    it.digested_at = Some(after(1_010));
    let json = serde_json::to_string(&it).unwrap();
    assert!(!json.contains("autoResentAt"));
    let old: InboxItem = serde_json::from_str(&json).unwrap();
    assert_eq!(old.auto_resent_at, None);
    assert_eq!(old, it);

    let mut marked = it.clone();
    marked.auto_resent_at = Some(after(1_020));
    let json = serde_json::to_string(&marked).unwrap();
    assert!(json.contains("autoResentAt"));
    assert_eq!(serde_json::from_str::<InboxItem>(&json).unwrap(), marked);
    assert_ne!(marked, it);
}

#[test]
fn should_notify_and_inbox_item_needs_user_agree_on_the_captain_review_gate() {
    let mut board = personal_board("B");
    board.captain = captain("m");
    board.minion = minion("n");
    let mut it = item(InboxKind::Decision, "Pick", after(-86_400));
    it.digested_at = Some(after(-86_000));
    assert!(board.captain_reviews_inbox());
    assert!(
        !it.should_notify(T0, board.captain_reviews_inbox()),
        "a day old and unreviewed: still nothing"
    );
    assert!(!board.inbox_item_needs_user(&it));
    assert!(board.is_pending_captain_review(&it));

    it.reviewed_at = Some(T0);
    assert!(it.should_notify(T0, board.captain_reviews_inbox()));
    assert!(board.inbox_item_needs_user(&it));
    assert!(!board.is_pending_captain_review(&it));
}

/// Reviewed by the captain and left for the user.
fn left_for_user(summary: &str) -> InboxItem {
    let mut i = item(InboxKind::Decision, summary, after(-600));
    i.digested_at = Some(after(-600));
    i.reviewed_at = Some(after(-580));
    i.notified_at = Some(after(-580));
    i
}

#[test]
fn watching_nudge_only_raises_the_open_cards_items() {
    let (open, other) = (card_id(), card_id());
    let mut items = ["Pick a DB", "Other ticket", "Board wide"].map(left_for_user);
    items[0].card_id = Some(open);
    items[1].card_id = Some(other);
    assert_eq!(presentable(&items, Some(open), T0), [&items[0]]);
    assert_eq!(presentable(&items, Some(other), T0), [&items[1]]);
    assert!(
        presentable(&items, None, T0).is_empty(),
        "no card open, nothing raised"
    );
}

#[test]
fn no_watching_nudge_right_after_the_user_answered_elsewhere() {
    let mut i = left_for_user("Pick a DB");
    assert!(i.should_present(T0));
    i.user_spoke_at = Some(after(-60));
    assert!(!i.should_present(T0));
    i.user_spoke_at = None;
    i.presented_at = Some(T0);
    assert!(!i.should_present(T0));
}

// AnsweredElsewhereTests
#[test]
fn a_notification_waits_a_while_after_the_user_spoke_elsewhere() {
    let mut i = left_for_user("Pick a DB");
    i.notified_at = None;
    assert!(i.should_notify(T0, true));
    i.user_spoke_at = Some(after(-60));
    assert!(!i.should_notify(T0, true), "their answer gets its chance");
    let later = after(-60) + NOTIFY_ANYWAY_AFTER;
    assert!(i.should_notify(later, true), "not for ever");
}

#[test]
fn v4_entries() {
    const { assert!(CURRENT_VERSION >= 8) };
    let text = |role| {
        let v4: Vec<_> = updates::pending(Some(3), role)
            .into_iter()
            .filter(|e| e.version == 4)
            .collect();
        assert_eq!(v4.len(), 1, "{role:?}");
        v4[0].text()
    };
    const SKETCH: &str = "**Sketch it; don't write it.**";
    assert_eq!(
        text(Role::Captain),
        include_str!("../coordinator/updates/texts/draw_in_chat.md").trim_end()
    );
    assert!(!text(Role::Captain).contains("Inbox triage"));

    let captain = text(Role::CaptainWithMinion);
    for part in ["Inbox triage", "clawban_inbox_resolve", SKETCH] {
        assert!(captain.contains(part), "{part}");
    }
    let minion = text(Role::Minion);
    assert!(minion.contains("You and the captain"));
    assert!(minion.contains("clawban_tell_mate"));
    assert!(!minion.contains("html_render"));
    assert!(!minion.contains("You and your minion"));

    // An adopted captain gets the drawing rule once, in its v4 place.
    for role in [Role::CaptainWithMinion, Role::Captain] {
        assert_eq!(
            updates::message(None, role)
                .unwrap()
                .matches(SKETCH)
                .count(),
            1,
            "{role:?}"
        );
    }
}

#[test]
fn card_is_read_from_a_link_in_the_message() {
    let (id, other) = (card_id(), card_id());
    let mut it = item(InboxKind::Action, "s", T0);
    it.detail = format!("Merge it. Card: clawban://card/{id}");
    assert_eq!(it.linked_card_id(), Some(id));
    it.card_id = Some(other);
    assert_eq!(it.linked_card_id(), Some(other), "an explicit card wins");
    let mut none = item(InboxKind::Fyi, "s", T0);
    none.detail = "no link".into();
    assert_eq!(none.linked_card_id(), None);
}

// The rules behind the deferred monitor tests

#[test]
fn a_captain_has_reviewed_after_a_clean_quiet_run() {
    let mut it = item(InboxKind::Decision, "Pick", T0);
    it.digested_at = Some(T0);
    let ended = |cleanly| {
        Some(LatestRun::Ended {
            at: Some(after(30)),
            cleanly,
        })
    };
    assert!(
        !it.has_captain_reviewed(ended(true), after(40)),
        "a queued turn may be about to start"
    );
    assert!(it.has_captain_reviewed(ended(true), after(45)));
    assert!(!it.has_captain_reviewed(ended(false), after(45)));
    assert!(it.did_captain_run_fail(ended(false)));
    assert!(!it.has_captain_reviewed(Some(LatestRun::Active), after(45)));
    let run = |status| LatestRun::from_status(status, Some(T0), false);
    assert_eq!(run(AgentStatus::Waiting), LatestRun::Active);
    assert_eq!(
        run(AgentStatus::Failed),
        LatestRun::Ended {
            at: Some(T0),
            cleanly: false
        }
    );
}

#[test]
fn notes_that_ride_along_list_open_asks_only() {
    let ask = item(InboxKind::Decision, "Pick a DB", T0);
    let fyi = item(InboxKind::Fyi, "Merged", T0);
    let note = still_open_note(&[&ask, &fyi], &[], &[]);
    assert!(note.starts_with(&format!("\n\n{STILL_OPEN_MARKER}")));
    assert!(
        note.contains("Pick a DB") && !note.contains("Merged"),
        "{note}"
    );
    assert_eq!(still_open_note(&[&fyi], &[], &[]), "");
    assert_eq!(busy_note(&[], &[]), "");
    assert!(answered_elsewhere_hint(&[&ask]).contains(ask.id.as_str()));
    let settled = answer(&ask, "SQLite", Responder::Captain);
    assert!(settled.starts_with("[Captain] Re: Pick a DB — SQLite"));
}

#[test]
fn summaries_drop_the_kind_and_stay_short() {
    assert_eq!(strip_kind_tag("[Decision] Pick a DB"), "Pick a DB");
    let long = summary_from(&"word ".repeat(80));
    assert!(long.chars().count() <= SUMMARY_LIMIT, "{long}");
}
