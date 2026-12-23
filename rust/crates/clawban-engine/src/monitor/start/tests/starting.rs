//! Starting agents.

use std::sync::Arc;

use clawban_domain::agent_runtime::{RexCli, RuntimeError, StartIn};
use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::workspace::{
    ByRole, OptionSelection, OptionValue, RexCliChoice, ThreadModel,
};
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{CardId, MissionId, StageId};
use clawban_domain::mission::plan::MissionStage;
use clawban_domain::mission::strings::refusals::StartRefusal;
use clawban_domain::pr::PrState;

use crate::command::{BoardCommand, BoardField, CardCommand, SettingsCommand};
use crate::monitor::fakes::Watch;
use crate::monitor::start::{StartError, StartOptions, branch};
use crate::outbound::{Answer, Outbound};
use crate::testing::{issue, pr};

fn usual() -> StartOptions {
    StartOptions::default()
}

fn model(name: &str) -> ThreadModel {
    ThreadModel {
        provider: "codex".to_owned(),
        model: name.to_owned(),
    }
}

/// A card in To Do on a board that uses T3.
fn a_card(watch: &Watch) -> CardId {
    watch.add(watch.t3_board(), ColumnRole::Todo, "Do it")
}

fn branches(watch: &Watch) -> Vec<String> {
    let starts = watch.hands.starts.lock().unwrap();
    starts.iter().filter_map(|s| s.branch.clone()).collect()
}

// AgentNotificationTests

#[test]
fn a_start_is_refused_while_the_agent_works_or_is_starting() {
    let watch = Watch::new();
    let card = a_card(&watch);
    watch.eyes.status("new-1", AgentStatus::Running);
    let monitor = Arc::downgrade(&watch.monitor);
    let refused = Arc::new(std::sync::Mutex::new(String::new()));
    let note = refused.clone();
    *watch.hands.on_start.lock().unwrap() = Some(Box::new(move || {
        let monitor = monitor.upgrade().unwrap();
        assert_eq!(monitor.starting(), [card]);
        let again = monitor.start_agent(card, &usual()).unwrap_err();
        *note.lock().unwrap() = again.to_string();
    }));
    watch.monitor.start_agent(card, &usual()).unwrap();
    assert_eq!(
        *refused.lock().unwrap(),
        "This card's agent is already starting; open it in T3 once it's up."
    );
    assert_eq!(watch.monitor.starting(), []);

    let running = watch.monitor.start_agent(card, &usual()).unwrap_err();
    let words = "This card's agent is already running; open it in T3.";
    assert_eq!(running.to_string(), words);
    watch.eyes.status("new-1", AgentStatus::Waiting);
    watch.monitor.refresh(card);
    let waiting = watch.monitor.start_agent(card, &usual()).unwrap_err();
    assert!(matches!(waiting, StartError::AlreadyRunning(_)));
    assert_eq!(watch.hands.starts.lock().unwrap().len(), 1);

    watch.eyes.status("new-1", AgentStatus::Completed);
    watch.monitor.refresh(card);
    *watch.hands.on_start.lock().unwrap() = None;
    watch.monitor.start_agent(card, &usual()).unwrap();
    assert_eq!(watch.agent(card).thread_id.as_str(), "new-2");
}

#[test]
fn a_new_agent_moves_its_card_and_its_start_is_no_news() {
    let watch = Watch::new();
    let card = a_card(&watch);
    let board = watch.card(card).board_id;
    watch.set_captain(board, "captain-1");
    watch.eyes.status("new-1", AgentStatus::Starting);
    let (answer, _) = watch.monitor.start_agent(card, &usual()).unwrap();
    assert_eq!(answer, Answer::Done(()));
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    let agent = watch.agent(card);
    assert_eq!(agent.launched_by_clawban, Some(true));
    assert_eq!(agent.started_at, watch.engine.now());
    let is_told = || watch.tools.mail.lock().outbox.has_pending();
    assert!(!is_told(), "the captain isn't told of what Clawban did");

    // But how it ends is, though nobody saw it before.
    watch.eyes.status("new-1", AgentStatus::Completed);
    watch.monitor.refresh(card);
    assert!(is_told());
}

