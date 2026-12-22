use clawban_domain::agent_runtime::{RexAgentRef, RexCli, RuntimeKind, WorktreeKind};
use clawban_domain::board::column::ColumnRole::{Backlog, Done, InProgress, Review, Todo};
use clawban_domain::board::workspace::{RexWorkspace, T3Workspace};
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::card::session::REX_BOARD;
use clawban_domain::card::threads::ThreadSummary;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::pr::PrState;

use crate::command::{
    BoardCommand, BoardField, ColumnsDraft, CommandError, QuickTask, RexSession, SessionCommand,
    SessionOptions, WorksIn,
};
use crate::events::Errand;
use crate::testing::{Rig, T0, agent, pr};

pub(super) fn workspace(project: &str) -> T3Workspace {
    T3Workspace {
        project_id: project.into(),
        project_title: "Trailhead".to_owned(),
        workspace_root: "/tmp/trailhead".to_owned(),
        base_branch: "main".to_owned(),
        auto_move_cards: true,
        move_to_review_on_finish: false,
        project_folder: false,
    }
}

fn task(board: BoardId, prompt: &str) -> QuickTask {
    QuickTask {
        board,
        prompt: prompt.to_owned(),
        works_in: WorksIn::T3(workspace("p-other")),
        options: SessionOptions::default(),
        hands_off: true,
    }
}

fn quick(rig: &Rig, task: QuickTask) -> CardId {
    let made = rig.run(SessionCommand::QuickTask(Box::new(task))).made;
    made.card().unwrap()
}

fn ticket(on: bool) -> SessionOptions {
    SessionOptions {
        create_ticket: Some(on),
        ..SessionOptions::default()
    }
}

fn thread(id: &str) -> ThreadSummary {
    ThreadSummary {
        id: id.into(),
        title: "Fix login".to_owned(),
        status: AgentStatus::Completed,
        link: Some(format!("https://app.t3.codes/threads/{id}")),
        created_at: None,
        updated_at: Some(T0),
        project_id: Some("proj-1".into()),
        pull_requests: vec![],
        settled: false,
        parent: None,
    }
}

fn import(board: BoardId, thread: ThreadSummary, options: SessionOptions) -> SessionCommand {
    SessionCommand::ImportThread {
        thread: Box::new(thread),
        works_in: Some(workspace("proj-1")),
        board,
        options,
        hands_off: true,
    }
}

#[test]
fn a_quick_task_goes_in_progress_and_its_project_is_remembered() {
    let rig = Rig::new();
    let board = rig.project("Q");
    let prompt = "Add dark mode\n\nUse the system appearance.";
    let card = quick(&rig, task(board, prompt));
    let saved = rig.card(card);
    assert_eq!(
        (saved.title.as_str(), saved.notes.as_str()),
        ("Add dark mode", prompt)
    );
    assert_eq!(rig.role(card), InProgress);
    assert_eq!(saved.t3, Some(workspace("p-other")));
    assert!(saved.hands_off && saved.title_follows_thread);
    let last = rig.board(board).last_task_project_id.unwrap();
    assert_eq!(last.as_str(), "p-other");
    let mut shared = task(board, "Other");
    shared.hands_off = false;
    assert!(!rig.card(quick(&rig, shared)).hands_off);
    let empty = SessionCommand::QuickTask(Box::new(task(board, "  \n")));
    assert!(matches!(rig.refuse(empty), CommandError::NoTitle));
}

#[test]
fn a_quick_task_falls_back_to_the_to_do_column_and_takes_a_chosen_one() {
    let rig = Rig::new();
    let columns = [("Backlog", Backlog), ("Next", Todo), ("Later", Todo)];
    let columns = columns.map(|(name, role)| (name.to_owned(), role)).to_vec();
    let board = rig.add_board("NoDoing", ColumnsDraft::These(columns), vec![]);
    let next = rig.board(board).columns[1].id;
    assert_eq!(rig.card(quick(&rig, task(board, "Task"))).column_id, next);
    let mut chosen = task(board, "Task");
    chosen.options.column = Some(rig.column(board, Backlog));
    assert_eq!(rig.role(quick(&rig, chosen)), Backlog);
    let bare = rig.add_board("Bare", ColumnsDraft::These(vec![]), vec![]);
    let refused = rig.refuse(SessionCommand::QuickTask(Box::new(task(bare, "Task"))));
    assert_eq!(refused.to_string(), "Board \"Bare\" has no columns yet.");
}

