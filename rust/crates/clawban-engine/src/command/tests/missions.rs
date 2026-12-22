use clawban_domain::board::column::ColumnRole::{Done, Todo};
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::amendment::{AmendmentStatus, MissionAmendment};
use clawban_domain::mission::decisions::QuestionDraft;
use clawban_domain::mission::mates::{MateBrief, MateStart};
use clawban_domain::mission::model::MissionDraft;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::mission::plan::{PlanDraft, StageDraft};
use clawban_domain::mission::proof::ProofDraft;
use clawban_domain::mission::{Effect, MissionEvent, MissionPhase};
use clawban_domain::pr::{PrDetails, PrState};
use clawban_store::settings::MissionSettings;
use clawban_store::settings::ui_state::PanelTab;

use crate::command::{
    CardCommand, CardField, CommandError, Made, MissionCommand, Observed, Outcome, PanelEdit, Seat,
    SettingsCommand, UiCommand,
};
use crate::events::{Change, Errand};
use crate::query::Seen;
use crate::testing::{Rig, agent, pr, step};

/// A brief an agent could work from.
const BRIEF: &str = "**Goal** Store saved trails on the device so they open offline.\n**Context** Mission Offline mode, \
    D1.\n**Steps** 1. Add TrailCache in Sources/Trails/TrailCache.swift. 2. Write each saved trail to it on save. 3. \
    Read from it when the network is down.\n**Done when**\n- [ ] A saved trail opens in airplane mode\n**Verify** Run \
    the app, save a trail, turn on airplane mode, open it.\n**Out of scope** Sync.\n**Proof** Run the app, save a \
    trail, go offline, open it; save a screenshot of the trail open to /tmp/offline.png.";

/// Three stages next to each other.
fn plan() -> PlanDraft {
    let stage = |title: &str| StageDraft {
        title: title.to_owned(),
        brief: BRIEF.to_owned(),
        deps: Some(vec![]),
        write_scopes: Some(vec![format!("Sources/{title}/*.swift")]),
        size: Some("S".to_owned()),
    };
    PlanDraft {
        summary: "Cache first, then the banner.".to_owned(),
        stages: ["Cache", "Banner", "Export"].map(stage).to_vec(),
        agent_defaults: Some(vec!["50 trails".to_owned()]),
        ..PlanDraft::default()
    }
}

fn planning(rig: &Rig, board: BoardId) -> MissionId {
    let mission = rig.propose(board, "Saved trails work offline");
    let autonomy = MissionAutonomy::RunToEnd;
    rig.step(board, mission, MissionEvent::PlanningStarted { autonomy });
    mission
}

/// A mission whose plan was approved, and what approving it came to.
fn building(rig: &Rig, board: BoardId) -> (MissionId, Outcome) {
    let mission = planning(rig, board);
    rig.step(board, mission, MissionEvent::PlanSubmitted(plan()));
    let approved = MissionEvent::Approved { skip_review: true };
    (mission, rig.step(board, mission, approved))
}

fn set_parallel(rig: &Rig, limit: u32) {
    let settings = MissionSettings {
        max_parallel_stages: limit,
    };
    rig.run(SettingsCommand::Missions(Box::new(settings)));
}

fn started(outcome: &Outcome) -> usize {
    let starts = |e: &&Errand| {
        let Errand::Mission { effect, .. } = e else {
            return false;
        };
        matches!(**effect, Effect::StartAgent(_))
    };
    outcome.errands.iter().filter(starts).count()
}

#[test]
fn a_mission_is_proposed_once() {
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    let mission = MissionDraft {
        goal: "Offline mode".to_owned(),
        title: None,
        autonomy: None,
        milestone: None,
    };
    let propose = |mission: &MissionDraft| MissionCommand::Propose {
        board,
        mission: mission.clone(),
    };
    let made = rig.run(propose(&mission));
    assert_eq!(made.changes, [Change::MissionsChanged(board)]);
    let Made::Mission(id) = made.made else {
        panic!("{made:?}");
    };
    assert_eq!(rig.mission(id).phase, MissionPhase::Proposed);
    assert_eq!(rig.run(propose(&mission)).made, Made::MissionThere(id));
    let empty = MissionDraft {
        goal: " ".to_owned(),
        ..mission
    };
    assert!(matches!(
        rig.refuse(propose(&empty)),
        CommandError::Propose(_)
    ));
}

