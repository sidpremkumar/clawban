use clawban_domain::board::column::ColumnRole::{Done, InProgress, Todo};
use clawban_domain::card::Priority;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{BoardId, CardId, ColumnId, MissionId};
use clawban_domain::pr::PrState;
use clawban_domain::time::Span;
use clawban_domain::yard::AgentGroup;

use crate::command::{
    BoardCommand, CardCommand, CardDraft, CardField, CommandError, Made, ParentRef, SubtaskCommand,
    Visit, WatchEdit,
};
use crate::events::{Change, Errand};
use crate::testing::{Rig, T0, agent, changes, errands, issue, pr};

fn title(text: &str) -> Vec<CardField> {
    vec![CardField::Title(text.to_owned())]
}

fn draft(board: BoardId, column: ColumnId, title: &str) -> CardDraft {
    CardDraft {
        board,
        column,
        title: title.to_owned(),
        notes: "Why".to_owned(),
        priority: Priority::High,
        local_only: false,
    }
}

#[test]
fn a_card_is_added_at_the_bottom_and_told_about() {
    let rig = Rig::new();
    let board = rig.personal("Chores");
    rig.add(board, Todo, "First");
    rig.heard();
    let column = rig.column(board, Todo);
    let made = rig.run(CardCommand::Add(draft(board, column, "  Second ")));
    let card = rig.card(made.made.card().unwrap());
    assert_eq!(
        (card.title.as_str(), card.notes.as_str()),
        ("Second", "Why")
    );
    assert_eq!((card.priority, card.created_at), (Priority::High, T0));
    assert_eq!(rig.titles(board, Todo), ["First", "Second"]);
    let told = [Change::CardsChanged(board), Change::CardChanged(card.id)];
    assert_eq!(changes(&rig.heard()), told);
    assert_eq!(made.changes, told);
}

#[test]
fn a_card_needs_a_title_a_board_and_one_of_its_columns() {
    let rig = Rig::new();
    let board = rig.personal("Chores");
    let other = rig.personal("Other");
    let column = rig.column(board, Todo);
    let refused = |board, column, title| rig.refuse(CardCommand::Add(draft(board, column, title)));
    assert!(matches!(
        refused(board, column, " \n"),
        CommandError::NoTitle
    ));
    let nowhere = BoardId::from_bytes([1; 16]);
    assert!(matches!(
        refused(nowhere, column, "x"),
        CommandError::BoardGone
    ));
    assert!(matches!(
        refused(other, column, "x"),
        CommandError::ColumnGone
    ));
}

#[test]
fn renaming_cleans_the_title_ignores_no_ops_and_syncs() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let local = rig.add_local(board, Todo, "Local");
    let refused = rig.refuse(CardCommand::Edit(local, title(" \n ")));
    assert!(matches!(refused, CommandError::NoTitle));
    let done = rig.run(CardCommand::Edit(local, title(" New\ntitle ")));
    assert_eq!(rig.card(local).title, "New title");
    assert_eq!(done.errands, []);
    let synced = rig.add_synced(board, 1);
    let same = rig.run(CardCommand::Edit(synced, title("Synced")));
    assert_eq!((same.changes, same.errands), (vec![], vec![]));
    let renamed = rig.run(CardCommand::Edit(synced, title("Renamed")));
    assert!(rig.card(synced).dirty);
    assert_eq!(renamed.errands, [Errand::PushToLinear(board)]);
}

#[test]
fn a_local_only_card_is_never_dirty_and_never_asks_for_a_push() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    rig.heard();
    let card = rig.add_local(board, Todo, "Local");
    assert!(rig.card(card).local_only && !rig.card(card).dirty);
    let fields = [
        title("Local, renamed"),
        vec![CardField::Notes("notes".to_owned())],
    ]
    .concat();
    rig.run(CardCommand::Edit(card, fields));
    let to = crate::command::MoveTo::Role(Done);
    rig.go(card, to, crate::command::By::Clawban);
    let saved = rig.card(card);
    assert_eq!(
        (saved.title.as_str(), rig.role(card)),
        ("Local, renamed", Done)
    );
    assert!(!saved.dirty);
    rig.run(CardCommand::Delete(card));
    assert!(
        rig.view().card(card).is_none(),
        "at once: nothing to archive"
    );
    let errands = errands(&rig.heard());
    assert!(
        errands.iter().all(|e| matches!(e, Errand::LogMove(_))),
        "{errands:?}"
    );
    // A card that syncs, on the same board, still is.
    let synced = rig.add(board, Todo, "Synced");
    assert!(rig.card(synced).dirty && !rig.card(synced).local_only);
}

