//! What holds for the state machine whatever happens, in whatever order. The checks keep their own books: what
//! merged, what runs and which checks passed is recorded from the events, not read back off the mission.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use super::super::MissionPhase::{self, Approve, Cancelled, Done, Planning, Proposed};
use super::super::checks::RunBy;
use super::super::decisions::QuestionDraft;
use super::super::dispatch::MaxParallel;
use super::super::phase::MissionAutonomy;
use super::super::plan::{PlanDraft, StageDraft};
use super::super::review::ReviewDraft;
use super::super::step::{Effect, MissionEvent};
use super::world::{World, draft, plan, report, strings};
use crate::card::agent::AgentStatus;
use crate::coordinator::MissionMate;
use crate::pr::PrState;
use crate::time::Span;

const CASES: u32 = 1_500;

/// One thing the user, an agent, GitHub or the app does. Stages are picked modulo how many there are.
#[derive(Clone, Debug)]
enum Op {
    Plan(MissionAutonomy),
    Cancel,
    Mate,
    Submit(PlanDraft),
    Review(bool),
    Approve(bool),
    SendBack,
    Ask,
    Answer,
    Start(usize, Option<bool>),
    /// The agent of a stage that runs puts its pull request up and stops, or goes on working.
    PrUp(usize, bool),
    Merge(usize),
    /// The agent stops without a pull request.
    Stop(usize),
    Poll,
    Continue,
    Check(&'static str, bool),
    Rerun,
    FinishAnyway,
    /// Messages stop or start getting through.
    Failing(bool),
}

/// A plan whose stages depend on earlier ones at random. Some leave out what they write, or share a file.
fn plans() -> impl Strategy<Value = PlanDraft> {
    let stage = (any::<u8>(), 0..8u8);
    let graph = prop::collection::vec(stage, 1..=6).prop_map(|stages| {
        let drafts = stages.iter().enumerate().map(|(i, (deps, writes))| {
            let deps = (0..i).filter(|k| deps & (1 << k) != 0);
            let scope = match writes {
                0 => vec![],
                1 => strings(&["Sources/Shared.swift"]),
                _ => vec![format!("Sources/File{i}.swift")],
            };
            StageDraft {
                deps: Some(deps.map(|k| format!("S{}", k + 1)).collect()),
                write_scopes: Some(scope),
                ..draft(&format!("Stage {}", i + 1))
            }
        });
        plan(drafts.collect())
    });
    let in_order = (1..=4usize).prop_map(|n| plan(super::world::numbered(n)));
    prop_oneof![4 => graph, 1 => in_order]
}

fn autonomies() -> impl Strategy<Value = MissionAutonomy> {
    prop_oneof![
        Just(MissionAutonomy::PauseEachStage),
        Just(MissionAutonomy::RunToEnd)
    ]
}

fn ops() -> impl Strategy<Value = Op> {
    let worktree = prop_oneof![4 => Just(Some(true)), 1 => Just(None), 1 => Just(Some(false))];
    let checks = prop_oneof![Just("bugs"), Just("performance")];
    prop_oneof![
        1 => autonomies().prop_map(Op::Plan),
        1 => Just(Op::Cancel),
        1 => Just(Op::Mate),
        2 => plans().prop_map(Op::Submit),
        1 => any::<bool>().prop_map(Op::Review),
        2 => any::<bool>().prop_map(Op::Approve),
        1 => Just(Op::SendBack),
        1 => Just(Op::Ask),
        3 => Just(Op::Answer),
        12 => (0..6usize, worktree).prop_map(|(i, w)| Op::Start(i, w)),
        6 => (0..6usize, any::<bool>()).prop_map(|(i, stops)| Op::PrUp(i, stops)),
        8 => (0..6usize).prop_map(Op::Merge),
        1 => (0..6usize).prop_map(Op::Stop),
        5 => Just(Op::Poll),
        4 => Just(Op::Continue),
        6 => (checks, prop::bool::weighted(0.7)).prop_map(|(c, pass)| Op::Check(c, pass)),
        1 => Just(Op::Rerun),
        1 => Just(Op::FinishAnyway),
        1 => prop::bool::weighted(0.3).prop_map(Op::Failing),
    ]
}

/// Where a sequence begins: at the proposal, or with a plan approved.
fn worlds() -> impl Strategy<Value = (Option<PlanDraft>, MissionAutonomy, bool)> {
    let approved = prop_oneof![1 => Just(None), 4 => plans().prop_map(Some)];
    (approved, autonomies(), any::<bool>())
}

fn runs() -> impl Strategy<Value = (Start, Vec<Op>)> {
    (worlds(), prop::collection::vec(ops(), 1..120))
}

type Start = (Option<PlanDraft>, MissionAutonomy, bool);

/// The world, and the checks' own record of it.
struct Books {
    w: World,
    /// Stages GitHub says are merged.
    merged: BTreeSet<usize>,
    /// Stages with an agent at work.
    running: BTreeSet<usize>,
    /// The last result of each closing check since they were last asked for.
    results: BTreeMap<&'static str, bool>,
    /// What a sequence got to, so that the checks can't pass by never getting there.
    seen: Seen,
}

#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    started: u32,
    blocked: u32,
    side_by_side: u32,
    done_by_checks: u32,
    done_anyway: u32,
    cancelled: u32,
}

