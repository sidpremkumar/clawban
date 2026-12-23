use clawban_domain::board::column::ColumnRole::{Done, InProgress, Review, Todo};
use clawban_domain::card::Priority;
use clawban_domain::card::agent::AgentStatus::{Completed, Failed, Missing, Running, Waiting};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::pr::PrState;
use clawban_domain::search::sessions::SuggestionKind::{self, PullRequest, Similar, Ticket};
use clawban_domain::time::Span;
use clawban_domain::yard::AgentGroup;

use crate::command::{
    BoardCommand, CanvasCommand, CanvasDraft, CardCommand, CardField, InboxCommand, ParentRef,
    SectionCommand, SubtaskCommand,
};
use crate::query::{Seen, View};
use crate::testing::{Rig, T0, agent, issue, pr};

fn groups(view: &View) -> Vec<(AgentGroup, Vec<CardId>)> {
    let groups = view.agent_groups(Seen::at(T0));
    let ids = |cards: Vec<&clawban_domain::card::Card>| cards.iter().map(|c| c.id).collect();
    groups
        .into_iter()
        .map(|g| (g.group, ids(g.cards)))
        .collect()
}

fn needing_user(view: &View) -> Vec<CardId> {
    let cards = view.cards_needing_user(Seen::at(T0));
    cards.iter().map(|c| c.id).collect()
}

fn asking(thread: &str) -> CardAgent {
    CardAgent {
        pending_request_count: 1,
        ..agent(thread, Waiting)
    }
}

/// Finished long enough ago that nobody has to be told first.
fn finished(thread: &str) -> CardAgent {
    CardAgent {
        last_finished_at: Some(T0 + Span::hours(-1)),
        ..agent(thread, Completed)
    }
}

#[test]
fn agents_are_grouped_with_the_urgent_ones_first() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let add = |role, agent| rig.add_agent(board, role, agent);
    let running = add(InProgress, agent("t-1", Running));
    let held = CardAgent {
        background_work: Some("Wait until the pilot session exits".to_owned()),
        ..agent("t-2", Completed)
    };
    let background = add(InProgress, held);
    let asks = add(InProgress, asking("t-3"));
    let failed = add(InProgress, agent("t-4", Failed));
    // Settled, or in Done: filed away.
    let settled = CardAgent {
        settled: true,
        ..agent("t-5", Failed)
    };
    add(InProgress, settled);
    add(Done, agent("t-6", Failed));
    let view = rig.view();
    assert_eq!(
        groups(&view),
        [
            (AgentGroup::Failed, vec![failed]),
            (AgentGroup::NeedsInput, vec![asks]),
            (AgentGroup::Running, vec![running]),
            (AgentGroup::Background, vec![background]),
        ]
    );
    assert_eq!(needing_user(&view), [failed, asks]);
    let input: Vec<_> = view.cards_needing_input().map(|c| c.id).collect();
    assert_eq!(input, [asks]);
    let summary = view.board_summary(board, rig.seen()).unwrap();
    assert_eq!(summary.needing_user.len(), 2);
    assert_eq!(view.waiting_count(rig.seen()).total(), 2);
    let other = rig.project("Other");
    assert!(rig.view().agent_groups_on(other, rig.seen()).is_empty());
}

#[test]
fn an_open_pr_waits_for_review_unless_its_agent_works_or_asks() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let add = |role, agent: CardAgent, state| {
        let agent = CardAgent {
            pull_requests: vec![pr(7, state)],
            ..agent
        };
        rig.add_agent(board, role, agent)
    };
    let waits = add(Review, agent("t-1", Completed), PrState::Open);
    let asks = add(Review, asking("t-2"), PrState::Open);
    let runs = add(Review, agent("t-3", Running), PrState::Open);
    add(Done, agent("t-4", Completed), PrState::Open);
    let settled = CardAgent {
        settled: true,
        ..agent("t-5", Completed)
    };
    add(Review, settled, PrState::Open);
    add(Review, agent("t-6", Completed), PrState::Merged);
    assert_eq!(
        groups(&rig.view()),
        [
            (AgentGroup::NeedsInput, vec![asks]),
            (AgentGroup::ToReview, vec![waits]),
            (AgentGroup::Running, vec![runs]),
        ]
    );
}