#[test]
fn approving_a_plan_makes_its_cards_and_leaves_the_rest_as_errands() {
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    rig.set_captain(board, "cap");
    let early = step(
        board,
        planning(&rig, board),
        MissionEvent::Approved { skip_review: true },
    );
    assert!(matches!(rig.refuse(early), CommandError::Mission(_)));
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    rig.set_captain(board, "cap");
    let (mission, approved) = building(&rig, board);
    let Made::Cards(cards) = &approved.made else {
        panic!("{:?}", approved.made);
    };
    assert_eq!(cards.len(), 3);
    for card in cards {
        assert_eq!(rig.card(*card).mission_id, Some(mission));
    }
    let after = rig.mission(mission);
    assert_eq!(after.phase, MissionPhase::Build);
    let of_stages: Vec<_> = after.stages.iter().filter_map(|s| s.card_id).collect();
    assert_eq!(&of_stages, cards);
    assert!(!approved.errands.is_empty(), "somebody is told");
    let state = rig.view();
    let state = state.mission_state(mission, rig.seen()).unwrap();
    assert_eq!((state.stages.len(), state.progress.total), (3, 3));
}

#[test]
fn how_many_stages_run_at_once_comes_from_the_settings() {
    let words = |limit| {
        let rig = Rig::new();
        set_parallel(&rig, limit);
        let board = rig.personal("Trailhead");
        rig.set_captain(board, "cap");
        let (_, approved) = building(&rig, board);
        assert_eq!(started(&approved), 0, "the coordinator starts them");
        format!("{:?}", approved.errands)
    };
    let (one, three) = (words(1), words(3));
    assert!(one.contains("up to 1 non-overlapping"), "{one}");
    assert!(three.contains("up to 3 non-overlapping"), "{three}");
}

#[test]
fn a_stage_starts_only_while_there_is_room() {
    let rig = Rig::new();
    set_parallel(&rig, 1);
    let board = rig.personal("Trailhead");
    rig.set_captain(board, "cap");
    let (mission, approved) = building(&rig, board);
    let Made::Cards(cards) = approved.made else {
        panic!("no cards");
    };
    rig.set_agent(cards[0], agent("t-1", AgentStatus::Running));
    let start = |card| {
        let event = MissionEvent::StageStarting {
            card,
            worktree: Some(true),
        };
        step(board, mission, event)
    };
    let refused = rig.refuse(start(cards[1])).to_string();
    assert!(refused.contains("cap (1)"), "{refused}");
    set_parallel(&rig, 2);
    rig.run(start(cards[1]));
}

#[test]
fn what_was_seen_outside_counts() {
    let rig = Rig::new();
    set_parallel(&rig, 1);
    let board = rig.personal("Trailhead");
    rig.set_captain(board, "cap");
    let (mission, approved) = building(&rig, board);
    let Made::Cards(cards) = approved.made else {
        panic!("no cards");
    };
    let event = MissionEvent::StageStarting {
        card: cards[1],
        worktree: Some(true),
    };
    let seen = Observed {
        starting: vec![cards[0]],
        ..Observed::default()
    };
    let refused = rig.refuse(MissionCommand::Step {
        board,
        mission,
        event: Box::new(event),
        seen: Box::new(seen),
    });
    assert!(refused.to_string().contains("cap (1)"), "{refused}");
}

#[test]
fn the_live_mission_and_its_milestone_are_set() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", Some("p"));
    let mission = rig.propose(board, "Offline mode");
    let live = |mission| MissionCommand::SetLive { board, mission };
    rig.run(live(Some(mission)));
    assert_eq!(rig.board(board).live_mission_id, Some(mission));
    rig.run(live(None));
    assert_eq!(rig.board(board).live_mission_id, None);
    let gone = MissionId::from_bytes([1; 16]);
    assert!(matches!(
        rig.refuse(live(Some(gone))),
        CommandError::MissionGone
    ));
    let sync = |on| MissionCommand::SetLinearSync { board, mission, on };
    rig.run(sync(false));
    assert!(!rig.mission(mission).sync_to_linear);
    let on = rig.run(sync(true));
    assert!(rig.mission(mission).sync_to_linear);
    assert_eq!(on.errands, [Errand::PushToLinear(board)]);
}