#[test]
fn local_only_means_nothing_on_a_personal_board() {
    let rig = Rig::new();
    let board = rig.personal("P");
    let card = rig.add_local(board, Todo, "x");
    assert!(!rig.card(card).local_only && !rig.card(card).dirty);
}

#[test]
fn making_a_ticket_goes_one_way() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let card = rig.add_local(board, Todo, "L");
    let made = rig.run(CardCommand::CreateTicket(card));
    assert_eq!(made.errands, [Errand::PushToLinear(board)]);
    let saved = rig.card(card);
    assert!(saved.dirty && !saved.local_only);
    // No edit makes it local again.
    rig.run(CardCommand::Edit(
        card,
        vec![CardField::Priority(Priority::High)],
    ));
    assert!(!rig.card(card).local_only);
    let again = rig.refuse(CardCommand::CreateTicket(card));
    assert!(matches!(again, CommandError::NotATicketToBe));
    let personal = rig.personal("P");
    let plain = rig.add(personal, Todo, "p");
    let refused = rig.refuse(CardCommand::CreateTicket(plain));
    assert!(matches!(refused, CommandError::NotATicketToBe));
}

#[test]
fn each_field_can_be_edited_and_only_what_linear_has_is_pushed() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let card = rig.add_synced(board, 1);
    let mission = rig.propose(board, "Offline mode");
    let quiet = vec![
        CardField::Labels(vec!["bug".to_owned()]),
        CardField::T3(None),
        CardField::Rex(None),
        CardField::Mission(Some(mission)),
        CardField::TitleFollowsThread(true),
    ];
    let edited = rig.run(CardCommand::Edit(card, quiet));
    assert_eq!(edited.errands, []);
    let saved = rig.card(card);
    assert_eq!(
        (saved.labels, saved.mission_id),
        (vec!["bug".to_owned()], Some(mission))
    );
    assert!(saved.title_follows_thread && !saved.dirty);
    for field in [
        CardField::Notes("More".to_owned()),
        CardField::Priority(Priority::Urgent),
        CardField::Due(Some(T0)),
    ] {
        let edited = rig.run(CardCommand::Edit(card, vec![field]));
        assert_eq!(edited.errands, [Errand::PushToLinear(board)]);
    }
    let saved = rig.card(card);
    assert_eq!((saved.notes.as_str(), saved.due_date), ("More", Some(T0)));
    let gone = CardField::Mission(Some(MissionId::from_bytes([9; 16])));
    let refused = rig.refuse(CardCommand::Edit(
        card,
        vec![CardField::Labels(vec![]), gone],
    ));
    assert!(matches!(refused, CommandError::MissionGone));
}

#[test]
fn notes_from_a_tool_are_never_a_command_to_the_agent() {
    use crate::command::{QuickTask, SessionCommand, SessionOptions, WorksIn};
    let rig = Rig::new();
    let board = rig.project("Work");
    let task = QuickTask {
        board,
        prompt: "/review the queue".to_owned(),
        works_in: WorksIn::T3(super::sessions::workspace("p-1")),
        options: SessionOptions::default(),
        hands_off: false,
    };
    let made = rig.run(SessionCommand::QuickTask(Box::new(task))).made;
    let card = made.card().unwrap();
    assert!(rig.card(card).allow_slash_passthrough);
    let own = CardField::Notes("/review it all".to_owned());
    rig.run(CardCommand::Edit(card, vec![own]));
    assert!(rig.card(card).allow_slash_passthrough);
    // Even the same words.
    let tool = CardField::NotesFromTool("/review it all".to_owned());
    rig.run(CardCommand::Edit(card, vec![tool]));
    assert!(!rig.card(card).allow_slash_passthrough);
}