#[test]
fn a_quick_task_in_rex_remembers_the_repo() {
    let rig = Rig::new();
    let board = rig.project("Q");
    let mut in_rex = task(board, "/plan it");
    in_rex.works_in = WorksIn::Rex(RexWorkspace::new("/tmp/repo"));
    let card = rig.card(quick(&rig, in_rex));
    assert!(card.allow_slash_passthrough && card.t3.is_none());
    assert_eq!(card.rex.unwrap().repo_path, "/tmp/repo");
    let last = rig.board(board).last_task_project_id.unwrap();
    assert_eq!(last.as_str(), "/tmp/repo");
}

#[test]
fn a_sessions_ticket_follows_the_choice_and_then_the_board() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let mut number = 0;
    let mut made = |options: SessionOptions| {
        number += 1;
        let quick = quick(
            &rig,
            QuickTask {
                options,
                ..task(board, "Task")
            },
        );
        let imported = rig.run(import(board, thread(&format!("a-{number}")), options));
        let cards = [quick, imported.made.card().unwrap()].map(|c| rig.card(c));
        assert_eq!(cards[0].local_only, cards[1].local_only);
        for card in &cards {
            assert_ne!(card.local_only, card.dirty);
        }
        !cards[0].local_only
    };
    assert!(made(SessionOptions::default()), "on by default");
    assert!(!made(ticket(false)));
    assert!(
        rig.board(board).create_ticket_for_sessions,
        "a choice isn't remembered by itself"
    );
    let off = BoardField::CreateTicketForSessions(false);
    rig.run(BoardCommand::Edit(board, off));
    assert!(!made(SessionOptions::default()));
    assert!(made(ticket(true)));
}

#[test]
fn an_imported_thread_makes_a_card_that_follows_it() {
    let rig = Rig::new();
    let board = rig.project("Trailhead");
    let mut t = thread("mcp:abc-1");
    t.title = "[🦞 Old board] Fix login".to_owned();
    t.pull_requests = vec![pr(4, PrState::Open)];
    let made = rig.run(import(board, t, SessionOptions::default())).made;
    let card = made.card().unwrap();
    let saved = rig.card(card);
    assert_eq!(
        (saved.title.as_str(), rig.role(card)),
        ("Fix login", Review)
    );
    assert_eq!(saved.t3, Some(workspace("proj-1")));
    assert!(saved.hands_off && saved.title_follows_thread && !saved.dirty);
    assert!(saved.notes.starts_with("Imported from T3"));
    assert!(
        saved
            .notes
            .contains("https://app.t3.codes/threads/mcp:abc-1")
    );
    let agent = saved.agent.unwrap();
    assert_eq!(
        (agent.thread_id.as_str(), agent.title_prefixed),
        ("mcp:abc-1", None)
    );
    assert_eq!(
        agent.thread_title.as_deref(),
        Some("[🦞 Old board] Fix login")
    );
    assert_eq!(agent.pull_requests, [pr(4, PrState::Open)]);
    let mut running = thread("run-1");
    running.title = String::new();
    running.status = AgentStatus::Running;
    let made = rig
        .run(import(board, running, SessionOptions::default()))
        .made;
    let card = made.card().unwrap();
    assert_eq!(rig.role(card), InProgress);
    assert_eq!(rig.card(card).title, "Untitled T3 session");
}

#[test]
fn a_thread_that_someone_has_is_not_imported() {
    let rig = Rig::new();
    let board = rig.project("Trailhead");
    rig.set_captain(board, "mcp:mate-1");
    let plain = SessionOptions::default;
    let refused = rig.refuse(import(board, thread("mate-1"), plain()));
    assert!(refused.to_string().contains("captain"), "{refused}");
    rig.run(import(board, thread("abc-1"), plain()));
    let refused = rig
        .refuse(import(board, thread("mcp:abc-1"), plain()))
        .to_string();
    assert_eq!(
        refused,
        "That thread is already on \"Trailhead\" (card \"Fix login\")."
    );
    let nowhere = BoardId::from_bytes([1; 16]);
    let refused = rig.refuse(import(nowhere, thread("x"), plain()));
    assert!(matches!(refused, CommandError::BoardGone));
    assert_eq!(rig.view().cards_on(board).count(), 1);
}

#[test]
fn a_thread_imported_on_a_linear_board_becomes_an_issue() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let mut t = thread("lin-1");
    t.pull_requests = vec![pr(9, PrState::Open)];
    let made = rig.run(import(board, t, SessionOptions::default()));
    assert_eq!(made.errands, [Errand::PushToLinear(board)]);
    let card = made.made.card().unwrap();
    assert!(rig.card(card).dirty && rig.card(card).linear.is_none());
    assert_eq!(rig.role(card), InProgress, "there is no In Review column");
}