fn switch(board: BoardId, mission: Option<MissionId>, mate: MateStart) -> MissionCommand {
    MissionCommand::Switch {
        board,
        mission,
        mate,
    }
}

#[test]
fn opening_a_missions_chat_makes_it_live_and_tells_who_has_it() {
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    rig.set_captain(board, "cap");
    let [a, b] = [planning(&rig, board), rig.propose(board, "Search")];
    rig.run(MissionCommand::SetLive {
        board,
        mission: None,
    });
    // Its own mate takes over; if that fails, the captain is told.
    let opened = rig.run(switch(board, Some(a), MateStart::NotTried));
    let [
        Errand::HandOffMission {
            mission,
            otherwise: Some(text),
            ..
        },
    ] = &opened.errands[..]
    else {
        panic!("{:?}", opened.errands);
    };
    assert_eq!(*mission, a);
    assert!(text.starts_with("[Clawban]"), "{text}");
    assert_eq!(
        (rig.board(board).live_mission_id, rig.panel(board).mission),
        (Some(a), Some(a))
    );
    // While one is on its way, the captain has it.
    rig.run(MissionCommand::SetLive {
        board,
        mission: None,
    });
    let opened = rig.run(switch(board, Some(a), MateStart::InFlight));
    assert!(
        matches!(&opened.errands[..], [Errand::TellCaptain { .. }]),
        "{opened:?}"
    );
    let again = rig.run(switch(board, Some(a), MateStart::InFlight));
    assert_eq!((again.changes, again.errands), (vec![], vec![]));
    rig.run(switch(board, Some(b), MateStart::InFlight));
    assert_eq!(rig.panel(board).mission, Some(b));
}

#[test]
fn picking_the_board_chat_clears_the_filter() {
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    let mission = planning(&rig, board);
    rig.run(switch(board, Some(mission), MateStart::NotTried));
    let edit = PanelEdit::FilterBy(Some(mission));
    rig.run(UiCommand::Panel { board, edit });
    rig.run(switch(board, None, MateStart::NotTried));
    let panel = rig.panel(board);
    assert_eq!(
        (panel.filter_mission, panel.mission, panel.tab),
        (None, None, PanelTab::Chat)
    );
    assert_eq!(
        rig.board(board).live_mission_id,
        Some(mission),
        "it stays the live one"
    );
}

#[test]
fn a_mission_without_a_coordinator_wants_a_mate() {
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    let mission = rig.propose(board, "Offline mode");
    let autonomy = MissionAutonomy::PauseEachStage;
    let start = rig.step(board, mission, MissionEvent::PlanningStarted { autonomy });
    let wants = |e: &Errand| {
        let Errand::Mission { effect, .. } = e else {
            return false;
        };
        **effect == Effect::StartMate(MateBrief::Planning)
    };
    assert!(start.errands.iter().any(wants), "{:?}", start.errands);
    assert_eq!(rig.board(board).live_mission_id, Some(mission));
}

// Cancelling, from MissionCancelTests.

const NAMES: [&str; 5] = ["unstarted", "withAgent", "withPR", "handsOff", "done"];

/// A mission with a card for each name, of which cancelling may only ever delete the first, and another mission.
struct Cancelling {
    rig: Rig,
    board: BoardId,
    mission: MissionId,
    other: MissionId,
    cards: [CardId; 5],
}

