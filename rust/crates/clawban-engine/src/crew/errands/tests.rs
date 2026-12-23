//! From a mission's step to what coordinators, the user and the runtimes hear of it.

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::coordinator::MissionMate;
use clawban_domain::ids::StageId;
use clawban_domain::mission::decisions::QuestionDraft;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::mission::plan::MissionStage;

use super::*;
use crate::command::{BoardCommand, CardCommand};
use crate::crew::finished::Farewell;
use crate::monitor::fakes::{Watch, completed};
use crate::outbound::Outbound;
use crate::testing::T0;

struct Crew {
    watch: Watch,
    errands: Errands,
    farewell: Farewell,
    dispatcher: Dispatcher,
    board: BoardId,
    mission: MissionId,
}

impl std::ops::Deref for Crew {
    type Target = Watch;
    fn deref(&self) -> &Watch {
        &self.watch
    }
}

impl Crew {
    /// A board in T3 with captain "captain-1", and a mission the user hasn't started.
    fn new() -> Self {
        Self::over(Watch::new())
    }

    fn dry() -> Self {
        let mut watch = Watch::new();
        watch.tools.out = Outbound::dry_run(watch.fakes.clock.clone());
        Self::over(watch)
    }

    fn over(watch: Watch) -> Self {
        let board = watch.t3_board();
        watch.set_captain(board, "captain-1");
        let mission = watch.propose(board, "Offline mode");
        let path = watch.root().path().join("outbox.json");
        let tools = &watch.tools;
        Self {
            errands: Errands::new(tools.clone()),
            farewell: Farewell::new(tools.clone()),
            dispatcher: Dispatcher::new(tools.clone(), path),
            board,
            mission,
            watch,
        }
    }

    fn change(&self, change: impl FnOnce(&mut Mission)) {
        self.put(|work| {
            let missions = work.missions.get_mut(&self.board).unwrap().edit();
            change(missions.iter_mut().find(|m| m.id == self.mission).unwrap());
        });
    }

    /// It is in this phase, with mate "mate-1".
    fn in_phase(&self, phase: MissionPhase) {
        self.change(|m| {
            m.phase = phase;
            m.mate = Some(MissionMate {
                thread: CoordinatorThread::new("mate-1", T0),
                settled: false,
            });
        });
    }

    fn now(&self) -> Mission {
        self.watch.mission(self.mission)
    }

    fn happens(&self, event: MissionEvent) {
        self.step(self.board, self.mission, event);
    }

    /// The user opened the mission's tab.
    fn open_tab(&self) {
        self.run(MissionCommand::Switch {
            board: self.board,
            mission: Some(self.mission),
            mate: self.errands.mate_start(self.mission),
        });
    }

    fn work(&self) {
        self.errands.start(&self.monitor);
        self.errands.send(&self.monitor, &self.dispatcher);
    }

    fn poll(&self) {
        self.errands.poll_builds(&self.monitor);
        self.work();
    }

    /// Who was told something since the last look.
    fn told(&self) -> Vec<String> {
        let sent = self.hands.take_sent().into_iter();
        sent.map(|(to, _)| to).collect()
    }

    fn waits_for(&self, thread: &str) -> bool {
        self.tools.mail.lock().outbox.has_live(&thread.into())
    }
}

fn refusal() -> RuntimeError {
    RuntimeError::Failed("T3 said no".to_owned())
}

fn start_planning() -> MissionEvent {
    let autonomy = MissionAutonomy::PauseEachStage;
    MissionEvent::PlanningStarted { autonomy }
}

fn question() -> MissionEvent {
    MissionEvent::DecisionAsked(QuestionDraft {
        question: "Keep old trails?".to_owned(),
        ..QuestionDraft::default()
    })
}

// Mates

#[test]
fn planning_starts_the_missions_mate_and_tells_it_and_the_captain() {
    let crew = Crew::new();
    crew.happens(start_planning());
    assert_eq!(
        crew.errands.mate_start(crew.mission),
        MateStart::InFlight,
        "from the moment the button was pressed"
    );
    crew.work();
    let mission = crew.now();
    let mate = &mission.live_mate().unwrap().thread;
    assert_eq!(mate.thread_id.as_str(), "new-1");
    assert!(mate.instructions_version.is_some());
    let sent = crew.hands.take_sent();
    assert_eq!(sent[0].0, "new-1");
    assert!(sent[0].1.contains("The user started planning mission"));
    assert_eq!(sent[1].0, "captain-1");
    assert!(sent[1].1.contains("with its own mate"));
    assert_eq!(sent.len(), 2);
    assert_eq!(crew.board(crew.board).crew_messages.len(), 1);
    assert_eq!(crew.errands.mate_start(crew.mission), MateStart::NotTried);
}