#[test]
fn a_captains_finished_card_is_the_users_only_once_it_asks() {
    let rig = Rig::new();
    let board = rig.project("Work");
    rig.set_captain(board, "cap");
    let card = rig.add_agent(board, InProgress, finished("t-1"));
    let detail = |rig: &Rig| {
        let view = rig.view();
        let detail = view.card_detail(card, rig.seen()).unwrap();
        (detail.group, detail.needs.map(|n| n.headline))
    };
    assert_eq!(detail(&rig), (Some(AgentGroup::WithCaptain), None));
    assert_eq!(needing_user(&rig.view()), []);
    let mut item = InboxItem::new("ib-1".into(), InboxKind::Decision, "Pick", "", T0);
    item.card_id = Some(card);
    let item = Box::new(item);
    rig.run(InboxCommand::Add { board, item });
    let words = "Agent finished, your turn".to_owned();
    assert_eq!(detail(&rig), (Some(AgentGroup::YourTurn), Some(words)));
}

#[test]
fn without_a_captain_a_finished_card_is_the_users() {
    let rig = Rig::new();
    let [work, home] = ["Work", "Home"].map(|name| rig.project(name));
    let one = rig.add_agent(work, InProgress, finished("t-1"));
    let two = rig.add_agent(home, InProgress, finished("t-2"));
    assert_eq!(
        groups(&rig.view()),
        [(AgentGroup::YourTurn, vec![one, two])]
    );
    let view = rig.view();
    assert!(view.card_detail(one, rig.seen()).unwrap().needs.is_some());
    assert_eq!(view.waiting_count(rig.seen()).cards, 2, "on every board");
}

#[test]
fn the_bridge_covers_every_open_board() {
    let rig = Rig::new();
    let [work, home, old] = ["Work", "Home", "Old"].map(|name| rig.project(name));
    for board in [work, home, old] {
        rig.add_agent(board, InProgress, asking(&board.to_string()));
    }
    rig.run(BoardCommand::SetCompleted(old, true));
    let boards: Vec<_> = rig
        .view()
        .bridge(rig.seen())
        .iter()
        .map(|i| i.board_id)
        .collect();
    assert_eq!(boards.len(), 2);
    assert!(boards.contains(&work) && boards.contains(&home));
}

#[test]
fn boards_are_listed_where_they_belong() {
    use crate::command::Made;
    let rig = Rig::new();
    let mine = rig.personal("Mine");
    let linked = rig.linear("Eng", "t", Some("p"));
    let [grouped, first, last] = ["Grouped", "First", "Last"].map(|n| rig.personal(n));
    let Made::Section(section) = rig
        .run(SectionCommand::Add {
            name: "Work".to_owned(),
        })
        .made
    else {
        panic!("no section");
    };
    let into = Some(section);
    rig.run(SectionCommand::File {
        board: grouped,
        section: into,
    });
    rig.run(BoardCommand::SetCompleted(first, true));
    rig.fakes.clock.advance(Span::minutes(1));
    rig.run(BoardCommand::SetCompleted(last, true));
    let view = rig.view();
    let list = view.board_list();
    assert_eq!((list.personal, list.linked), (vec![mine], vec![linked]));
    assert_eq!(list.sections, [(section, vec![grouped])]);
    assert_eq!(list.completed, [last, first], "the last completed first");
    assert!(view.has_linear_boards());
    assert_eq!(view.linked_projects(), [&"p".into()].into());
    assert_eq!(view.board_summaries(rig.seen()).len(), 5);
}

#[test]
fn a_board_shows_its_cards_in_columns_and_who_belongs_to_whom() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let parent = rig.add_synced(board, 1);
    let child = rig.add_local(board, Todo, "Child");
    let gone = rig.add_synced(board, 2);
    let parent_of = Some(ParentRef::Issue("ENG-1".to_owned()));
    rig.run(SubtaskCommand::SetParent {
        card: child,
        parent: parent_of,
    });
    rig.run(CardCommand::Delete(gone));
    let view = rig.view();
    let columns = view.board_columns(board, None).unwrap();
    let ids: Vec<Vec<_>> = columns
        .columns
        .iter()
        .map(|c| c.cards.iter().map(|c| c.id).collect())
        .collect();
    assert_eq!(
        ids,
        [vec![child], vec![parent], vec![]],
        "one being deleted is left out"
    );
    let of_child = &columns.relations[&child];
    assert_eq!(of_child.parent.as_ref().unwrap().card_id(), Some(parent));
    assert_eq!(columns.relations[&parent].children, [child]);
    let detail = view.card_detail(child, rig.seen()).unwrap();
    assert_eq!(detail.relations, *of_child);
    assert!(!detail.syncs);
    assert!(view.card_detail(parent, rig.seen()).unwrap().syncs);
    let summary = view.board_summary(board, rig.seen()).unwrap();
    assert_eq!((summary.open, summary.has_agents), (2, false));
    assert!(summary.linear_url.is_some());
}