impl Books {
    fn new((approved, autonomy, minion): Start) -> Self {
        let mut w = World::planning(minion);
        w.m.autonomy = autonomy;
        match approved {
            // A plan may be refused, for two stages that write the same file. Then it is still in Plan.
            Some(draft) => {
                if w.run(MissionEvent::PlanSubmitted(draft)).is_ok() {
                    w.run(MissionEvent::Approved { skip_review: true }).unwrap();
                }
            }
            None => w.m.phase = Proposed,
        }
        Self {
            w,
            merged: BTreeSet::new(),
            running: BTreeSet::new(),
            results: BTreeMap::new(),
            seen: Seen::default(),
        }
    }

    /// The stages a stage waits for: those it names, else all before it when nothing says otherwise.
    fn waits_for(&self, stage: usize) -> Vec<usize> {
        let stages = &self.w.m.stages;
        match &stages[stage].deps {
            Some(deps) => {
                let place = |id| stages.iter().position(|s| s.id == id).unwrap();
                deps.iter().map(|id| place(*id)).collect()
            }
            None => (0..stage).collect(),
        }
    }

    fn event(&self, op: Op) -> Option<MissionEvent> {
        let pick = |i: usize| i.checked_rem(self.w.m.stages.len());
        Some(match op {
            Op::Plan(autonomy) => MissionEvent::PlanningStarted { autonomy },
            Op::Cancel => MissionEvent::Cancelled,
            Op::Mate => MissionEvent::MateStarted {
                mate: MissionMate::new("mm-1", self.w.now),
                brief: super::super::mates::MateBrief::Planning,
            },
            Op::Submit(draft) => MissionEvent::PlanSubmitted(draft),
            Op::Review(pass) => {
                let verdict = if pass { "pass" } else { "concerns" };
                MissionEvent::ReviewRecorded(ReviewDraft::flat(RunBy::Minion, verdict, "Read it"))
            }
            Op::Approve(skip_review) => MissionEvent::Approved { skip_review },
            Op::SendBack => MissionEvent::SentBack { note: None },
            Op::Ask => MissionEvent::DecisionAsked(QuestionDraft {
                question: "Which one?".to_owned(),
                ..QuestionDraft::default()
            }),
            Op::Answer => MissionEvent::DecisionAnswered {
                question: self.w.m.questions.first()?.id,
                answer: "This one".to_owned(),
            },
            Op::Start(i, worktree) => MissionEvent::StageStarting {
                card: self.w.m.stages[pick(i)?].card_id?,
                worktree,
            },
            Op::PrUp(i, _) => MissionEvent::PrUp(self.w.m.stages[pick(i)?].id),
            Op::Merge(i) => MissionEvent::StageMerged(self.w.m.stages[pick(i)?].id),
            Op::Poll | Op::Stop(_) | Op::Failing(_) => MissionEvent::BuildPolled,
            Op::Continue => MissionEvent::ContinuePressed { target: None },
            Op::Check(check, pass) => {
                let result = if pass { "pass" } else { "fail" };
                let findings: &[&str] = if pass { &[] } else { &["S1: slow"] };
                report(RunBy::Minion, check, result, "Ran it", findings)
            }
            Op::Rerun => MissionEvent::ChecksRerun,
            Op::FinishAnyway => MissionEvent::FinishedAnyway,
        })
    }

    /// What the op does outside the mission: agents and pull requests.
    fn happens(&mut self, op: &Op) {
        let count = self.w.m.stages.len();
        match *op {
            Op::PrUp(i, stops) if count > 0 && self.running.contains(&(i % count)) => {
                let status = if stops {
                    AgentStatus::Completed
                } else {
                    AgentStatus::Running
                };
                self.w.pr_with(i % count, PrState::Open, status);
                if stops {
                    self.running.remove(&(i % count));
                }
            }
            Op::Merge(i) if count > 0 && self.has_pull(i % count) => {
                self.w.pr(i % count, PrState::Merged);
                self.merged.insert(i % count);
                self.running.remove(&(i % count));
            }
            Op::Stop(i) if count > 0 && self.running.remove(&(i % count)) => {
                self.w.agent(i % count, None);
            }
            Op::Failing(failing) => self.w.failing = failing,
            _ => {}
        }
        self.w.now = self.w.now + Span::minutes(1);
    }