#[test]
fn a_captain_keeps_a_mission_whose_mate_cant_start() {
    let crew = Crew::new();
    crew.hands.fail(refusal());
    crew.happens(start_planning());
    crew.work();
    assert_eq!(crew.now().phase, MissionPhase::Planning);
    assert!(crew.now().mate.is_none());
    let sent = crew.hands.take_sent();
    let [(to, text)] = &sent[..] else {
        panic!("{sent:?}");
    };
    assert_eq!(to, "captain-1");
    assert!(text.contains("The user started planning mission"));
    let board = crew.board(crew.board);
    assert!(board.crew_messages.is_empty());
    assert_eq!(board.inbox.len(), 1);
    assert!(board.inbox[0].detail.contains("T3 said no"));
}

#[test]
fn a_captain_keeps_a_mission_whose_mates_start_panics() {
    let crew = Crew::new();
    crew.hands.bug.plant("start");
    crew.happens(start_planning());
    crew.work();
    let start = crew.errands.mate_start(crew.mission);
    assert_eq!(start, MateStart::FailedAt(T0));
    assert_eq!(crew.told(), ["captain-1"]);
    let board = crew.board(crew.board);
    assert!(board.inbox[0].detail.contains(PANICKED));
}

#[test]
fn opening_a_tab_hands_an_older_mission_over_once() {
    let crew = Crew::new();
    crew.open_tab();
    crew.work();
    assert!(crew.now().mate.is_none(), "the user hasn't started it");

    crew.change(|m| m.phase = MissionPhase::Planning);
    let errand = Errand::HandOffMission {
        board: crew.board,
        mission: crew.mission,
        otherwise: None,
    };
    crew.open_tab();
    crew.engine.tell(errand.clone());
    crew.engine.tell(errand.clone());
    crew.work();
    let prompts = crew.hands.prompts.lock().unwrap().clone();
    assert_eq!(prompts.len(), 1, "one start, however many asked");
    assert!(prompts[0].contains("taking this mission over"));
    crew.engine.tell(errand);
    crew.work();
    assert_eq!(crew.hands.prompts.lock().unwrap().len(), 1, "it has one");
}

#[test]
fn a_failed_handover_is_told_once_and_tried_again_after_a_while() {
    let crew = Crew::new();
    crew.change(|m| m.phase = MissionPhase::Planning);
    crew.run(MissionCommand::SetLive {
        board: crew.board,
        mission: None,
    });
    crew.hands.fail(refusal());
    crew.open_tab();
    crew.work();
    assert_eq!(
        crew.errands.mate_start(crew.mission),
        MateStart::FailedAt(T0)
    );
    assert_eq!(crew.told(), ["captain-1"], "it goes on with the mission");
    assert_eq!(crew.board(crew.board).inbox.len(), 1);

    crew.hands.take();
    crew.open_tab();
    crew.work();
    assert!(crew.hands.take().is_empty(), "too soon");

    crew.wait(Span::minutes(5));
    crew.hands.fail(refusal());
    crew.open_tab();
    crew.work();
    assert_eq!(crew.hands.take().len(), 1);
    assert_eq!(crew.board(crew.board).inbox.len(), 1, "told already");

    crew.wait(Span::minutes(5));
    crew.open_tab();
    crew.work();
    assert!(crew.now().live_mate().is_some());
}

/// Something the desk remembers stays while its mission is there, and goes with the mission.
#[track_caller]
fn goes_with_the_mission(crew: &Crew, known: impl Fn(&Desk) -> usize) {
    let count = || {
        crew.errands.tidy();
        known(&crew.errands.desk())
    };
    assert_eq!(count(), 1, "its mission is there");
    crew.run(BoardCommand::Delete(crew.board));
    assert_eq!(count(), 0, "its mission is gone");
}

/// A mission that couldn't get a mate.
fn without_a_mate() -> Crew {
    let crew = Crew::new();
    crew.hands.fail(refusal());
    crew.happens(start_planning());
    crew.work();
    crew
}