#[test]
fn a_mission_narrows_its_board_and_says_how_far_it_is() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let mission = rig.propose(board, "Offline mode");
    let autonomy = MissionAutonomy::RunToEnd;
    rig.step(board, mission, MissionEvent::PlanningStarted { autonomy });
    let [ours, done, _] = [(Todo, "Ours"), (Done, "Done"), (Todo, "Other")]
        .map(|(role, title)| rig.add(board, role, title));
    for card in [ours, done] {
        rig.run(CardCommand::Edit(
            card,
            vec![CardField::Mission(Some(mission))],
        ));
    }
    let view = rig.view();
    let columns = view.board_columns(board, Some(mission)).unwrap();
    let shown: usize = columns.columns.iter().map(|c| c.cards.len()).sum();
    assert_eq!(shown, 2);
    let state = view.mission_state(mission, rig.seen()).unwrap();
    assert!(state.is_live && state.stages.is_empty());
    assert_eq!((state.progress.done, state.progress.total), (1, 2));
    let summary = view.board_summary(board, rig.seen()).unwrap();
    assert_eq!(summary.missions[&mission], state.progress);
    let detail = view.card_detail(ours, rig.seen()).unwrap();
    assert_eq!(detail.mission.unwrap().id, mission);
}

/// The column counts by mission follow a card that joins one (MissionTests).
#[test]
fn a_card_that_joins_a_mission_counts_at_once() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let mission = rig.propose(board, "Offline mode");
    let card = rig.add(board, Todo, "Cache");
    let column = rig.column(board, Todo);
    let count = || rig.view().cards_in(column, Some(mission)).len();
    assert_eq!(count(), 0);
    rig.run(CardCommand::Edit(
        card,
        vec![CardField::Mission(Some(mission))],
    ));
    assert_eq!(count(), 1);
    rig.run(CardCommand::Edit(card, vec![CardField::Mission(None)]));
    assert_eq!(count(), 0);
}

#[test]
fn cards_are_found_by_thread_issue_and_pull_request() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let synced = rig.add_synced(board, 1);
    let mut with_pr = agent("t-1", Running);
    with_pr.pull_requests = vec![pr(7, PrState::Open)];
    rig.set_agent(synced, with_pr);
    let view = rig.view();
    let id = |card: Option<&clawban_domain::card::Card>| card.map(|c| c.id);
    assert_eq!(id(view.card_with_thread(&"t-1".into())), Some(synced));
    assert_eq!(id(view.card_with_thread(&"t-2".into())), None);
    assert_eq!(id(view.card_syncing(&"i1".into())), Some(synced));
    let url = pr(7, PrState::Open).url;
    let with_pr: Vec<_> = view.cards_with_pr(&url).map(|c| c.id).collect();
    assert_eq!(with_pr, [synced]);
    let runtime = clawban_domain::agent_runtime::RuntimeKind::T3;
    assert_eq!(view.agents_in(runtime).count(), 1);
    let workspaces = view.linear_workspaces(&["ops"]);
    let workspaces: Vec<_> = workspaces
        .iter()
        .map(|(t, w)| (t.as_str(), w.as_str()))
        .collect();
    assert_eq!(workspaces, [("ENG", "acme"), ("OPS", "acme")]);
    // With two workspaces, nobody can tell which one a team without a card is in.
    let mut elsewhere = issue(2, "Elsewhere");
    elsewhere.identifier = "FAR-2".to_owned();
    elsewhere.url = "https://linear.app/other/issue/FAR-2".to_owned();
    rig.run(CardCommand::ImportIssue {
        board: rig.personal("P"),
        issue: Box::new(elsewhere),
        column: None,
    });
    let both = rig.view().linear_workspaces(&["ops"]);
    let both: Vec<_> = both.iter().map(|(t, w)| (&t[..], &w[..])).collect();
    assert_eq!(both, [("ENG", "acme"), ("FAR", "other")]);
    // A card on its way out has no agent that anyone looks for.
    rig.run(CardCommand::Delete(synced));
    assert!(rig.view().card_with_thread(&"t-1".into()).is_none());
}