fn cancelling(phase: MissionPhase, frozen: bool) -> Cancelling {
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    let cards = NAMES.map(|n| rig.add(board, if n == "done" { Done } else { Todo }, n));
    let (mission, _) = building(&rig, board);
    let other = rig.propose(board, "Something else");
    rig.set_agent(cards[1], agent("t-1", AgentStatus::Running));
    let mut finished = agent("t-2", AgentStatus::Completed);
    finished.pull_requests = vec![pr(7, PrState::Open)];
    rig.set_agent(cards[2], finished);
    rig.run(CardCommand::SetHandsOff(cards[3], true));
    let mut work = rig.view().workspace().clone();
    for card in rig.view().all_cards() {
        if cards.contains(&card.id) {
            work.cards.edit(card.id, |c| c.mission_id = Some(mission));
        } else {
            work.cards.remove(card.id);
        }
    }
    for m in work.missions.values_mut().flat_map(|m| m.edit()) {
        if m.id == other {
            m.phase = MissionPhase::Build;
            continue;
        }
        m.phase = phase;
        for (stage, card) in m.stages.iter_mut().zip(cards) {
            stage.card_id = Some(card);
        }
        if frozen {
            m.effective_plan_digest.clone_from(&m.original_plan_digest);
            m.amendments = vec![MissionAmendment {
                seq: 1,
                reason: "r".to_owned(),
                affected_stages: vec!["S1".to_owned()],
                summary: "s".to_owned(),
                status: AmendmentStatus::Pending,
                ..amendment()
            }];
        }
    }
    let rig = Rig::with(work);
    Cancelling {
        rig,
        board,
        mission,
        other,
        cards,
    }
}

fn amendment() -> MissionAmendment {
    serde_json::from_str(
        r#"{"seq":1,"reason":"r","affectedStages":[],"summary":"s","status":"pending","createdAt":"2026-12-10T12:00:00Z"}"#,
    )
    .unwrap()
}

impl Cancelling {
    fn cancel(&self, delete_unstarted: bool) -> Outcome {
        let event = MissionEvent::CancelConfirmed { delete_unstarted };
        self.rig.step(self.board, self.mission, event)
    }
}

#[test]
fn a_mission_is_cancelled_in_every_open_phase_past_proposed() {
    for phase in [
        MissionPhase::Planning,
        MissionPhase::Approve,
        MissionPhase::Build,
        MissionPhase::Checks,
    ] {
        let t = cancelling(phase, false);
        let cancelled = t.cancel(false);
        let after = t.rig.mission(t.mission);
        assert_eq!(after.phase, MissionPhase::Cancelled, "{phase:?}");
        assert!(!after.is_waiting_on_user(), "{phase:?}");
        assert!(!cancelled.errands.is_empty(), "its coordinator hears it");
    }
}

#[test]
fn a_mission_that_ended_is_not_cancelled() {
    let cancel = MissionEvent::CancelConfirmed {
        delete_unstarted: true,
    };
    for phase in [MissionPhase::Done, MissionPhase::Cancelled] {
        let t = cancelling(phase, false);
        let refused = t.rig.refuse(step(t.board, t.mission, cancel.clone()));
        assert!(matches!(refused, CommandError::Mission(_)), "{refused}");
    }
    let t = cancelling(MissionPhase::Build, false);
    let nowhere = step(t.board, MissionId::from_bytes([1; 16]), cancel);
    assert!(matches!(t.rig.refuse(nowhere), CommandError::MissionGone));
}

#[test]
fn cancelling_releases_the_cards_and_clears_what_waits_on_the_user() {
    let t = cancelling(MissionPhase::Build, true);
    t.cancel(false);
    let m = t.rig.mission(t.mission);
    assert!(m.questions.is_empty() && !m.is_waiting_on_user());
    let statuses: Vec<_> = m.amendments.iter().map(|a| a.status).collect();
    assert_eq!(statuses, [AmendmentStatus::Rejected]);
    assert!(m.stages.iter().all(|s| s.card_id.is_none()));
    let view = t.rig.view();
    assert_eq!(view.cards_on(t.board).count(), 5, "nothing is deleted");
    assert!(view.cards_on(t.board).all(|c| c.mission_id.is_none()));
    assert_eq!(t.rig.mission(t.other).phase, MissionPhase::Build);
}

#[test]
fn deleting_the_unstarted_cards_keeps_every_started_one() {
    let t = cancelling(MissionPhase::Build, false);
    t.cancel(true);
    let [unstarted, started @ ..] = t.cards;
    assert!(t.rig.view().card(unstarted).is_none());
    for card in started {
        assert_eq!(t.rig.card(card).mission_id, None);
    }
    let agent = |card| t.rig.card(card).agent.unwrap();
    assert_eq!(
        agent(t.cards[1]).status,
        AgentStatus::Running,
        "agents keep running"
    );
    let open = &agent(t.cards[2]).pull_requests[0];
    assert_eq!(open.state, Some(PrState::Open));
}

