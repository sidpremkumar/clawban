use std::sync::Arc;

use clawban_domain::agent_runtime::{RexCli, RuntimeError};
use clawban_domain::board::Board;
use clawban_domain::board::workspace::{ByRole, RexCliChoice, ThreadModel};
use clawban_domain::ids::{BoardId, MissionId, StageId};
use clawban_domain::mission::mates::MateBrief;
use clawban_domain::mission::model::Mission;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::mission::plan::MissionStage;

use super::*;
use crate::command::{BoardCommand, BoardField, CanvasCommand, SettingsCommand};
use crate::outbound::fakes::FakeHands;
use crate::outbound::{Answer, Outbound};
use crate::testing::{Rig, T0, link, pane};

fn prompt(rig: &Rig, board: BoardId, seat: Seat) -> String {
    let view = rig.view();
    let place = Place::find(&view, board, seat).unwrap();
    place.prompt(&rig.engine, &view, MateBrief::Planning)
}

/// The captain's prompt alone, the captain's beside a minion, and the minion's.
fn prompts(rig: &Rig, board: BoardId) -> [String; 3] {
    let solo = prompt(rig, board, Seat::Captain);
    rig.set_minion(board, "minion-1");
    [
        solo,
        prompt(rig, board, Seat::Captain),
        prompt(rig, board, Seat::Minion),
    ]
}

#[track_caller]
fn has(text: &str, phrases: &[&str]) {
    for phrase in phrases {
        assert!(text.contains(phrase), "missing: {phrase}");
    }
}

#[test]
fn every_prompt_is_filled_in_completely() {
    for is_rex in [false, true] {
        let rig = Rig::new();
        let board = rig.personal("Kitchen");
        if is_rex {
            rig.use_rex(board);
        }
        let mission = rig.propose(board, "New oven");
        let mut all = prompts(&rig, board).to_vec();
        all.push(prompt(&rig, board, Seat::MissionMate(mission)));
        let view = rig.view();
        let place = Place::find(&view, board, Seat::MissionMate(mission)).unwrap();
        all.push(place.prompt(&rig.engine, &view, MateBrief::Handoff));
        for prompt in all {
            assert!(!prompt.contains("{{"), "{prompt}");
            has(&prompt, &["Kitchen", &board.to_string()]);
        }
    }
}

// InboxTests, SubtaskTests and MissionTests

#[test]
fn each_role_knows_its_part_of_the_inbox() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [solo, captain, minion] = prompts(&rig, board);
    has(&captain, &["Inbox triage", "`clawban_inbox_resolve`"]);
    assert!(!captain.contains("[Minion]` messages"));
    has(&minion, &["`[User] Re: …`", "`fyi`"]);
    for prompt in [&solo, &captain] {
        has(prompt, &["**Sketch it; don't write it.**", "`compare`"]);
    }
    assert!(!minion.contains("**Sketch it; don't write it.**"));
}

#[test]
fn whoever_runs_the_agents_knows_of_subtasks() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [solo, captain, minion] = prompts(&rig, board);
    let rule = "never start a T3 agent on the parent";
    has(&solo, &[rule]);
    has(&minion, &[rule]);
    assert!(!captain.contains(rule), "its minion does that");
}

#[test]
fn a_captain_knows_how_missions_run() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let tools = [
        "clawban_start_mission",
        "clawban_submit_plan",
        "clawban_stage_proof",
        "clawban_check_result",
        "has merged",
    ];
    has(&prompt(&rig, board, Seat::Captain), &tools);
}

#[test]
fn whoever_talks_to_the_user_keeps_it_to_two_sentences() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [solo, captain, minion] = prompts(&rig, board);
    let budget = "Two sentences in chat; the structure goes in a sketch.";
    assert!(solo.contains(budget) && captain.contains(budget));
    assert!(!minion.contains(budget));
}

// CanvasOrganizeTests

#[test]
fn version_10_tells_every_role_about_descriptions_and_favorites() {
    use clawban_domain::coordinator::updates::{self, Role};
    for role in [Role::Captain, Role::CaptainWithMinion, Role::Minion] {
        let pending = updates::pending(Some(9), role).into_iter();
        assert_eq!(pending.filter(|e| e.version == 10).count(), 2, "{role:?}");
        let told = updates::message(Some(9), role).unwrap();
        has(&told, &["description", "favorite"]);
    }
}

// MateMinionTests