#[test]
fn canvases_are_listed_with_the_boards_own_first() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let mission = rig.propose(board, "Offline mode");
    let publish = |title: &str, mission| {
        rig.fakes.clock.advance(Span::minutes(1));
        let canvas = Box::new(CanvasDraft {
            id: Some(title.to_lowercase()),
            title: Some(title.to_owned()),
            html: "x".to_owned(),
            mission,
            ..CanvasDraft::default()
        });
        rig.run(CanvasCommand::Publish { board, canvas });
    };
    publish("Status", None);
    publish("Drawing", Some(mission));
    let canvas = Some("drawing".into());
    rig.run(CanvasCommand::SetMissionCanvas {
        board,
        mission,
        canvas,
    });
    let before = rig.view();
    let list = before.canvases(board).unwrap();
    let titles: Vec<_> = list.canvases.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Drawing", "Status"]);
    assert_eq!(list.main.unwrap().title, "Status");
    // What a screen holds stays as it was: a hidden canvas keeps its data until it is shown again.
    rig.run(CanvasCommand::Delete {
        board,
        canvas: "status".into(),
    });
    assert_eq!(before.canvases(board).unwrap().canvases.len(), 2);
    assert_eq!(rig.view().canvases(board).unwrap().canvases.len(), 1);
}

// Sessions that already have what is typed into a new one (SessionSuggestionTests).

/// A session on issue `ENG-<number>`.
fn ticket(rig: &Rig, board: BoardId, number: u32, title: &str, agent: Option<CardAgent>) -> CardId {
    let issue = Box::new(issue(number, title));
    let column = None;
    let import = CardCommand::ImportIssue {
        board,
        issue,
        column,
    };
    let card = rig.run(import).made.card().unwrap();
    rig.run(CardCommand::SetAgent(card, agent.map(Box::new)));
    card
}

fn session(rig: &Rig, board: BoardId, title: &str) -> CardId {
    let card = rig.add(board, InProgress, title);
    rig.set_agent(card, agent(&format!("t-{title}"), Running));
    card
}

fn found(rig: &Rig, prompt: &str) -> Vec<(CardId, SuggestionKind)> {
    let view = rig.view();
    let found = view.existing_sessions(prompt, rig.seen());
    found.into_iter().map(|s| (s.card_id, s.kind)).collect()
}

#[test]
fn a_ticket_in_a_prompt_finds_its_session_on_any_board() {
    let rig = Rig::new();
    let eng = rig.linear("Eng", "t", None);
    let other = rig.personal("Other");
    let running = |n: u32| Some(agent(&format!("t-{n}"), Running));
    let card = ticket(&rig, eng, 1234, "Fix the export", running(1234));
    ticket(&rig, eng, 12, "Something else", running(12));
    for prompt in [
        "ENG-1234",
        "eng-1234",
        "Can you pick up eng-1234, it's blocking the release.",
        "(ENG-1234)",
        "https://linear.app/acme/issue/ENG-1234/fix-the-export",
        "see linear.app/acme/issue/eng-1234 please",
    ] {
        assert_eq!(found(&rig, prompt), [(card, Ticket)], "{prompt}");
    }
    assert_eq!(found(&rig, "ENG-12345 and XENG-1234x"), []);
    assert_eq!(found(&rig, ""), []);
    // On a personal board the issue is only referred to.
    let elsewhere = ticket(&rig, other, 7, "Imported issue", running(7));
    assert_eq!(found(&rig, "follow up on eng-7"), [(elsewhere, Ticket)]);
}

