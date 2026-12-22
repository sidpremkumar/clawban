//! Cancel mission…, from MissionCancelTests: only cards nothing was started on may go. The engine has the tests that
//! need a store.

use super::super::cancel::{CancelPreview, is_unstarted, message};
use super::super::phase::MissionPhase;
use super::super::step::MissionEvent;
use super::super::strings::planning;
use super::world::{World, mission, question, strings};
use crate::board::column::ColumnRole;
use crate::board::fixtures;
use crate::card::agent::AgentStatus;
use crate::ids::CardId;
use crate::pr::PrState;

/// A mission in Build with a card for each name; cancelling may only ever delete the first.
fn with_cards() -> World {
    let mut w = World::planning(false);
    w.m.phase = MissionPhase::Build;
    w.m.questions = vec![question("Which edit wins?")];
    for title in ["unstarted", "withAgent", "withPR", "handsOff", "done"] {
        let role = match title {
            "done" => ColumnRole::Done,
            _ => ColumnRole::Todo,
        };
        let mut card = fixtures::card_in(&w.board, role, title);
        card.mission_id = Some(w.m.id);
        card.hands_off = title == "handsOff";
        w.cards.push(card);
    }
    w.cards[1].agent = Some(fixtures::agent("t-1", AgentStatus::Running));
    let mut finished = fixtures::agent("t-2", AgentStatus::Completed);
    finished.pull_requests = vec![fixtures::pr(7, Some(PrState::Open))];
    w.cards[2].agent = Some(finished);
    w
}

fn id(w: &World, title: &str) -> CardId {
    w.cards.iter().find(|c| c.title == title).unwrap().id
}

#[test]
fn only_cards_nothing_was_started_on_are_unstarted() {
    let w = with_cards();
    let unstarted: Vec<&str> = w
        .cards
        .iter()
        .filter(|c| is_unstarted(c, &w.board))
        .map(|c| c.title.as_str())
        .collect();
    assert_eq!(unstarted, ["unstarted"]);
    let mut past = w.cards[0].clone();
    past.past_thread_ids = vec!["old-thread".into()];
    assert!(
        !is_unstarted(&past, &w.board),
        "an agent was attached before"
    );
    let mut labelled = w.cards[0].clone();
    labelled.labelled_prs = strings(&["https://github.com/demo/trailhead/pull/1"]);
    assert!(!is_unstarted(&labelled, &w.board), "it had a pull request");
}

#[test]
fn the_preview_counts_running_agents_and_open_prs() {
    let w = with_cards();
    let p = CancelPreview::new(&w.m, &w.cards, &w.board);
    assert_eq!(p.cards.len(), 5);
    assert_eq!(p.unstarted, [id(&w, "unstarted")]);
    assert_eq!(p.running, ["withAgent"]);
    assert_eq!(p.open_prs, 1);
}

#[test]
fn the_preview_uses_the_agent_and_pr_predicates() {
    let mut w = with_cards();
    let mut background = fixtures::agent("t-3", AgentStatus::Completed);
    background.background_work = Some("Watching PR #9".into());
    w.cards[3].agent = Some(background);
    fixtures::edit(&mut w.cards[2], |a| {
        a.pull_requests = vec![
            fixtures::pr(7, Some(PrState::Merged)),
            fixtures::pr(8, Some(PrState::Closed)),
            fixtures::pr(9, Some(PrState::Open)),
        ];
    });
    fixtures::edit(&mut w.cards[1], |a| a.settled = true);
    let p = CancelPreview::new(&w.m, &w.cards, &w.board);
    assert_eq!(
        p.running,
        ["handsOff"],
        "working in the background counts; a settled thread doesn't"
    );
    assert_eq!(p.open_prs, 1);
}

#[test]
fn cancelling_drops_the_stages_cards_and_tells_the_coordinator_what_was_deleted() {
    for (delete_unstarted, says) in [(true, true), (false, false)] {
        let mut w = with_cards();
        w.run(MissionEvent::CancelConfirmed { delete_unstarted })
            .unwrap();
        assert_eq!(w.last().contains("1 unstarted card was deleted"), says);
        assert_eq!(w.m.phase, MissionPhase::Cancelled);
        assert!(w.m.questions.is_empty());
        assert!(w.m.stages.iter().all(|s| s.card_id.is_none()));
        let refusal = w.refused(MissionEvent::CancelConfirmed { delete_unstarted });
        assert!(refusal.contains("can't happen there"), "{refusal}");
    }
}

#[test]
fn the_proposed_path_is_still_not_now() {
    assert_eq!(
        planning::declined(&mission("Offline", "g")),
        "[Clawban] The user said not now to mission \"Offline\". Drop it; don't propose it again unless they ask."
    );
}

#[test]
fn the_cancelled_message_tells_the_mate_to_stop_and_names_running_agents() {
    let mut m = mission("Port to Rune", "g");
    m.phase = MissionPhase::Build;
    let text = message(&m, 12, &strings(&["S2 parser", "S5 views"]));
    assert!(text.starts_with("[Clawban] The user cancelled mission \"Port to Rune\""));
    for part in [
        "start no more agents",
        "don't propose it again unless they ask",
        "12 unstarted cards were deleted",
        "\"S2 parser\", \"S5 views\"",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert!(message(&m, 1, &[]).contains("1 unstarted card was deleted"));
    let quiet = message(&m, 0, &[]);
    assert!(!quiet.contains("deleted"), "{quiet}");
    assert!(!quiet.contains("running agent"), "{quiet}");
}