#[test]
fn how_starting_a_mate_went_goes_with_its_mission() {
    goes_with_the_mission(&without_a_mate(), |desk| desk.mates.len());
}

#[test]
fn that_a_missing_mate_was_told_goes_with_its_mission() {
    goes_with_the_mission(&without_a_mate(), |desk| desk.told.len());
}

#[test]
fn a_message_a_dry_run_holds_goes_with_its_mission() {
    let crew = Crew::dry();
    built(&crew);
    crew.poll();
    goes_with_the_mission(&crew, |desk| desk.under_way.len());
}

#[test]
fn a_mate_that_comes_too_late_for_its_mission_is_let_go() {
    let crew = Crew::new();
    let (engine, board, mission) = (crew.engine.clone(), crew.board, crew.mission);
    let cancel = move || {
        let event = MissionEvent::CancelConfirmed {
            delete_unstarted: false,
        };
        let cancel = crate::testing::step(board, mission, event);
        engine.apply(cancel).unwrap();
    };
    *crew.hands.on_start.lock().unwrap() = Some(Box::new(cancel));
    crew.happens(start_planning());
    crew.errands.start(&crew.monitor);
    assert_eq!(crew.hands.take()[1..], ["retire new-1"]);
    assert!(crew.now().mate.is_none());
    assert!(crew.board(crew.board).inbox.is_empty(), "nothing is wrong");
}

// Messages

/// The mission is being built, and its one stage's card is done.
fn built(crew: &Crew) {
    let card = crew.add(crew.board, ColumnRole::Done, "Cache");
    crew.in_phase(MissionPhase::Build);
    crew.change(|m| {
        let mut stage = MissionStage::new(StageId::from_bytes([1; 16]), "Cache", "Do it");
        stage.card_id = Some(card);
        m.stages = vec![stage];
    });
}

#[test]
fn build_notes_go_to_the_missions_mate_and_are_repeated_until_they_got_through() {
    let crew = Crew::new();
    built(&crew);
    crew.hands.fail(refusal());
    crew.poll();
    assert!(crew.told().is_empty());
    assert_eq!(crew.now().phase, MissionPhase::Build);
    assert!(!crew.waits_for("mate-1"), "the poll repeats it");

    crew.errands.poll_builds(&crew.monitor);
    crew.errands.poll_builds(&crew.monitor);
    crew.work();
    assert_eq!(crew.told(), ["mate-1"], "once, though two polls asked");
    assert_eq!(crew.now().phase, MissionPhase::Checks);

    // Which asks for the closing checks.
    crew.work();
    assert_eq!(crew.told(), ["mate-1"]);
    assert_eq!(crew.now().check_requested_at, Some(T0));
    crew.poll();
    assert!(crew.told().is_empty());
}

#[test]
fn a_minion_runs_the_checks_where_there_is_one_and_the_captain_without_a_mate() {
    let crew = Crew::new();
    crew.in_phase(MissionPhase::Checks);
    crew.change(|m| m.mate = None);
    crew.hands.fail(refusal());
    crew.poll();
    assert_eq!(crew.now().check_requested_at, None);
    crew.poll();
    assert_eq!(crew.told(), ["captain-1"]);

    crew.set_minion(crew.board, "minion-1");
    crew.happens(MissionEvent::ChecksRerun);
    crew.work();
    let told = crew.told();
    assert!(told.contains(&"minion-1".to_owned()), "{told:?}");
}

#[test]
fn a_finished_boards_missions_are_not_polled() {
    let crew = Crew::new();
    built(&crew);
    crew.put(|work| work.boards.get_mut(crew.board).unwrap().completed_at = Some(T0));
    crew.poll();
    assert!(crew.told().is_empty());
}

#[test]
fn a_message_for_a_mate_that_cant_be_told_goes_to_the_captain() {
    let crew = Crew::new();
    crew.in_phase(MissionPhase::Planning);
    crew.happens(question());
    let id = crew.now().questions[0].id;
    let answer = |answer: &str| MissionEvent::DecisionAnswered {
        question: id,
        answer: answer.to_owned(),
    };
    crew.hands.fail(refusal());
    crew.happens(answer("Yes"));
    crew.work();
    assert_eq!(crew.told(), ["captain-1"]);
    assert!(!crew.waits_for("mate-1"));
}