#[test]
fn pr_labels_of_a_card_replace_the_boards_and_drop_the_old_extras() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let card = rig.add_synced(board, 1);
    let set = |names: Option<&[&str]>| {
        let names = names.map(|n| n.iter().map(|n| (*n).to_owned()).collect());
        rig.run(CardCommand::Edit(card, vec![CardField::PrLabels(names)]));
        rig.card(card).pr_label_override
    };
    let kept = set(Some(&["bug", "Bug", " x "])).unwrap();
    assert_eq!(kept, ["bug", "x"]);
    assert_eq!(set(Some(&[])), Some(vec![]));
    assert_eq!(set(None), None);
    assert!(!rig.card(card).dirty, "they never go to Linear");
}

#[test]
fn deleting_a_synced_card_waits_for_linear_and_due_today_remembers_it() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let card = rig.add_synced(board, 1);
    let deleted = rig.run(CardCommand::Delete(card));
    assert_eq!(deleted.errands, [Errand::PushToLinear(board)]);
    assert!(rig.card(card).pending_archive);
    assert_eq!(
        rig.view().cards_on(board).count(),
        0,
        "out of sight at once"
    );
    let issue = Box::new(issue(1, "Synced"));
    let refused = rig.refuse(CardCommand::ImportIssue {
        board,
        issue,
        column: None,
    });
    assert!(
        refused
            .to_string()
            .starts_with("ENG-1 was just deleted here"),
        "{refused}"
    );
    let nothing = CardId::from_bytes([1; 16]);
    assert!(matches!(
        rig.refuse(CardCommand::Delete(nothing)),
        CommandError::CardGone
    ));
}

#[test]
fn an_issue_is_imported_once() {
    let rig = Rig::new();
    let eng = rig.linear("Eng", "t", None);
    let import = |board| CardCommand::ImportIssue {
        board,
        issue: Box::new(issue(1, "Offline")),
        column: None,
    };
    let made = rig.run(import(eng));
    let card = made.made.card().unwrap();
    assert_eq!(made.errands, [], "it says what Linear says");
    assert_eq!(rig.role(card), InProgress);
    assert_eq!(rig.run(import(eng)).made, Made::AlreadyThere(card));
    let other = rig.linear("Other", "t", None);
    let refused = rig.refuse(import(other)).to_string();
    let words = "ENG-1 already syncs on \"Eng\". Import it onto a personal board instead.";
    assert_eq!(refused, words);
    // A personal board only refers to it.
    let personal = rig.personal("P");
    let reference = rig.card(rig.run(import(personal)).made.card().unwrap());
    assert!(reference.linear.is_none() && reference.imported_from.is_some());
}

#[test]
fn a_card_is_linked_to_an_issue_that_no_other_card_has() {
    let rig = Rig::new();
    let eng = rig.linear("Eng", "t", None);
    let personal = rig.personal("P");
    let link = |card, number, board| CardCommand::LinkIssue {
        card,
        issue: Box::new(issue(number, "From Linear")),
        use_ticket_title: true,
        board,
    };
    // Onto a Linear board in one go; nothing is pushed.
    let idea = rig.add(personal, Todo, "Idea");
    rig.set_agent(idea, agent("t-1", AgentStatus::Running));
    let linked = rig.run(link(idea, 1, Some(eng)));
    assert_eq!(linked.errands, []);
    let card = rig.card(idea);
    assert_eq!(card.agent.as_ref().unwrap().thread_id.as_str(), "t-1");
    assert_eq!((card.board_id, card.title.as_str()), (eng, "From Linear"));
    assert_eq!((rig.role(idea), card.dirty), (InProgress, false));
    let other = rig.add_local(eng, Todo, "Other");
    let refused = rig.refuse(link(other, 1, None)).to_string();
    assert_eq!(
        refused,
        "ENG-1 is already on this board (card \"From Linear\")."
    );
    // A move that is refused leaves the card where and as it was.
    let stays = rig.add(personal, Todo, "Stays");
    let before = rig.card(stays);
    let refused = rig.refuse(link(stays, 1, Some(eng))).to_string();
    assert!(refused.contains("already on \"Eng\""), "{refused}");
    assert_eq!(rig.card(stays), before);
    let away = rig.linear("Away", "t", None);
    let far = rig.add_local(away, Todo, "Far");
    let refused = rig.refuse(link(far, 1, None)).to_string();
    assert_eq!(
        refused,
        "ENG-1 already syncs on \"Eng\" (card \"From Linear\")."
    );
    let refused = rig.refuse(link(far, 2, Some(personal))).to_string();
    assert_eq!(
        refused,
        "\"P\" isn't a Linear board, so the card can't sync there."
    );
    // On a personal board it is a reference.
    let plain = rig.add(personal, Todo, "Plain");
    rig.run(link(plain, 1, None));
    assert_eq!(rig.card(plain).imported_from.unwrap().identifier, "ENG-1");
    let twin = rig.add(personal, Todo, "Twin");
    let refused = rig.refuse(link(twin, 1, None)).to_string();
    assert_eq!(
        refused,
        "ENG-1 is already on this board (card \"From Linear\")."
    );
}