#[test]
fn each_role_is_told_what_it_is() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [solo, captain, minion] = prompts(&rig, board);
    has(&solo, &["Work like the user's minion"]);
    assert!(!solo.contains("You and your minion"));
    has(&captain, &["You and your minion", "clawban_tell_minion"]);
    has(
        &minion,
        &[
            "You and the captain",
            "Run the board.",
            "`clawban_notify_user` is refused for you",
            "[Clawban]",
        ],
    );
    assert!(!minion.contains("**Ask when you're not sure.**"));
}

#[test]
fn captains_ask_with_a_picker_and_the_minion_never_does() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [solo, captain, minion] = prompts(&rig, board);
    has(
        &solo,
        &["`AskUserQuestion`", "don't add an \"Other\" option"],
    );
    assert!(!solo.contains("put the options and the one you would pick in the message"));
    for prompt in [&solo, &captain] {
        has(prompt, &["Ask with options to pick from"]);
    }
    assert!(!minion.contains("Ask with options to pick from"));
}

#[test]
fn captains_brief_the_user_before_a_question() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [solo, captain, minion] = prompts(&rig, board);
    for prompt in [&solo, &captain] {
        has(
            prompt,
            &[
                "switching in cold",
                "what it's about",
                "what happened",
                "what's at stake",
                "your pick and why",
                "what's waiting",
                "Inbox item from the minion",
            ],
        );
    }
    has(&captain, &["short decision brief first"]);
    assert!(!minion.contains("Brief the user before every decision question"));
}

#[test]
fn captains_put_an_agents_question_to_the_user_and_the_minion_leaves_it_to_them() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [solo, captain, minion] = prompts(&rig, board);
    has(&solo, &["`clawban_answer_agent` {card, answers}"]);
    assert!(!solo.contains("the user answers it themselves in T3"));
    has(
        &captain,
        &[
            "`clawban_answer_agent` {card, answers}",
            "The `[Clawban]` events you do get are a card's agent asking",
        ],
    );
    has(&minion, &["Clawban sends it to the captain"]);
    assert!(!minion.contains("Agents' questions go through you"));
    assert!(!minion.contains("the user answers it in T3 themselves"));
}

#[test]
fn whoever_talks_to_the_user_draws_long_answers() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [solo, captain, minion] = prompts(&rig, board);
    has(&solo, &["`html_render`"]);
    has(&captain, &["`html_render`"]);
    assert!(!minion.contains("`html_render`"));
}

// MateAskedRepliesTests

#[test]
fn both_know_who_an_agents_answer_goes_to() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let [_, captain, minion] = prompts(&rig, board);
    has(
        &captain,
        &["Answers to what you ask agents come back to you"],
    );
    has(
        &minion,
        &["Clawban gives the captain that agent's answer too"],
    );
}

// BoardSignalsTests

#[test]
fn only_who_gets_the_boards_events_is_told_of_them() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let signals = "Clawban also tells you when a PR is approved, gets changes requested";
    let [solo, captain, minion] = prompts(&rig, board);
    has(&solo, &[signals]);
    has(&minion, &[signals]);
    assert!(!captain.contains(signals));
}

// MateInstructionsTests, MateCanvasTests, CanvasTidyTests, BoardMainCanvasTests

#[test]
fn a_captain_asks_when_unsure() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let prompt = prompt(&rig, board, Seat::Captain);
    has(
        &prompt,
        &[
            "Work like the user's minion",
            "Ask when you're not sure",
            "`clawban_notify_user` with kind `question`",
            "turns green and ready for review",
        ],
    );
    assert!(!prompt.contains("Do not change anything until the user asks"));
}

// MateStartupPromptTests

#[test]
fn a_captain_doesnt_open_with_a_question() {
    let rig = Rig::new();
    let board = rig.personal("Due Wed, Dec 16");
    let [solo, captain, _] = prompts(&rig, board);
    for prompt in [solo, captain] {
        has(
            &prompt.to_lowercase(),
            &[
                "don't open with a question",
                "never ask the user whether to create, replace or switch to another board",
            ],
        );
        assert!(!prompt.contains("ask what they want to focus on"));
    }
}

#[test]
fn a_captain_speaks_through_its_canvases_and_tidies_them() {
    let rig = Rig::new();
    let board = rig.personal("B");
    has(
        &prompt(&rig, board, Seat::Captain),
        &[
            "Speak through the canvas",
            "clawban_canvas_publish",
            "Tidy your canvases",
            "sits beside the chat",
        ],
    );
}