#[test]
fn a_hands_off_card_stays_where_it_is() {
    let watch = Watch::new();
    let card = a_card(&watch);
    watch.run(CardCommand::SetHandsOff(card, true));
    watch.eyes.status("new-1", AgentStatus::Starting);
    watch.monitor.start_agent(card, &usual()).unwrap();
    assert_eq!(watch.role(card), ColumnRole::Todo);
}

#[test]
fn a_dry_run_starts_nothing() {
    let watch = Watch::new();
    let card = a_card(&watch);
    let mut tools = watch.tools.clone();
    tools.out = Outbound::dry_run(watch.engine.ports().clock.clone());
    let monitor = crate::monitor::Monitor::new(tools.clone());
    let (answer, _) = monitor.start_agent(card, &usual()).unwrap();
    assert_eq!(answer, Answer::DryRun);
    assert_eq!(tools.out.entries().len(), 1);
    assert!(watch.card(card).agent.is_none());
    assert_eq!(watch.role(card), ColumnRole::Todo);
    assert!(watch.hands.take().is_empty());
}

#[test]
fn a_board_without_a_project_starts_nothing() {
    let watch = Watch::new();
    let board = watch.project("Loose");
    let card = watch.add(board, ColumnRole::Todo, "Do it");
    let error = watch.monitor.start_agent(card, &usual()).unwrap_err();
    assert!(matches!(error, StartError::NowhereToWork));
}

// ThreadTitleTests

#[test]
fn a_thread_is_titled_after_its_board_and_card() {
    let watch = Watch::new();
    let board = watch.t3_board();
    let card = watch.add(board, ColumnRole::Todo, "Do it");
    watch.monitor.start_agent(card, &usual()).unwrap();
    let start = watch.hands.starts.lock().unwrap()[0].clone();
    assert_eq!(start.title.as_deref(), Some("[🦞 Work] Do it"));
    let StartIn::T3 { project, .. } = start.start_in else {
        panic!("it starts in T3")
    };
    assert_eq!(project.as_str(), "p-1");
    assert_eq!(watch.agent(card).title_prefixed, Some(true));
    assert_eq!(watch.card(card).title, "Do it");
    assert_eq!(watch.hands.take().len(), 1, "nothing is renamed");
}

#[test]
fn an_agent_gets_the_given_model_or_the_boards() {
    let watch = Watch::new();
    let board = watch.t3_board();
    let models = ByRole {
        agent: Some(model("boards")),
        ..ByRole::default()
    };
    watch.run(BoardCommand::Edit(board, BoardField::Models(Some(models))));
    let one = watch.add(board, ColumnRole::Todo, "One");
    let two = watch.add(board, ColumnRole::Todo, "Two");
    watch.monitor.start_agent(one, &usual()).unwrap();
    let given = StartOptions {
        model: Some(model("given")),
        options: vec![
            OptionSelection {
                id: "effort".to_owned(),
                value: OptionValue::Choice("high".to_owned()),
            },
            OptionSelection {
                id: "thinking".to_owned(),
                value: OptionValue::Switch(false),
            },
        ],
        ..usual()
    };
    watch.monitor.start_agent(two, &given).unwrap();
    let starts = watch.hands.starts.lock().unwrap();
    let models = starts.iter().map(|start| match &start.start_in {
        StartIn::T3 { model, .. } => model.clone().unwrap().model,
        StartIn::Rex { .. } => panic!("it starts in T3"),
    });
    assert_eq!(models.collect::<Vec<_>>(), ["boards", "given"]);
    let options = starts.iter().map(|start| match &start.start_in {
        StartIn::T3 { options, .. } => options.clone(),
        StartIn::Rex { .. } => panic!("it starts in T3"),
    });
    assert_eq!(options.collect::<Vec<_>>(), [vec![], given.options]);
}