    fn has_pull(&self, stage: usize) -> bool {
        self.w.m.stages[stage].card_id.is_some()
            && self
                .w
                .card(stage)
                .agent
                .as_ref()
                .is_some_and(|a| !a.pull_requests.is_empty())
    }

    /// Does the op, and checks what must always hold.
    fn take(&mut self, op: Op) -> Result<(), TestCaseError> {
        self.happens(&op);
        let Some(event) = self.event(op.clone()) else {
            return Ok(());
        };
        let before = self.w.m.clone();
        self.w.started.clear();
        let accepted = self.w.run(event).is_ok();
        let after = self.w.m.phase;
        if !accepted {
            prop_assert_eq!(&self.w.m, &before, "refused, so nothing changed");
            if matches!(op, Op::Start(..)) {
                self.seen.blocked += 1;
            }
        }
        if let (Op::Check(check, pass), true) = (&op, accepted) {
            self.results.insert(check, *pass);
        }
        self.check_starts()?;
        self.check_end(&op, before.phase, after)?;
        if after == MissionPhase::Checks && (before.phase != after || matches!(op, Op::Rerun)) {
            self.results.clear();
        }
        Ok(())
    }

    /// A stage starts only once all it waits for has merged, and beside one other at most.
    fn check_starts(&mut self) -> Result<(), TestCaseError> {
        for card in std::mem::take(&mut self.w.started) {
            let position = self.w.m.stages.iter().position(|s| s.card_id == Some(card));
            let stage = position.expect("only stages are started");
            prop_assert_eq!(self.w.m.phase, MissionPhase::Build);
            for before in self.waits_for(stage) {
                prop_assert!(
                    self.merged.contains(&before),
                    "S{} before S{}",
                    stage + 1,
                    before + 1
                );
            }
            if !self.running.insert(stage) || self.merged.contains(&stage) {
                // Started again, on a stage that is already under way.
                self.merged.remove(&stage);
            }
            self.w.agent(stage, Some(AgentStatus::Running));
            self.seen.started += 1;
            self.seen.side_by_side += u32::from(self.running.len() == 2);
        }
        prop_assert!(self.running.len() <= 2, "{:?} run at once", self.running);
        Ok(())
    }

    /// It is done by both checks passing or by the user's word, and what is cancelled stays so.
    fn check_end(
        &mut self,
        op: &Op,
        before: MissionPhase,
        after: MissionPhase,
    ) -> Result<(), TestCaseError> {
        if before == Cancelled || before == Done {
            prop_assert_eq!(after, before, "it is over");
        } else if after == Done {
            let passed = |check| self.results.get(check) == Some(&true);
            let by_checks = passed("bugs") && passed("performance");
            let anyway = matches!(op, Op::FinishAnyway);
            prop_assert!(
                by_checks || anyway,
                "done by {:?} with {:?}",
                op,
                self.results
            );
            self.seen.done_anyway += u32::from(anyway);
            self.seen.done_by_checks += u32::from(!anyway);
        } else if after == Cancelled {
            prop_assert!(matches!(op, Op::Cancel));
            self.seen.cancelled += 1;
        }
        Ok(())
    }
}

fn play(start: Start, ops: Vec<Op>) -> Result<Seen, TestCaseError> {
    let mut books = Books::new(start);
    for op in ops {
        books.take(op)?;
    }
    Ok(books.seen)
}