// BoardCanvasLinkTests

#[test]
fn linked_canvases_are_named() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let address = "https://studio.vitalize.build/c/c9";
    assert!(!prompt(&rig, board, Seat::Captain).contains(address));
    rig.run(CanvasCommand::Link {
        board,
        canvas: "c9".into(),
        title: Some("Tracker".to_owned()),
    });
    has(&prompt(&rig, board, Seat::Captain), &[address, "Tracker"]);
}

#[test]
fn a_linear_board_is_told_what_syncs_and_which_labels_it_gets() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "ENG", None);
    let labels = vec!["agent".to_owned(), "ui".to_owned()];
    rig.run(BoardCommand::Edit(board, BoardField::PrLabels(labels)));
    let name = link("ENG", None).team_name;
    has(
        &prompt(&rig, board, Seat::Captain),
        &[
            &format!("mirrors Linear ({name}, team ENG)"),
            "the GitHub labels `agent`, `ui` to every PR",
        ],
    );
    let local = rig.personal("Home");
    has(
        &prompt(&rig, local, Seat::Captain),
        &["not synced to Linear"],
    );
}

// MissionTests

#[test]
fn the_chosen_number_of_stages_at_once_is_said_everywhere() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let mut missions = rig.engine.settings().missions;
    missions.max_parallel_stages = 7;
    rig.run(SettingsCommand::Missions(Box::new(missions)));
    let prompt = prompt(&rig, board, Seat::Captain);
    has(
        &prompt,
        &[
            "can run up to 7 in parallel",
            "dispatching up to 7 ready",
            "start up to 7 ready stages",
            "(up to cap 7)",
        ],
    );
    assert!(!prompt.contains("up to 2"));
}

#[test]
fn the_users_instructions_come_last() {
    let mut board = Board::new(BoardId::from_bytes([1; 16]), "B", vec![], T0);
    assert_eq!(prompts::instructions_text("  \n", &board), None);
    board.captain_instructions = Some(" Label PRs. ".to_owned());
    assert_eq!(
        prompts::instructions_text("Be brief.", &board).as_deref(),
        Some("For every board:\nBe brief.\n\nFor this board:\nLabel PRs.")
    );
    let rig = Rig::new();
    let id = rig.personal("B");
    let own = BoardField::CaptainInstructions(Some("Label PRs.".to_owned()));
    rig.run(BoardCommand::Edit(id, own));
    let prompt = prompt(&rig, id, Seat::Captain);
    assert!(prompt.contains("## The user's standing instructions"));
    assert!(prompt.ends_with("For this board:\nLabel PRs."), "{prompt}");
}

// Starting them

fn t3_board(rig: &Rig) -> BoardId {
    let board = rig.project("Trailhead");
    rig.use_t3(board);
    board
}

#[test]
fn a_new_captain_takes_the_seat_and_knows_the_instructions() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    start_captain(&rig.engine, &out, board, None).unwrap();
    assert_eq!(hands.take(), ["start [⚓ captain]: Trailhead"]);
    let captain = rig.board(board).captain.unwrap();
    assert_eq!(captain.thread.thread_id.as_str(), "new-1");
    let current = clawban_domain::coordinator::updates::CURRENT_VERSION;
    assert_eq!(captain.thread.instructions_version, Some(current));
}

#[test]
fn a_board_without_a_project_gets_no_captain() {
    let rig = Rig::new();
    let board = rig.project("Trailhead");
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    let error = start_captain(&rig.engine, &out, board, None).unwrap_err();
    assert!(matches!(error, CrewError::NowhereToWork));
    assert!(hands.take().is_empty());
}

#[test]
fn a_dry_run_seats_nobody() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let out = Outbound::dry_run(rig.fakes.clock.clone());
    let started = start_captain(&rig.engine, &out, board, None).unwrap();
    assert_eq!(started, Answer::DryRun);
    assert_eq!(rig.board(board).captain, None);
    assert_eq!(out.entries().len(), 1);
}

#[test]
fn the_minion_starts_first_so_the_captain_knows_of_it() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    let (captain, trouble) = start_captain_with_minion(&rig.engine, &out, board);
    captain.unwrap();
    assert!(trouble.is_none());
    assert_eq!(
        hands.take(),
        [
            "start [🤖 minion]: Trailhead",
            "start [⚓ captain]: Trailhead"
        ]
    );
    assert!(hands.prompts.lock().unwrap()[1].contains("You and your minion"));
}