#[test]
fn taking_a_card_from_the_coordinators_drops_its_watches() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let mut working = agent("t-1", AgentStatus::Running);
    working.pull_requests = vec![pr(1, PrState::Open)];
    let card = rig.add_agent(board, InProgress, working);
    let watch = |number, card_id| super::boards::watch(number, "cap", card_id);
    for watch in [watch(1, None), watch(2, Some(card)), watch(3, None)] {
        rig.run(BoardCommand::Watch(board, WatchEdit::Add(watch)));
    }
    let taken = rig.run(CardCommand::SetHandsOff(card, true));
    let errand = |on, watches| Errand::HandsOff { card, on, watches };
    assert_eq!(taken.errands, [errand(true, 2)]);
    let left: Vec<_> = rig
        .board(board)
        .watched_prs
        .iter()
        .map(|w| w.number)
        .collect();
    assert_eq!(left, [3]);
    assert!(rig.card(card).hands_off);
    let again = rig.run(CardCommand::SetHandsOff(card, true));
    assert_eq!((again.changes, again.errands), (vec![], vec![]));
    let back = rig.run(CardCommand::SetHandsOff(card, false));
    assert_eq!(back.errands, [errand(false, 0)]);
}

#[test]
fn replacing_the_agent_remembers_the_old_thread() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add_agent(board, InProgress, agent("mcp:last", AgentStatus::Completed));
    let past = || {
        let card = rig.card(card);
        let ids = card.past_thread_ids.iter().map(ToString::to_string);
        ids.collect::<Vec<_>>()
    };
    rig.set_agent(card, agent("mcp:next", AgentStatus::Starting));
    assert_eq!(past(), ["mcp:last"]);
    rig.set_agent(card, agent("mcp:next", AgentStatus::Running));
    rig.run(CardCommand::SetAgent(card, None));
    assert_eq!(past(), ["mcp:last"]);
    assert_eq!(rig.card(card).agent, None);
}

#[test]
fn a_labelled_pr_is_noted_once_and_a_turn_can_be_dismissed() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add_agent(board, InProgress, agent("t", AgentStatus::Completed));
    let url = pr(1, PrState::Open).url;
    for _ in 0..2 {
        rig.run(CardCommand::MarkPrLabelled(card, url.clone()));
    }
    assert_eq!(rig.card(card).labelled_prs, [url]);
    assert_eq!(rig.view().cards_needing_user(rig.seen()).len(), 1);
    rig.run(CardCommand::DismissTurn(card, true));
    assert_eq!(rig.view().cards_needing_user(rig.seen()).len(), 0);
    rig.run(CardCommand::DismissTurn(card, false));
    assert_eq!(rig.view().cards_needing_user(rig.seen()).len(), 1);
}

fn finished(rig: &Rig, board: BoardId, thread: &str) -> CardId {
    let mut done = agent(thread, AgentStatus::Completed);
    done.settled = true;
    done.turn_dismissed = true;
    rig.add_agent(board, Done, done)
}

fn visit(thread: &str, visited: Option<Span>) -> Visit {
    let finished = T0 + Span::minutes(-5);
    Visit {
        thread: thread.into(),
        finished_at: Some(finished),
        visited_at: visited.map(|after| finished + after),
    }
}

fn groups(rig: &Rig) -> Vec<(AgentGroup, Vec<CardId>)> {
    let view = rig.view();
    let groups = view.agent_groups(rig.seen()).into_iter();
    groups
        .map(|g| (g.group, g.cards.iter().map(|c| c.id).collect()))
        .collect()
}