#[test]
fn what_nobody_can_take_now_waits_in_the_outbox() {
    let crew = Crew::new();
    crew.in_phase(MissionPhase::Planning);
    crew.eyes.connected(false);
    let tell = Errand::TellCaptain {
        board: crew.board,
        text: "The user looks at Offline mode.".to_owned(),
    };
    crew.engine.tell(tell);
    crew.happens(MissionEvent::CancelConfirmed {
        delete_unstarted: false,
    });
    crew.work();
    assert!(crew.hands.take().is_empty(), "nothing was tried");
    assert!(crew.waits_for("captain-1"));

    crew.eyes.connected(true);
    crew.dispatcher.flush();
    assert!(crew.told().contains(&"captain-1".to_owned()));
}

#[test]
fn a_board_without_anybody_to_tell_says_so() {
    let crew = Crew::new();
    crew.put(|work| work.boards.get_mut(crew.board).unwrap().captain = None);
    crew.happens(MissionEvent::Cancelled);
    crew.work();
    let failures = crew.errands.take_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].mission, Some(crew.mission));
    assert!(failures[0].why.contains("no captain"));
    assert!(crew.errands.take_failures().is_empty());
}

#[test]
fn a_request_for_a_review_is_repeated_while_the_plan_waits_for_one() {
    let crew = Crew::new();
    crew.set_minion(crew.board, "minion-1");
    crew.in_phase(MissionPhase::Approve);
    crew.change(|m| m.plan_revision = Some(1));
    let ask = |revision| Errand::Mission {
        board: crew.board,
        mission: crew.mission,
        effect: Box::new(Effect::AskMinionToVet {
            text: "Review the plan.".to_owned(),
            once_told: Box::new(MissionEvent::ReviewRequested {
                revision: Some(revision),
            }),
        }),
    };
    crew.hands.fail(refusal());
    crew.engine.tell(ask(1));
    crew.work();
    crew.work();
    assert_eq!(crew.hands.take().len(), 1, "not at once");
    crew.wait(ASK_AGAIN);
    crew.work();
    assert_eq!(crew.told(), ["minion-1"]);
    assert_eq!(crew.now().review_requested_at, Some(T0 + ASK_AGAIN));

    crew.hands.fail(refusal());
    crew.engine.tell(ask(1));
    crew.work();
    crew.change(|m| m.plan_revision = Some(2));
    crew.wait(ASK_AGAIN);
    crew.work();
    assert!(crew.told().is_empty(), "that plan is gone");

    crew.hands.fail(refusal());
    crew.engine.tell(ask(2));
    crew.work();
    crew.errands.leave();
    assert!(crew.waits_for("minion-1"), "it outlives a quit");
}

#[test]
fn a_message_that_panics_is_due_again_and_the_next_one_goes_out() {
    let crew = Crew::new();
    crew.set_minion(crew.board, "minion-1");
    crew.in_phase(MissionPhase::Approve);
    crew.change(|m| m.plan_revision = Some(1));
    let tell = |effect| {
        crew.engine.tell(Errand::Mission {
            board: crew.board,
            mission: crew.mission,
            effect: Box::new(effect),
        });
    };
    tell(Effect::AskMinionToVet {
        text: "Review the plan.".to_owned(),
        once_told: Box::new(MissionEvent::ReviewRequested { revision: Some(1) }),
    });
    tell(Effect::NotifyCaptain("It has a plan.".to_owned()));
    crew.hands.bug.plant("send minion-1");
    crew.work();
    assert_eq!(crew.told(), ["captain-1"]);
    crew.wait(ASK_AGAIN);
    crew.work();
    assert_eq!(crew.told(), ["minion-1"]);
}

#[test]
fn an_agent_whose_start_panics_is_said_to_have_failed() {
    let crew = Crew::new();
    let card = crew.with_card(ColumnRole::Todo, completed("t-1"));
    crew.run(CardCommand::SetAgent(card, None));
    crew.engine.tell(Errand::Mission {
        board: crew.board,
        mission: crew.mission,
        effect: Box::new(Effect::StartAgent(card)),
    });
    crew.hands.bug.plant("start");
    crew.work();
    let failures = crew.errands.take_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].why, PANICKED);
}

#[test]
fn the_user_hears_of_a_question_with_a_way_to_the_mission() {
    let crew = Crew::new();
    crew.in_phase(MissionPhase::Planning);
    crew.happens(question());
    crew.work();
    let posted = crew.fakes.notifier.posted();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].target, Some(Target::Mission(crew.mission)));
    assert!(posted[0].body.contains("Keep old trails?"));
}