#[test]
fn a_minion_that_cant_start_doesnt_keep_the_captain_from_it() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    hands.fail(RuntimeError::Failed("T3 is asleep".to_owned()));
    let (captain, trouble) = start_captain_with_minion(&rig.engine, &out, board);
    captain.unwrap();
    assert!(trouble.unwrap().to_string().contains("T3 is asleep"));
    assert!(rig.board(board).minion.is_none());
    assert!(!hands.prompts.lock().unwrap()[0].contains("You and your minion"));
}

#[test]
fn a_captain_that_runs_is_told_of_its_new_minion() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    rig.set_captain(board, "captain-1");
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    start_minion(&rig.engine, &out, board).unwrap();
    let note = prompts::minion_split_note().to_owned();
    assert_eq!(hands.take_sent(), [("captain-1".to_owned(), note)]);
}

#[test]
fn a_rex_captain_is_let_go_of_only_once_its_successor_runs() {
    let rig = Rig::new();
    let board = rig.project("Trailhead");
    rig.use_rex(board);
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    start_captain(&rig.engine, &out, board, None).unwrap();
    rig.put(|work| {
        let captain = work.boards.get_mut(board).unwrap().captain.as_mut();
        captain.unwrap().thread.rex = Some(pane("block:1"));
    });
    hands.take();
    start_captain(&rig.engine, &out, board, None).unwrap();
    assert_eq!(
        hands.take(),
        ["start [⚓ captain]: Trailhead", "retire new-1"]
    );
}

#[test]
fn a_captain_can_start_in_another_cli_than_the_boards() {
    let rig = Rig::new();
    let board = rig.project("Trailhead");
    rig.use_rex(board);
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    let codex = RexCliChoice {
        cli: RexCli::Codex,
        model: Some("small".to_owned()),
    };
    start_captain(&rig.engine, &out, board, Some(codex.clone())).unwrap();
    start_captain(&rig.engine, &out, board, None).unwrap();
    assert_eq!(*hands.rex_choices.lock().unwrap(), [Some(codex), None]);
    assert_eq!(rig.board(board).rex.unwrap().models, None);
}

#[test]
fn an_emptied_seat_lets_go_of_its_rex_pane_and_leaves_a_t3_thread() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    rig.set_captain(board, "captain-1");
    rig.set_minion(board, "minion-1");
    rig.put(|work| {
        let minion = work.boards.get_mut(board).unwrap().minion.as_mut();
        minion.unwrap().thread.rex = Some(pane("block:1"));
    });
    let empty = |seat| empty_seat(&rig.engine, Some(&out), board, seat).unwrap();
    assert_eq!(empty(Seat::Captain), None);
    assert_eq!(empty(Seat::Minion), Some(Ok(Answer::Done(()))));
    assert_eq!(hands.take(), ["retire minion-1"]);
    let left = rig.board(board);
    assert!(left.captain.is_none() && left.minion.is_none());

    rig.set_captain(board, "captain-2");
    rig.put(|work| {
        let captain = work.boards.get_mut(board).unwrap().captain.as_mut();
        captain.unwrap().thread.rex = Some(pane("block:2"));
    });
    hands.fail(RuntimeError::Failed("Rex is busy".to_owned()));
    assert!(matches!(empty(Seat::Captain), Some(Err(_))));
    assert!(
        rig.board(board).captain.is_none(),
        "off the board all the same"
    );
}

#[test]
fn a_mission_handed_over_is_announced() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    rig.set_captain(board, "captain-1");
    let mission = rig.propose(board, "Offline sync");
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    start_mission_mate(&rig.engine, &out, board, mission, MateBrief::Handoff).unwrap();

    let started: Mission = rig.mission(mission);
    let title = format!("start [⚓ mate]: {} (Trailhead)", started.title);
    assert_eq!(hands.take()[0], title);
    let mate = started.live_mate().unwrap();
    assert_eq!(mate.thread.thread_id.as_str(), "new-1");
    let posts = rig.board(board).crew_messages;
    assert_eq!(posts[0].text, "Mission handed to its own mate.");
    let sent = hands.take_sent();
    assert_eq!(sent[0].0, "captain-1");
    has(
        &sent[0].1,
        &["moved to its own mate", "clawban_tell_mission_mate"],
    );
}

// MateUpdatesTests

