//! One mission from proposal to done through [`step`] alone, and what each phase refuses.
//!
//! [`step`]: super::super::step::step

use super::super::MissionPhase::{
    self, Approve, Build, Cancelled, Checks, Done, Planning, Proposed,
};
use super::super::checks::RunBy;
use super::super::phase::MissionAutonomy;
use super::super::review::ReviewDraft;
use super::super::step::{Effect, MissionEvent};
use super::world::{World, dag_stages, has, numbered, plan, report};
use crate::card::agent::AgentStatus;
use crate::pr::PrState;

const START: MissionEvent = MissionEvent::PlanningStarted {
    autonomy: MissionAutonomy::RunToEnd,
};

const APPROVE: MissionEvent = MissionEvent::Approved { skip_review: false };

fn pass(check: &str) -> MissionEvent {
    report(RunBy::Minion, check, "pass", "Fine", &[])
}

#[test]
fn a_mission_goes_from_proposal_to_done() {
    let mut w = World::planning(true);
    w.m.phase = Proposed;
    w.run(START).unwrap();
    assert_eq!(w.m.phase, Planning);
    w.run(MissionEvent::PlanSubmitted(plan(dag_stages())))
        .unwrap();
    assert_eq!(w.m.phase, Approve);
    assert!(
        !w.refused(APPROVE).is_empty(),
        "the minion hasn't reviewed it"
    );
    let review = ReviewDraft::flat(RunBy::Minion, "pass", "Good");
    w.run(MissionEvent::ReviewRecorded(review)).unwrap();
    w.run(APPROVE).unwrap();
    assert_eq!((w.m.phase, w.cards.len()), (Build, 5));

    for wave in [vec![0], vec![1, 2], vec![3], vec![4]] {
        for i in &wave {
            let card = w.card(*i).id;
            let worktree = Some(true);
            w.run(MissionEvent::StageStarting { card, worktree })
                .unwrap();
            assert_eq!(w.started.pop(), Some(card));
            w.agent(*i, Some(AgentStatus::Running));
        }
        for i in wave {
            let id = w.m.stages[i].id;
            let early = w.refused(MissionEvent::StageMerged(id));
            assert_eq!(early, format!("S{} isn't there yet.", i + 1));
            w.pr(i, PrState::Open);
            w.run(MissionEvent::PrUp(id)).unwrap();
            w.pr(i, PrState::Merged);
            w.run(MissionEvent::StageMerged(id)).unwrap();
        }
    }
    assert_eq!(w.m.phase, Checks);
    w.run(pass("bugs")).unwrap();
    assert_eq!(w.m.phase, Checks);
    w.run(pass("performance")).unwrap();
    assert_eq!(w.m.phase, Done);
}

#[test]
fn a_stage_cant_start_before_what_it_builds_on() {
    let mut w = World::building_dag(MissionAutonomy::RunToEnd);
    let card = w.card(4).id;
    let start = MissionEvent::StageStarting {
        card,
        worktree: None,
    };
    has(&w.refused(start), &["S5 \"Integration polish\"", "S2"]);
}

#[test]
fn each_phase_takes_only_its_own_events() {
    let events = |w: &World| {
        let mut all = vec![
            (START, vec![Proposed]),
            (MissionEvent::Cancelled, vec![Proposed]),
            (
                MissionEvent::PlanSubmitted(plan(numbered(2))),
                vec![Planning, Approve],
            ),
            (MissionEvent::Approved { skip_review: true }, vec![Approve]),
            (MissionEvent::SentBack { note: None }, vec![Approve]),
            (pass("bugs"), vec![Checks]),
            (MissionEvent::ChecksRerun, vec![Checks]),
        ];
        if let Some(card) = w.m.stages[0].card_id {
            let worktree = None;
            all.push((MissionEvent::StageStarting { card, worktree }, vec![Build]));
        }
        all
    };
    for phase in MissionPhase::ALL {
        let world = || {
            let mut w = World::building(MissionAutonomy::RunToEnd);
            w.m.phase = *phase;
            // Nothing runs again before it was asked for.
            w.m.check_requested_at = Some(w.now);
            if matches!(phase, Planning | Approve) {
                w.m.original_plan_digest = None;
            }
            w
        };
        for nth in 0.. {
            let mut w = world();
            let Some((event, takes)) = events(&w).into_iter().nth(nth) else {
                break;
            };
            let taken = w.step(event.clone()).is_ok();
            assert_eq!(taken, takes.contains(phase), "{event:?} in {phase:?}");
        }
    }
}

#[test]
fn a_cancelled_mission_starts_nothing() {
    let mut w = World::planning(false);
    w.m.phase = Proposed;
    let effects = w.step(MissionEvent::Cancelled).unwrap();
    assert!(matches!(effects[..], [Effect::NotifyMate { .. }]));
    assert_eq!(w.m.phase, Cancelled);
    has(&w.refused(START), &["Offline mode"]);
}