#[test]
fn an_unread_finish_is_listed_until_it_is_read() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = finished(&rig, board, "t-9");
    assert_eq!(groups(&rig), []);
    rig.run(CardCommand::RecordVisits(vec![
        visit("t-9", None),
        visit("other", None),
    ]));
    assert_eq!(groups(&rig), [(AgentGroup::RecentlyFinished, vec![card])]);
    rig.run(CardCommand::MarkFinishRead(card));
    assert_eq!(groups(&rig), []);
}

#[test]
fn clear_all_reads_every_recent_finish() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let cards = [finished(&rig, board, "t-a"), finished(&rig, board, "t-b")];
    let visits = vec![visit("t-a", None), visit("t-b", None)];
    rig.run(CardCommand::RecordVisits(visits));
    assert_eq!(
        groups(&rig),
        [(AgentGroup::RecentlyFinished, cards.to_vec())]
    );
    let cleared = rig.run(CardCommand::MarkAllFinishesRead).made;
    assert_eq!(cleared, Made::Cards(cards.to_vec()));
    assert_eq!(groups(&rig), []);
    assert_eq!(
        rig.run(CardCommand::MarkAllFinishesRead).made,
        Made::Cards(vec![])
    );
}

#[test]
fn a_visit_in_t3_reads_the_finish() {
    let rig = Rig::new();
    let board = rig.project("Work");
    finished(&rig, board, "t-9");
    rig.run(CardCommand::RecordVisits(vec![visit("t-9", None)]));
    rig.run(CardCommand::RecordVisits(vec![visit(
        "t-9",
        Some(Span::minutes(5)),
    )]));
    assert_eq!(groups(&rig), []);
}

#[test]
fn visits_reach_every_card_are_told_and_are_saved() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let (a, b) = (finished(&rig, board, "t-a"), finished(&rig, board, "t-b"));
    rig.heard();
    let visits = vec![visit("t-a", Some(Span::seconds(1))), visit("t-b", None)];
    rig.run(CardCommand::RecordVisits(visits.clone()));
    let mut told = changes(&rig.heard());
    told.sort();
    let mut both = [Change::CardChanged(a), Change::CardChanged(b)];
    both.sort();
    assert_eq!(told, both);
    assert_eq!(groups(&rig), [(AgentGroup::RecentlyFinished, vec![a, b])]);
    // Nothing new: nothing told.
    rig.run(CardCommand::RecordVisits(visits.clone()));
    assert_eq!(rig.heard(), []);
    let rig = rig.reopened();
    let saved = rig.card(a).agent.unwrap();
    assert_eq!(saved.last_finished_at, visits[0].finished_at);
    assert_eq!(saved.last_visited_at, visits[0].visited_at);
    assert_eq!(rig.card(b).agent.unwrap().last_visited_at, None);
}

#[test]
fn a_local_cards_parent_is_a_card_on_its_board_or_an_issue() {
    let rig = Rig::new();
    let board = rig.personal("P");
    let [a, b, c] = ["a", "b", "c"].map(|t| rig.add(board, Todo, t));
    let set = |card, parent| SubtaskCommand::SetParent { card, parent };
    rig.run(set(b, Some(ParentRef::Card(a))));
    rig.run(set(c, Some(ParentRef::Card(b))));
    assert_eq!(rig.card(c).parent_card_id, Some(b));
    let refused = rig.refuse(set(a, Some(ParentRef::Card(c)))).to_string();
    assert_eq!(
        refused,
        "\"c\" can't be the parent of \"a\": it would be under itself."
    );
    rig.run(set(c, Some(ParentRef::Issue(" pla-1 ".to_owned()))));
    let card = rig.card(c);
    assert_eq!(
        (card.parent_card_id, card.parent_identifier.as_deref()),
        (None, Some("PLA-1"))
    );
    rig.run(set(c, None));
    assert_eq!(rig.card(c).parent_identifier, None);
    let elsewhere = rig.add(rig.personal("Q"), Todo, "far");
    let refused = rig.refuse(set(a, Some(ParentRef::Card(elsewhere))));
    assert!(matches!(refused, CommandError::ParentElsewhere));
    let synced = rig.add_synced(rig.linear("Eng", "t", None), 1);
    let refused = rig.refuse(set(synced, None));
    assert!(matches!(refused, CommandError::ParentIsLinears(_)));
}
