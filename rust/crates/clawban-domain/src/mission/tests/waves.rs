//! From `MissionTests`: waves of parallel stages, one Continue for each, and what may run side by side.

use super::super::dispatch::MaxParallel;
use super::super::notes::waiting_continues;
use super::super::phase::MissionAutonomy;
use super::super::plan::MAX_STAGES;
use super::super::step::MissionEvent;
use super::super::strings::planning;
use super::world::{World, has, strings};
use crate::card::agent::AgentStatus;
use crate::pr::PrState::{Merged, Open};

/// The key of the one Continue the mission waits on.
fn key(w: &World) -> String {
    let missions = [w.m.clone()];
    let site = w.site();
    let asks = waiting_continues(&missions, &site);
    let [ask] = asks.as_slice() else {
        panic!("one Continue: {asks:?}")
    };
    ask.key()
}

#[test]
fn one_continue_lets_the_whole_wave_go_and_refills_places() {
    let mut w = World::building_dag(MissionAutonomy::PauseEachStage);
    w.pr(0, Open);
    let ask = w.ask().unwrap();
    assert_eq!((ask.number, ask.stages.as_slice()), (2, &[1, 2, 3][..]));
    assert_eq!(
        (ask.prerequisites.as_slice(), ask.is_unblocked),
        (&[0][..], false)
    );
    let second = key(&w);
    assert_ne!(second, w.m.id.to_string());

    w.deliver();
    assert_eq!(w.notified.len(), 1);
    has(&w.notified[0].1, &["Wave 2 (S2, S3, S4)"]);

    let press = MissionEvent::ContinuePressed {
        target: Some("W2".to_owned()),
    };
    w.run(press).unwrap();
    let pressed: Vec<bool> =
        w.m.stages
            .iter()
            .map(|s| s.continued_at.is_some())
            .collect();
    assert_eq!(
        pressed,
        [false, true, true, true, false],
        "wave 3 isn't let go"
    );
    assert_eq!(w.ask(), None);

    // One merge note starts two and queues the third.
    w.pr(0, Merged);
    w.deliver();
    has(w.last(), &["S2", "S3", "S4", "no extra Continue"]);

    w.agent(1, Some(AgentStatus::Running));
    w.agent(2, Some(AgentStatus::Running));
    has(&w.start_refusal(3), &["cap (2)"]);

    // S2 merges while S3 still runs: S4 takes its place without another Continue.
    w.pr(1, Merged);
    assert_eq!(w.may_start(3, Some(true)), Ok(()));
    assert_eq!(w.ask(), None);
    let before = w.sent.len();
    w.deliver();
    assert_eq!(w.sent.len(), before + 1);
    has(w.last(), &["S2", "Start S4"]);

    w.pr(2, Open);
    w.pr(3, Open);
    let ask = w.ask().unwrap();
    assert_eq!((ask.number, ask.stages.as_slice()), (3, &[4][..]));
    assert_ne!(key(&w), second);
}

#[test]
fn side_by_side_starts_need_places_worktrees_and_separate_scopes() {
    let mut w = World::building_dag(MissionAutonomy::RunToEnd);
    w.pr(0, Merged);
    let (s2, s3) = (w.card(1).id, w.card(2).id);

    // An agent that is only just being started counts too.
    w.starting = vec![s2, s3];
    has(&w.start_refusal(3), &["cap (2)"]);

    w.starting = vec![s2];
    let shared = w.may_start(2, Some(false)).unwrap_err().to_string();
    has(&shared, &["isolated worktrees"]);
    assert_eq!(w.may_start(2, Some(true)), Ok(()));

    // Unknown scopes run alone.
    w.m.stages[2].write_scopes = None;
    has(&w.start_refusal(2), &["unknown write_scopes"]);
    w.starting.clear();
    assert_eq!(w.may_start(2, Some(true)), Ok(()));

    w.starting = vec![s2];
    w.m.stages[2].write_scopes = Some(strings(&["Sources/Export/*.swift"]));
    has(&w.start_refusal(2), &["overlapping write_scopes"]);
}

#[test]
fn the_limit_is_a_choice_with_a_default_and_a_ceiling() {
    let chosen = |n| MaxParallel::chosen(n).get();
    assert_eq!(
        [chosen(0), chosen(1), chosen(5), chosen(99)],
        [2, 1, 5, MAX_STAGES]
    );
}

#[test]
fn a_higher_limit_starts_more_and_a_lower_one_fewer() {
    let mut w = World::building_dag(MissionAutonomy::RunToEnd);
    w.max_parallel = MaxParallel::chosen(3);
    has(
        &planning::approved(&w.m, &w.cards, w.max_parallel),
        &["up to 3 non-overlapping"],
    );
    w.pr(0, Merged);
    w.deliver();
    has(w.last(), &["Start these 3 non-overlapping stages"]);
    w.starting = vec![w.card(1).id, w.card(2).id];
    assert_eq!(w.may_start(3, Some(true)), Ok(()));

    w.max_parallel = MaxParallel::chosen(1);
    w.starting.truncate(1);
    has(&w.start_refusal(3), &["cap (1)"]);
}