#[test]
fn only_sessions_in_progress_are_found() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let with = |thread: &str, status: AgentStatus| Some(agent(thread, status));
    let settled = CardAgent {
        settled: true,
        ..agent("t-1", Completed)
    };
    ticket(&rig, board, 1, "Settled", Some(settled));
    ticket(&rig, board, 2, "Missing", with("t-2", Missing));
    ticket(&rig, board, 3, "No agent", None);
    let gone = ticket(&rig, board, 4, "Deleting", with("t-4", Running));
    rig.run(CardCommand::Delete(gone));
    let done = ticket(&rig, board, 5, "Finished", with("t-5", Completed));
    assert_eq!(found(&rig, "ENG-1 ENG-2 ENG-3 ENG-4"), []);
    assert_eq!(found(&rig, "ENG-5"), [(done, Ticket)]);
}

#[test]
fn similar_titles_need_a_strong_match() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let exact = session(&rig, board, "Refactor the billing export");
    let longer = session(
        &rig,
        board,
        "Refactor the billing export pipeline for invoices",
    );
    let toggles = session(&rig, board, "Rename settings toggles");
    session(&rig, board, "Bump dependencies");
    let similar = [(exact, Similar), (longer, Similar)];
    assert_eq!(found(&rig, "refactor the billing export"), similar);
    for weak in [
        "billing export",
        "rf th bllng xprt",
        "write some docs please",
    ] {
        assert_eq!(found(&rig, weak), [], "{weak}");
    }
    let pasted = "Please work on: Rename settings toggles. Keep it small.";
    assert_eq!(found(&rig, pasted), [(toggles, Similar)]);
    for i in 1..=5 {
        session(&rig, board, &format!("Update onboarding copy {i}"));
    }
    assert_eq!(found(&rig, "update onboarding copy").len(), 3);
}

#[test]
fn a_ticket_found_is_not_repeated_as_similar() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let running = Some(agent("t-9", Running));
    let named = ticket(&rig, board, 9, "Refactor the billing export", running);
    let other = rig.add_local(board, InProgress, "Refactor the billing export again");
    rig.set_agent(other, agent("t-10", Running));
    let both = found(&rig, "ENG-9 refactor the billing export");
    assert_eq!(both[0], (named, Ticket));
    assert_eq!(both.iter().filter(|(card, _)| *card == named).count(), 1);
    let plain = found(&rig, "refactor the billing export");
    assert_eq!(plain, [(named, Similar), (other, Similar)]);
}

#[test]
fn a_pasted_pr_finds_the_session_that_opened_it() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let add = |role, number, status| {
        let mut agent = agent(&format!("t-{number}"), status);
        agent.pull_requests = vec![pr(number, PrState::Open)];
        rig.add_agent(board, role, agent)
    };
    let url = |number| pr(number, PrState::Open).url;
    let card = add(InProgress, 42, Running);
    add(InProgress, 7, Running);
    let shipped = add(Done, 9, Completed);
    let gone = rig.linear("Eng", "t", None);
    let gone = ticket(&rig, gone, 5, "Going away", None);
    let mut going = agent("t-5", Running);
    going.pull_requests = vec![pr(5, PrState::Open)];
    rig.set_agent(gone, going);
    rig.run(CardCommand::Delete(gone));
    let pasted = |text: &str| {
        let view = rig.view();
        view.session_for_pasted_pr(text, rig.seen()).map(|c| c.id)
    };
    for text in [url(42), format!("  {}/files\n", url(42))] {
        assert_eq!(found(&rig, &text), [(card, PullRequest)]);
        assert_eq!(pasted(&text), Some(card));
    }
    assert_eq!(pasted(&url(9)), Some(shipped), "finished ones too");
    let elsewhere = "https://github.com/acme/api/pull/42".to_owned();
    let in_a_sentence = format!("see {} please", url(42));
    for text in [
        elsewhere,
        url(5),
        url(404),
        in_a_sentence,
        "refactor".to_owned(),
    ] {
        assert_eq!(pasted(&text), None, "{text}");
    }
}

#[test]
fn agents_are_searched_in_flight_first() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let old = rig.add_agent(board, Done, agent("Export trails", Completed));
    let running = rig.add_agent(board, InProgress, agent("Export maps", Running));
    let search = |query: &str| -> Vec<_> {
        let view = rig.view();
        let cards = view.search_agents(query, rig.seen());
        cards.iter().map(|c| c.id).collect()
    };
    assert_eq!(search(""), [running, old]);
    assert_eq!(search("trails"), [old]);
    assert_eq!(rig.card(old).priority, Priority::None);
}