#[test]
fn each_coordinator_gets_the_model_the_board_has_for_it() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let model = |provider: &str, model: &str| ThreadModel {
        provider: provider.to_owned(),
        model: model.to_owned(),
    };
    let (big, small) = (model("claudeAgent", "big"), model("codex", "small"));
    let models = ByRole {
        captain: Some(big.clone()),
        minion: Some(small.clone()),
        agent: None,
    };
    rig.run(BoardCommand::Edit(board, BoardField::Models(Some(models))));
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    start_captain_with_minion(&rig.engine, &out, board)
        .0
        .unwrap();
    assert_eq!(*hands.models.lock().unwrap(), [Some(small), Some(big)]);
}

#[test]
fn a_board_keeps_the_minion_it_has() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    rig.set_minion(board, "minion-1");
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    let (captain, trouble) = start_captain_with_minion(&rig.engine, &out, board);
    captain.unwrap();
    assert!(trouble.is_none());
    assert_eq!(hands.take(), ["start [⚓ captain]: Trailhead"]);
    let minion = rig.board(board).minion.unwrap();
    assert_eq!(minion.thread.thread_id.as_str(), "minion-1");
}

#[test]
fn a_minion_stays_when_the_captain_cant_start() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    let failing = Arc::downgrade(&hands);
    // While the minion starts: the next one to start is the captain.
    *hands.on_start.lock().unwrap() = Some(Box::new(move || {
        let hands = failing.upgrade().unwrap();
        hands.fail(RuntimeError::Failed("T3 is asleep".to_owned()));
    }));
    let (captain, trouble) = start_captain_with_minion(&rig.engine, &out, board);
    assert!(captain.unwrap_err().to_string().contains("T3 is asleep"));
    assert!(trouble.is_none());
    let board = rig.board(board);
    assert!(board.minion.is_some() && board.captain.is_none());
}

// MissionMateTests

#[test]
fn a_mission_mate_is_told_of_its_own_mission_and_no_other() {
    for is_rex in [false, true] {
        let rig = Rig::new();
        let board = rig.project("Trailhead");
        if is_rex {
            rig.use_rex(board);
        }
        let mission = rig.propose(board, "Offline mode");
        let other = rig.propose(board, "Faster trail search");
        let prompt = prompt(&rig, board, Seat::MissionMate(mission));
        has(
            &prompt,
            &[
                "Offline mode",
                &format!("clawban://mission/{mission}"),
                "clawban_post_to_board",
                "clawban_mission_ask",
                "never message",
            ],
        );
        for others in ["Faster trail search".to_owned(), other.to_string()] {
            assert!(!prompt.contains(&others), "{others}");
        }
        assert_eq!(prompt.contains("Rex terminal panes"), is_rex);
    }
}

#[test]
fn a_mate_that_takes_over_is_told_where_the_mission_stands() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let id = rig.propose(board, "Offline mode");
    rig.put(|work| {
        let missions = work.missions.get_mut(&board).unwrap().edit();
        let mission = missions.iter_mut().find(|m| m.id == id).unwrap();
        mission.phase = MissionPhase::Build;
        mission.plan = Some("Cache first, then the banner".to_owned());
        mission.canvas_id = Some("canvas-9".into());
        let stage =
            |byte, title: &str| MissionStage::new(StageId::from_bytes([byte; 16]), title, "b");
        mission.stages = vec![stage(1, "Cache"), stage(2, "Banner")];
    });
    let view = rig.view();
    let place = Place::find(&view, board, Seat::MissionMate(id)).unwrap();
    let handoff = place.prompt(&rig.engine, &view, MateBrief::Handoff);
    has(
        &handoff,
        &[
            "taking this mission over",
            "Phase: Build",
            "Cache first, then the banner",
            "S1 Cache",
            "S2 Banner",
            "canvas-9",
        ],
    );
    let planning = place.prompt(&rig.engine, &view, MateBrief::Planning);
    assert!(!planning.contains("taking this mission over"));
}

#[test]
fn a_mission_that_is_gone_gets_no_mate() {
    let rig = Rig::new();
    let board = t3_board(&rig);
    let hands = FakeHands::shared();
    let out = hands.live(rig.fakes.clock.clone());
    let gone = MissionId::from_bytes([1; 16]);
    let started = start_mission_mate(&rig.engine, &out, board, gone, MateBrief::Planning);
    assert!(started.is_err());
    assert!(hands.take().is_empty());
}
