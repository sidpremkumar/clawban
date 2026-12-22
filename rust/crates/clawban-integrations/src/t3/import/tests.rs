use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::coordinator::{Captain, CoordinatorThread, Minion};
use clawban_domain::ids::ProjectId;
use clawban_domain::pr::{PrState, PullRequestRef};

use super::*;

const NOW: Timestamp = Timestamp::from_unix(1_000);

fn thread(id: &str, updated: i64) -> ThreadSummary {
    ThreadSummary {
        id: ThreadId::from(id),
        title: "Fix login".to_owned(),
        status: AgentStatus::Completed,
        link: Some(format!("https://app.t3.codes/threads/{id}")),
        project: Some(ProjectId::from("proj-1")),
        pull_requests: Vec::new(),
        settled: None,
        created_at: None,
        updated_at: Some(Timestamp::from_unix(updated)),
        parent: None,
    }
}

fn pr(number: u64, state: PrState) -> PullRequestRef {
    PullRequestRef {
        number,
        url: format!("https://github.com/acme/trailhead/pull/{number}"),
        state: Some(state),
        repository: None,
    }
}

fn board(id: u8, roles: &[ColumnRole]) -> Board {
    let column = |(i, role): (usize, &ColumnRole)| {
        let id = ColumnId::from_bytes([u8::try_from(i).unwrap(); 16]);
        Column::new(id, format!("{role:?}"), *role)
    };
    let columns = roles.iter().enumerate().map(column).collect();
    Board::new(BoardId::from_bytes([id; 16]), "Trailhead", columns, NOW)
}

fn card(id: u8, board: &Board, thread: &str) -> Card {
    let id = CardId::from_bytes([id; 16]);
    let mut card = Card::new(id, board.id, board.columns[0].id, "Existing", NOW);
    card.agent = Some(CardAgent::new(thread, AgentStatus::Running, NOW));
    card
}

const PROJECT_ROLES: [ColumnRole; 4] = [
    ColumnRole::Todo,
    ColumnRole::InProgress,
    ColumnRole::Review,
    ColumnRole::Done,
];

#[test]
fn ids_and_references() {
    let key = |id| ThreadKey::from(&ThreadId::from(id));
    assert_eq!(key("mcp:ABC-1"), key(" abc-1 "));
    assert_ne!(key("abc-1"), key("abc-2"));
    let reference = |text| thread_reference(text).map(|id| id.to_string());
    let link = "https://app.t3.codes/threads/mcp:abc-1";
    assert_eq!(reference(link).as_deref(), Some("mcp:abc-1"));
    let slash = reference("https://app.t3.codes/threads/abc-1/");
    assert_eq!(slash.as_deref(), Some("abc-1"));
    assert_eq!(reference("  abc-1\n").as_deref(), Some("abc-1"));
    assert_eq!(reference("mcp:abc-1").as_deref(), Some("mcp:abc-1"));
    assert_eq!(reference("   "), None);
}

#[test]
fn coordinators_and_sub_threads_are_hidden_and_threads_on_cards_marked() {
    let mut board = board(1, &PROJECT_ROLES);
    let coordinator = |id: &str| CoordinatorThread::new(id, NOW);
    board.captain = Some(Captain {
        thread: coordinator("captain-1"),
    });
    board.minion = Some(Minion {
        thread: coordinator("minion-1"),
    });
    let mut going = card(2, &board, "freed-1");
    going.pending_archive = true;
    let mut rex = card(3, &board, "rex-1");
    rex.agent.as_mut().unwrap().runtime = Some(RuntimeKind::Rex);
    let cards = [card(1, &board, "mcp:taken-1"), going, rex];
    let boards = [board];

    let threads = [
        thread("taken-1", 10),
        thread("mcp:captain-1", 50),
        thread("minion-1", 60),
        thread("free-1", 30),
        ThreadSummary {
            parent: Some(ThreadId::from("free-1")),
            ..thread("child-1", 40)
        },
        thread("freed-1", 20),
        ThreadSummary {
            project: Some(ProjectId::from("elsewhere")),
            ..thread("other", 5)
        },
    ];
    let projects = [T3Project {
        id: ProjectId::from("proj-1"),
        title: "Trailhead".to_owned(),
        workspace_root: "/tmp/trailhead".to_owned(),
    }];
    let claims = claims(&boards, &cards);
    let rows = rows(&threads, &projects, &claims);
    let ids: Vec<_> = rows.iter().map(|row| row.thread.id.as_str()).collect();
    assert_eq!(ids, ["free-1", "freed-1", "taken-1", "other"]);
    assert_eq!(rows[2].on_card, Some((cards[0].id, &boards[0])));
    assert!(rows[0].on_card.is_none() && rows[1].on_card.is_none());
    assert_eq!(rows[0].project, Some(&projects[0]));
    assert_eq!(rows[3].project, None);

    assert!(rows[0].matches("login trail"));
    assert!(rows[0].matches("LÓGIN"));
    assert!(rows[0].matches(""));
    assert!(!rows[0].matches("signup"));
}