fn session(block: &str) -> RexSession {
    RexSession {
        pane: RexAgentRef {
            agent_id: "given".into(),
            session_id: "session:1".into(),
            window_id: "window:1".into(),
            block_id: block.into(),
            cli: RexCli::Claude,
            model: None,
            worktree_kind: WorktreeKind::Git,
            pane_count: None,
        },
        title: "Explore".to_owned(),
        repo_path: Some(" /tmp/repo ".to_owned()),
        board: None,
        options: SessionOptions::default(),
    }
}

#[test]
fn a_rex_pane_goes_on_a_board_of_its_own_once() {
    let rig = Rig::new();
    let import = |s: RexSession| SessionCommand::ImportRex(Box::new(s));
    let card = rig.run(import(session("block:1"))).made.card().unwrap();
    let saved = rig.card(card);
    let board = rig.board(saved.board_id);
    assert_eq!(
        (board.name.as_str(), board.symbol.as_str()),
        (REX_BOARD, "terminal")
    );
    assert!(saved.hands_off);
    assert_eq!(saved.rex.unwrap().repo_path, "/tmp/repo");
    let agent = saved.agent.unwrap();
    assert_eq!(agent.effective_runtime(), RuntimeKind::Rex);
    assert_eq!(agent.worktree_path.as_deref(), Some("/tmp/repo"));
    let pane = agent.rex.unwrap();
    assert!(
        pane.agent_id.as_str().starts_with("cb_"),
        "{}",
        pane.agent_id
    );
    assert_eq!(pane.worktree_kind, WorktreeKind::None);
    let refused = rig.refuse(import(session("block:1"))).to_string();
    assert_eq!(
        refused,
        "That Rex pane is already on \"Rex Sessions\" (card \"Explore\")."
    );
    let second = rig.run(import(session("block:2"))).made.card().unwrap();
    assert_eq!(
        rig.card(second).board_id,
        board.id,
        "the board is found again"
    );
    for path in ["relative", "/tmp\0/x"] {
        let mut bad = session("block:3");
        bad.repo_path = Some(path.to_owned());
        assert!(matches!(rig.refuse(import(bad)), CommandError::UnsafePath));
    }
    let mut bad = session("b 3; rm");
    bad.title = String::new();
    assert!(matches!(rig.refuse(import(bad)), CommandError::RexId(_)));
}

#[test]
fn a_rex_pane_that_coordinates_a_board_is_no_card() {
    use crate::command::CoordinatorCommand;
    use clawban_domain::coordinator::Captain;
    let rig = Rig::new();
    let board = rig.project("Work");
    let mut captain = Captain::new("rex:block:1", T0);
    captain.thread.rex = Some(session("block:1").pane);
    let set = CoordinatorCommand::SetCaptain(board, Some(Box::new(captain)));
    rig.run(set);
    let refused = rig.refuse(SessionCommand::ImportRex(Box::new(session("block:1"))));
    assert!(matches!(refused, CommandError::PaneIsCoordinator(b) if b == "Work"));
}

#[test]
fn switching_threads_keeps_the_old_one_and_the_card_where_it_is() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let mut last = agent("mcp:last", AgentStatus::Completed);
    last.settled = true;
    last.title_prefixed = Some(true);
    let card = rig.add_agent(board, Review, last);
    let switch = |id: &str, status, settled| SessionCommand::SwitchThread {
        card,
        thread: Box::new(ThreadSummary {
            status,
            settled,
            ..thread(id)
        }),
    };
    rig.run(switch("mcp:orphan", AgentStatus::Running, false));
    let after = rig.card(card);
    let agent_now = after.agent.unwrap();
    assert_eq!(agent_now.thread_id.as_str(), "mcp:orphan");
    assert_eq!(
        (agent_now.status, agent_now.settled),
        (AgentStatus::Running, false)
    );
    assert_eq!(agent_now.title_prefixed, Some(true), "never renamed");
    assert_eq!(after.past_thread_ids, ["mcp:last".into()]);
    assert_eq!(rig.role(card), Review);
    rig.run(switch("mcp:last", AgentStatus::Completed, true));
    assert_eq!(rig.card(card).past_thread_ids, ["mcp:orphan".into()]);
    rig.add_agent(board, Done, agent("theirs", AgentStatus::Running));
    let refused = rig.refuse(switch("mcp:theirs", AgentStatus::Running, false));
    assert!(matches!(refused, CommandError::ThreadOnCard { .. }));
}