#[test]
fn a_worktree_starts_from_the_missions_branch_or_the_boards() {
    let watch = Watch::new();
    let board = watch.t3_board();
    let staged = watch.propose(board, "Land staged PRs on one branch");
    let plain = watch.propose(board, "No branch of its own");
    watch.put(|work| {
        let missions = work.missions.get_mut(&board).unwrap().edit();
        let staged = missions.iter_mut().find(|m| m.id == staged).unwrap();
        staged.base_branch = Some("feat/learnings".to_owned());
    });
    let card = |title: &str, mission: Option<MissionId>| {
        let id = watch.add(board, ColumnRole::Todo, title);
        watch.put(|work| {
            work.cards
                .edit(id, |card| card.mission_id = mission)
                .unwrap()
        });
        id
    };
    let in_worktree = StartOptions {
        worktree: Some(true),
        ..usual()
    };
    for (title, mission) in [("S2", Some(staged)), ("Other", Some(plain)), ("None", None)] {
        let card = card(title, mission);
        watch.monitor.start_agent(card, &in_worktree).unwrap();
    }
    let bases = || {
        let starts = watch.hands.starts.lock().unwrap();
        let bases = starts.iter().map(|s| s.base_branch.clone());
        bases.collect::<Vec<_>>()
    };
    let expected = ["feat/learnings", "main", "main"].map(|b| Some(b.to_owned()));
    assert_eq!(bases(), expected);

    let in_place = card("In place", Some(staged));
    let options = StartOptions {
        worktree: Some(false),
        ..usual()
    };
    watch.monitor.start_agent(in_place, &options).unwrap();
    assert_eq!(bases()[3], None, "it has no worktree to start anywhere");
}

#[test]
fn a_folder_without_git_gets_no_worktree() {
    let watch = Watch::new();
    let card = a_card(&watch);
    watch.eyes.no_repos();
    let options = StartOptions {
        worktree: Some(true),
        ..usual()
    };
    watch.monitor.start_agent(card, &options).unwrap();
    let starts = watch.hands.starts.lock().unwrap();
    assert!(!starts[0].use_worktree && starts[0].branch.is_none());
}

#[test]
fn a_taken_branch_is_left_alone_and_the_next_name_is_used() {
    let watch = Watch::new();
    let board = watch.linear("Eng", "t", None);
    watch.use_t3(board);
    let title = "FRN-8765: Editing a recurring shift with a break";
    let mut issue = issue(1, title);
    "FRN-8765".clone_into(&mut issue.identifier);
    let import = CardCommand::ImportIssue {
        board,
        issue: Box::new(issue),
        column: None,
    };
    let card = watch.run(import).made.card().unwrap();
    let own = "clawban/frn-8765-frn-8765-editing-a-recurring-shift-with-";
    let base = own.trim_end_matches('-');
    *watch.hands.taken_branches.lock().unwrap() = vec![own.to_owned(), format!("{base}-2")];
    watch.monitor.start_agent(card, &usual()).unwrap();
    let tried = [own.to_owned(), format!("{base}-2"), format!("{base}-3")];
    assert_eq!(branches(&watch), tried);
    let starts = watch.hands.starts.lock().unwrap().clone();
    assert!(starts.iter().all(|s| s.prompt == starts[0].prompt));
    assert_eq!(watch.agent(card).thread_id.as_str(), "new-1");
}

#[test]
fn another_error_is_not_tried_again() {
    let watch = Watch::new();
    let card = a_card(&watch);
    let words = "Project \"web-app\" not found.";
    watch.hands.fail(RuntimeError::Failed(words.to_owned()));
    let error = watch.monitor.start_agent(card, &usual()).unwrap_err();
    assert_eq!(error.to_string(), words);
    assert_eq!(watch.hands.take().len(), 1);
    assert!(watch.card(card).agent.is_none());
    assert_eq!(watch.monitor.starting(), []);
}

#[test]
fn a_start_gives_up_when_every_name_is_taken() {
    let watch = Watch::new();
    let card = a_card(&watch);
    let own = branch::name_for(&watch.card(card));
    let names = (1..100).map(|n| branch::attempt(&own, n)).collect();
    *watch.hands.taken_branches.lock().unwrap() = names;
    let error = watch.monitor.start_agent(card, &usual()).unwrap_err();
    assert!(error.to_string().contains("already exists"), "{error}");
    assert_eq!(branches(&watch).len(), branch::MAX_ATTEMPTS as usize);
    assert!(watch.card(card).agent.is_none());
}

// Rex