/// Every rule over the same sequences, and that these get far enough to put the rules to the test.
#[test]
fn the_rules_hold_and_the_sequences_reach_them() {
    let total = RefCell::new(Seen::default());
    let mut runner = proptest::test_runner::TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::with_cases(CASES)
        },
        proptest::test_runner::TestRng::deterministic_rng(
            proptest::test_runner::RngAlgorithm::ChaCha,
        ),
    );
    runner
        .run(&runs(), |(start, ops)| {
            let seen = play(start, ops)?;
            let mut all = total.borrow_mut();
            all.started += seen.started;
            all.blocked += seen.blocked;
            all.side_by_side += seen.side_by_side;
            all.done_by_checks += seen.done_by_checks;
            all.done_anyway += seen.done_anyway;
            all.cancelled += seen.cancelled;
            Ok(())
        })
        .unwrap();
    let all = *total.borrow();
    let least = [
        all.started,
        all.blocked,
        all.side_by_side,
        all.done_by_checks,
        all.done_anyway,
        all.cancelled,
    ];
    assert!(
        least.iter().all(|n| *n >= 20),
        "too few of something: {all:?}"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    /// Done takes both checks passing, or an explicit finish anyway.
    #[test]
    fn done_takes_both_checks_or_the_users_word(
        minion in any::<bool>(),
        ops in prop::collection::vec(
            prop_oneof![
                6 => (prop_oneof![Just("bugs"), Just("performance")], any::<bool>())
                    .prop_map(|(c, pass)| Op::Check(c, pass)),
                1 => Just(Op::Rerun),
                1 => Just(Op::Poll),
                1 => Just(Op::Ask),
                1 => Just(Op::Merge(0)),
                1 => Just(Op::FinishAnyway),
            ],
            1..12,
        ),
    ) {
        let mut books = Books::new((None, MissionAutonomy::RunToEnd, minion));
        books.w = World::checking(minion);
        for op in ops {
            books.take(op)?;
        }
    }

    /// A stage never starts before every stage it depends on has merged.
    #[test]
    fn a_stage_waits_for_what_it_depends_on(
        plan in plans(),
        autonomy in autonomies(),
        ops in prop::collection::vec(build_ops(), 1..60),
    ) {
        play((Some(plan), autonomy, false), ops)?;
    }

    /// No more stages at once than the limit, two by default, also while one has only been asked to start.
    #[test]
    fn never_more_stages_run_than_the_limit(
        count in 3..=8usize,
        chosen in 0..=4usize,
        order in prop::collection::vec((0..8usize, 0..4u8), 1..50),
    ) {
        let stages = (0..count).map(|i| StageDraft {
            deps: Some(vec![]),
            write_scopes: Some(vec![format!("Sources/File{i}.swift")]),
            ..draft(&format!("Stage {i}"))
        });
        let mut w = World::approved(stages.collect(), MissionAutonomy::RunToEnd, false);
        w.max_parallel = MaxParallel::chosen(chosen);
        let max = if chosen == 0 { 2 } else { chosen };
        let mut running = BTreeSet::new();
        for (i, what) in order {
            let i = i % count;
            let card = w.m.stages[i].card_id.unwrap();
            match what {
                // Its thread is there now.
                0 if w.starting.contains(&card) => {
                    w.starting.retain(|c| *c != card);
                    w.agent(i, Some(AgentStatus::Running));
                }
                1 if running.remove(&i) => {
                    w.starting.retain(|c| *c != card);
                    w.pr(i, PrState::Open);
                }
                _ => {
                    let event = MissionEvent::StageStarting { card, worktree: Some(true) };
                    let is_new = !running.contains(&i);
                    match w.step(event) {
                        Ok(effects) => {
                            prop_assert_eq!(effects, vec![Effect::StartAgent(card)]);
                            running.insert(i);
                            if is_new {
                                w.starting.push(card);
                            }
                        }
                        Err(_) => prop_assert!(is_new && running.len() == max),
                    }
                }
            }
            prop_assert!(running.len() <= max, "{:?}", running);
        }
    }

    /// Nothing brings a cancelled mission back, or makes it start anything.
    #[test]
    fn cancelled_is_the_end(minion in any::<bool>(), ops in prop::collection::vec(ops(), 1..60)) {
        let mut books = Books::new((None, MissionAutonomy::RunToEnd, minion));
        books.take(Op::Cancel)?;
        prop_assert_eq!(books.w.m.phase, Cancelled);
        for op in ops {
            books.take(op)?;
            prop_assert_eq!(books.w.m.phase, Cancelled);
        }
        prop_assert!(books.w.cards.is_empty() && books.seen.started == 0);
    }

    /// Whatever happens, planning goes through the user: cards appear only when they approve.
    #[test]
    fn only_an_approval_makes_cards(ops in prop::collection::vec(ops(), 1..60)) {
        let mut books = Books::new((None, MissionAutonomy::PauseEachStage, true));
        for op in ops {
            let (cards, phase) = (books.w.cards.len(), books.w.m.phase);
            let approves = matches!(op, Op::Approve(_));
            books.take(op)?;
            if books.w.cards.len() != cards {
                prop_assert!(approves && phase == Approve);
            }
            if phase == Planning {
                prop_assert_ne!(books.w.m.phase, MissionPhase::Build);
            }
        }
    }
}

/// The part of [`ops`] a build is made of.
fn build_ops() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (0..6usize).prop_map(|i| Op::Start(i, Some(true))),
        3 => (0..6usize, any::<bool>()).prop_map(|(i, stops)| Op::PrUp(i, stops)),
        3 => (0..6usize).prop_map(Op::Merge),
        1 => (0..6usize).prop_map(Op::Stop),
        2 => Just(Op::Poll),
        2 => Just(Op::Continue),
        1 => Just(Op::Ask),
        2 => Just(Op::Answer),
    ]
}