#[test]
fn the_column_follows_the_threads_state() {
    let with = |status, prs: &[PullRequestRef]| ThreadSummary {
        status,
        pull_requests: prs.to_vec(),
        ..thread("a", 0)
    };
    let (open, merged, closed) = (PrState::Open, PrState::Merged, PrState::Closed);
    let done = AgentStatus::Completed;
    let project = board(1, &PROJECT_ROLES);
    let cases = [
        (with(AgentStatus::Running, &[]), ColumnRole::InProgress),
        (with(AgentStatus::Waiting, &[]), ColumnRole::InProgress),
        (
            with(done, &[pr(1, open), pr(2, merged)]),
            ColumnRole::Review,
        ),
        (
            with(done, &[pr(1, merged), pr(2, closed)]),
            ColumnRole::Done,
        ),
        (with(done, &[pr(1, closed)]), ColumnRole::Todo),
        (with(AgentStatus::Idle, &[]), ColumnRole::Todo),
    ];
    for (thread, role) in &cases {
        assert_eq!(column(thread, &project, None).unwrap().role, *role);
    }
    let personal = board(
        2,
        &[ColumnRole::Todo, ColumnRole::InProgress, ColumnRole::Done],
    );
    let review = column(&cases[2].0, &personal, None).unwrap();
    assert_eq!(review.role, ColumnRole::InProgress, "it has no In Review");
    let last = &personal.columns[2];
    let picked = column(&cases[0].0, &personal, Some(last.id)).unwrap();
    assert_eq!(picked.id, last.id);
    let bare = board(3, &[ColumnRole::Backlog]);
    let only = column(&cases[0].0, &bare, None).unwrap();
    assert_eq!(only.id, bare.columns[0].id);
}

/// The parts of `testImportMakesHandsOffCardThatFollowsThread` that don't need the store.
#[test]
fn an_imported_card_leaves_the_thread_alone() {
    let thread = ThreadSummary {
        title: "[🦞 Old board] Fix login".to_owned(),
        pull_requests: vec![pr(4, PrState::Open)],
        ..thread("mcp:abc-1", 100)
    };
    assert_eq!(card_title(&thread), "Fix login");
    let from = "Imported from T3: https://app.t3.codes/threads/mcp:abc-1";
    assert_eq!(notes(&thread), from);
    let agent = agent(&thread, NOW);
    assert_eq!(agent.thread_id, thread.id);
    assert_eq!(agent.title_prefixed, None, "it is never renamed");
    assert_eq!(agent.launched_by_clawban, Some(false));
    assert_eq!(
        agent.thread_title.as_deref(),
        Some("[🦞 Old board] Fix login")
    );
    assert_eq!(agent.pull_requests, thread.pull_requests);
    assert_eq!(
        (agent.status, agent.started_at),
        (AgentStatus::Completed, NOW)
    );
    assert_eq!(agent.updated_at, thread.updated_at);

    let blank = ThreadSummary {
        title: String::new(),
        link: None,
        ..thread
    };
    assert_eq!(card_title(&blank), "Untitled T3 session");
    assert_eq!(notes(&blank), "Imported from T3: thread mcp:abc-1");
}