#[test]
fn a_new_agent_in_rex_keeps_the_pull_requests_and_lets_go_of_the_old_pane() {
    let watch = Watch::new();
    let open = pr(7, PrState::Open);
    let card = watch.with_pane(|agent| {
        agent.status = AgentStatus::Completed;
        agent.pull_requests = vec![open.clone()];
    });
    watch.hands.runs_in_rex();
    let options = StartOptions {
        rex: Some(RexCliChoice {
            cli: RexCli::Codex,
            model: Some("gpt".to_owned()),
        }),
        ..usual()
    };
    watch.monitor.start_agent(card, &options).unwrap();
    let start = watch.hands.starts.lock().unwrap()[0].clone();
    assert_eq!(start.title.as_deref(), Some(crate::monitor::fakes::PANE));
    let StartIn::Rex { cli, model, .. } = start.start_in else {
        panic!("it starts in Rex")
    };
    assert_eq!((cli, model.as_deref()), (RexCli::Codex, Some("gpt")));
    let agent = watch.agent(card);
    assert_eq!(agent.thread_id.as_str(), "new-1");
    assert_eq!(agent.pull_requests, [open]);
    let calls = watch.hands.take();
    assert!(
        calls.contains(&"let go rex:block:1".to_owned()),
        "{calls:?}"
    );
}

#[test]
fn a_start_in_rex_without_a_cli_takes_the_boards_then_the_users_default_for_cards() {
    let watch = Watch::new();
    let board = watch.project("Rex");
    watch.use_rex(board);
    watch.hands.runs_in_rex();
    let mut rex = watch.engine.settings().rex.clone();
    rex.default_cli.card = RexCli::Codex;
    watch.run(SettingsCommand::Rex(Box::new(rex)));
    let started_with = |title| {
        let card = watch.add(board, ColumnRole::Todo, title);
        watch.monitor.start_agent(card, &usual()).unwrap();
        let start = watch.hands.starts.lock().unwrap().last().cloned();
        let StartIn::Rex { cli, model, .. } = start.unwrap().start_in else {
            panic!("it starts in Rex")
        };
        (cli, model)
    };
    assert_eq!(started_with("One"), (RexCli::Codex, None));

    watch.put(|work| {
        let board = work.boards.get_mut(board).unwrap();
        let choice = RexCliChoice {
            cli: RexCli::Agy,
            model: None,
        };
        let models = &mut board.rex.as_mut().unwrap().models;
        models.get_or_insert_default().agent = Some(choice);
    });
    assert_eq!(started_with("Two"), (RexCli::Agy, None));
}

// MissionTests

#[test]
fn two_stages_that_share_a_folder_dont_start_side_by_side() {
    let watch = Watch::new();
    let board = watch.t3_board();
    let mission = watch.propose(board, "Offline sync");
    let [a, b] = ["S1", "S2"].map(|title| watch.add(board, ColumnRole::Todo, title));
    watch.put(|work| {
        let missions = work.missions.get_mut(&board).unwrap().edit();
        let mission = missions.iter_mut().find(|m| m.id == mission).unwrap();
        let stage = |n: u8, card, scope: &str| {
            let mut stage = MissionStage::new(StageId::from_bytes([n; 16]), scope, "");
            stage.card_id = Some(card);
            stage.deps = Some(vec![]);
            stage.write_scopes = Some(vec![format!("{scope}/**")]);
            stage
        };
        mission.stages = vec![stage(1, a, "a"), stage(2, b, "b")];
    });
    // Only once the folder is looked at is it clear that they would share it.
    watch.eyes.no_repos();
    let monitor = Arc::downgrade(&watch.monitor);
    *watch.hands.on_start.lock().unwrap() = Some(Box::new(move || {
        // The first hasn't a thread yet, and still counts.
        let monitor = monitor.upgrade().unwrap();
        let error = monitor.start_agent(b, &usual()).unwrap_err();
        let is_shared = matches!(
            error,
            StartError::Refused(StartRefusal::SharedFolder { .. })
        );
        assert!(is_shared, "{error}");
    }));
    watch.monitor.start_agent(a, &usual()).unwrap();
    assert_eq!(watch.hands.starts.lock().unwrap().len(), 1);
}