#[test]
fn taking_a_card_from_its_coordinators_takes_back_what_waits_about_it() {
    let crew = Crew::new();
    let card = crew.add(crew.board, ColumnRole::Todo, "Cache");
    let line = Line::about(card, "Its agent finished.");
    let captain = "captain-1".into();
    crew.tools.mail.lock().outbox.queue(&captain, line);
    crew.run(CardCommand::SetHandsOff(card, true));
    crew.work();
    assert!(!crew.waits_for("captain-1"));
}

#[test]
fn an_agent_that_cant_start_is_reported() {
    let crew = Crew::new();
    let card = crew.add(crew.board, ColumnRole::Todo, "Cache");
    let start = Errand::Mission {
        board: crew.board,
        mission: crew.mission,
        effect: Box::new(Effect::StartAgent(card)),
    };
    crew.eyes.status("new-1", AgentStatus::Running);
    crew.engine.tell(start.clone());
    crew.work();
    assert!(crew.card(card).agent.is_some());
    crew.engine.tell(start);
    crew.work();
    let failures = crew.errands.take_failures();
    assert!(failures[0].why.contains("already"), "{failures:?}");
}

#[test]
fn quitting_leaves_what_nobody_was_told_in_the_outbox() {
    let crew = Crew::new();
    crew.happens(MissionEvent::Cancelled);
    crew.errands.leave();
    assert!(crew.waits_for("captain-1"));
    crew.work();
    assert!(crew.told().is_empty());
}

#[test]
fn a_dry_run_writes_each_act_down_once_and_changes_nothing() {
    let crew = Crew::dry();
    built(&crew);
    for _ in 0..3 {
        crew.poll();
    }
    assert_eq!(crew.now().phase, MissionPhase::Build);
    assert_eq!(crew.tools.out.entries().len(), 1);

    crew.change(|m| {
        m.phase = MissionPhase::Planning;
        m.mate = None;
    });
    crew.open_tab();
    crew.work();
    assert!(crew.now().mate.is_none());
    assert!(crew.board(crew.board).inbox.is_empty());
    assert!(crew.hands.take().is_empty());
}

// Finished missions

#[test]
fn a_finished_missions_mate_goes_after_a_while_once_it_has_its_mail() {
    let crew = Crew::new();
    crew.in_phase(MissionPhase::Done);
    crew.change(|m| m.updated_at = T0);
    let mate = "mate-1".into();
    crew.tools
        .mail
        .lock()
        .outbox
        .queue(&mate, Line::new("Mission done."));
    crew.farewell.check();
    assert!(crew.hands.take().is_empty(), "too soon");

    crew.wait(Span::minutes(10));
    crew.hands.fail(refusal());
    crew.dispatcher.flush();
    crew.farewell.check();
    assert_eq!(crew.hands.take(), ["send mate-1"], "its mail waits");

    crew.wait(Span::seconds(30));
    crew.dispatcher.flush();
    crew.hands.take();
    crew.hands.fail(refusal());
    crew.farewell.check();
    assert!(crew.now().live_mate().is_some(), "tried again");
    crew.farewell.check();
    assert_eq!(crew.hands.take(), ["retire mate-1", "retire mate-1"]);
    assert!(crew.now().live_mate().is_none());
    crew.farewell.check();
    assert!(crew.hands.take().is_empty(), "once");
}

#[test]
fn an_open_missions_mate_stays() {
    let crew = Crew::new();
    crew.in_phase(MissionPhase::Checks);
    crew.wait(Span::hours(5));
    crew.farewell.check();
    assert!(crew.hands.take().is_empty());
}

#[test]
fn a_dry_run_lets_a_mate_go_on_paper_once() {
    let crew = Crew::dry();
    crew.in_phase(MissionPhase::Done);
    crew.wait(Span::hours(1));
    crew.farewell.check();
    crew.farewell.check();
    assert_eq!(crew.tools.out.entries().len(), 1);
    assert!(crew.now().live_mate().is_some());
    assert_eq!(crew.farewell.held(), 1);
    crew.run(BoardCommand::Delete(crew.board));
    crew.farewell.check();
    assert_eq!(crew.farewell.held(), 0, "its mission is gone");
}