#[test]
fn cancelling_clears_the_filter_that_shows_the_mission() {
    let t = cancelling(MissionPhase::Build, false);
    let edit = PanelEdit::FilterBy(Some(t.mission));
    t.rig.run(UiCommand::Panel {
        board: t.board,
        edit,
    });
    t.cancel(false);
    assert_eq!(t.rig.panel(t.board).filter_mission, None);
}

#[test]
fn a_deleted_stage_card_does_not_hold_up_a_change_of_its_brief() {
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    let (mission, approved) = building(&rig, board);
    let Made::Cards(cards) = approved.made else {
        panic!("no cards");
    };
    rig.run(CardCommand::Delete(cards[0]));
    rig.run(CardCommand::Edit(cards[1], vec![CardField::Mission(None)]));
    let view = rig.view();
    let state = view.mission_state(mission, rig.seen()).unwrap();
    assert!(state.stages[0].card.is_none());
    rig.step(board, mission, MissionEvent::BuildPolled);
}

#[test]
fn a_caller_hears_its_own_step_in_the_answer_and_another_mate_as_an_errand() {
    let ask = |by| {
        let rig = Rig::new();
        let board = rig.personal("Trailhead");
        rig.set_captain(board, "cap");
        let mission = planning(&rig, board);
        let question = MissionEvent::DecisionAsked(QuestionDraft {
            question: "Which region?".to_owned(),
            ..QuestionDraft::default()
        });
        rig.step(board, mission, question);
        let question = rig.mission(mission).questions[0].id;
        let answer = MissionEvent::DecisionAnswered {
            question,
            answer: "Here".to_owned(),
        };
        let done = rig.run(MissionCommand::Step {
            board,
            mission,
            event: Box::new(answer),
            seen: Box::new(Observed {
                by,
                ..Observed::default()
            }),
        });
        let tells = |e: &&Errand| matches!(e, Errand::Mission { effect, .. } if matches!(**effect, Effect::NotifyMate { .. }));
        let errands = done.errands.iter().filter(tells).count();
        (done.told.len(), errands)
    };
    assert_eq!(ask(None), (0, 1));
    assert_eq!(ask(Some(Seat::Minion)), (0, 1));
    assert_eq!(ask(Some(Seat::Captain)), (1, 0));
}

#[test]
fn a_stage_has_its_pull_request_and_says_when_its_proof_is_old() {
    let rig = Rig::new();
    let board = rig.personal("Trailhead");
    let (mission, approved) = building(&rig, board);
    let Made::Cards(cards) = approved.made else {
        panic!("no cards");
    };
    let open = pr(7, PrState::Open);
    let mut worker = agent("t-1", AgentStatus::Completed);
    worker.pull_requests = vec![open.clone()];
    rig.set_agent(cards[0], worker);
    let proof = ProofDraft {
        stage: Some("S1".to_owned()),
        proof: "Opened the list and saw it".to_owned(),
        head_sha: Some("4c1d9e2a7b".to_owned()),
        ..ProofDraft::default()
    };
    rig.step(board, mission, MissionEvent::ProofRecorded(proof));

    let view = rig.view();
    let stale_at = |head: &str| {
        let mut pull = PrDetails::open(7, open.url.clone(), "List");
        pull.head_sha = Some(head.to_owned());
        let pulls = [pull];
        let seen = Seen {
            pulls: &pulls,
            ..rig.seen()
        };
        let state = view.mission_state(mission, seen).unwrap();
        assert_eq!(state.stages[0].pull.map(|pull| pull.number), Some(7));
        assert!(state.stages[1].pull.is_none() && state.stages[1].stale.is_none());
        state.stages[0].stale.clone()
    };
    assert_eq!(stale_at("4c1d9e2a7b"), None);
    assert_eq!(stale_at("9f3ab201c4").as_deref(), Some("4c1d9e2 → 9f3ab20"));
}
