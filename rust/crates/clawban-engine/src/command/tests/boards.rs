use clawban_domain::board::BoardIcon;
use clawban_domain::board::column::ColumnRole::{self, Backlog, Done, InProgress, Review, Todo};
use clawban_domain::board::review::{ReviewConfig, ReviewPr, ReviewPreset};
use clawban_domain::board::workspace::{ByRole, RexWorkspace, ThreadModel};
use clawban_domain::card::Card;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, BuddyId, CardId, ColumnId};
use clawban_domain::pr::watch::PrWatch;
use clawban_domain::time::Span;
use clawban_integrations::linear::due_today::{Due, Request};

use crate::command::{
    BoardCommand, BoardDraft, BoardField, CardCommand, ColumnField, ColumnsDraft, CommandError,
    DueTodayPlan, Made, PanelEdit, ReviewEdit, UiCommand, WatchEdit,
};
use crate::events::{Change, Errand};
use crate::testing::{Rig, T0, changes, errands, issue, states};

pub(super) fn watch(number: u64, thread: &str, card: Option<CardId>) -> PrWatch {
    PrWatch {
        url: format!("https://github.com/acme/trailhead/pull/{number}"),
        number,
        thread_id: thread.into(),
        since: T0,
        why: None,
        last_reported: None,
        card_id: card,
    }
}

fn names(rig: &Rig, board: BoardId) -> Vec<String> {
    let columns = rig.board(board).columns;
    columns.into_iter().map(|c| c.name).collect()
}

#[test]
fn a_board_is_added_below_the_others_with_the_columns_asked_for() {
    let rig = Rig::new();
    let first = rig.personal(" Chores\n");
    let these = ["Ideas", "Shipped"].map(str::to_owned);
    let these = these.into_iter().zip([Backlog, Done]).collect();
    let second = rig.add_board("Own", ColumnsDraft::These(these), vec![]);
    let third = rig.linear("Eng", "t", None);
    let told = [
        Change::BoardsChanged,
        Change::BoardChanged(first),
        Change::InboxChanged(first),
    ];
    assert_eq!(changes(&rig.heard())[..3], told);
    assert_eq!(rig.board(first).name, "Chores");
    assert_eq!(names(&rig, second), ["Ideas", "Shipped"]);
    assert_eq!(names(&rig, third), ["Todo", "In Progress", "Done"]);
    let order: Vec<_> = rig.view().boards().iter().map(|b| b.id).collect();
    assert_eq!(order, [first, second, third]);
    let nameless = BoardDraft {
        name: "  ".to_owned(),
        columns: ColumnsDraft::Personal,
        fields: vec![],
    };
    let refused = rig.refuse(BoardCommand::Create(Box::new(nameless)));
    assert!(matches!(refused, CommandError::NoName));
}

#[test]
fn renaming_stays_here_and_a_linear_board_keeps_its_columns_names() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", Some("p"));
    rig.heard();
    let rename = |name: &str| BoardCommand::Rename(board, name.to_owned());
    assert!(matches!(rig.refuse(rename("  ")), CommandError::NoName));
    rig.run(rename(" New name "));
    assert_eq!(rig.board(board).name, "New name");
    let column_name = |board, column, name: &str| BoardCommand::EditColumn {
        board,
        column,
        field: ColumnField::Name(name.to_owned()),
    };
    let column = rig.column(board, Todo);
    let refused = rig.refuse(column_name(board, column, "Mine"));
    assert!(matches!(refused, CommandError::LinearColumn));
    assert_eq!(errands(&rig.heard()), []);
    let personal = rig.personal("Chores");
    let column = rig.column(personal, Todo);
    rig.run(column_name(personal, column, "Someday"));
    assert_eq!(names(&rig, personal)[0], "Someday");
    assert_eq!(rig.column(personal, Todo), column, "the role stays");
}

#[test]
fn every_board_setting_can_be_edited() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let model = ThreadModel {
        provider: "claude".to_owned(),
        model: "opus".to_owned(),
    };
    let models = ByRole {
        captain: Some(model),
        ..ByRole::default()
    };
    let link = crate::testing::link("t", Some("p"));
    let icon = BoardIcon::Emoji("🦞".to_owned());
    for field in [
        BoardField::Symbol("bolt".to_owned()),
        BoardField::Icon(Some(icon.clone())),
        BoardField::Linear(Some(link.clone())),
        BoardField::T3(Some(super::sessions::workspace("p-1"))),
        BoardField::Rex(Some(RexWorkspace::new("/tmp/trailhead"))),
        BoardField::NotifyCaptain(false),
        BoardField::CaptainInstructions(Some(" Check CI. ".to_owned())),
        BoardField::AutoSettleOnDone(false),
        BoardField::CreateTicketForSessions(false),
        BoardField::PrLabels(vec!["bug".to_owned(), "Bug ".to_owned()]),
        BoardField::PrLabelError(Some("no such label".to_owned())),
        BoardField::Models(Some(models.clone())),
        BoardField::RexModels(Some(ByRole::default())),
    ] {
        let edited = rig.run(BoardCommand::Edit(board, field.clone()));
        assert!(
            edited.changes.contains(&Change::BoardChanged(board)),
            "{field:?}"
        );
        assert_eq!(edited.errands, []);
    }
    let edited = rig.board(board);
    assert_eq!((edited.symbol.as_str(), edited.icon), ("bolt", Some(icon)));
    assert_eq!((edited.linear, edited.models), (Some(link), Some(models)));
    assert_eq!(edited.captain_instructions.as_deref(), Some("Check CI."));
    assert!(!edited.notify_captain && !edited.auto_settle_on_done);
    assert_eq!(edited.pr_labels, ["bug"]);
    assert_eq!(edited.pr_label_error.as_deref(), Some("no such label"));
    assert!(edited.t3.is_some() && edited.rex.unwrap().models.is_some());
    // Other labels are given another try; blank instructions are none.
    let labels = BoardField::PrLabels(vec!["feature".to_owned()]);
    rig.run(BoardCommand::Edit(board, labels));
    let blank = BoardField::CaptainInstructions(Some(" \n".to_owned()));
    rig.run(BoardCommand::Edit(board, blank));
    let edited = rig.board(board);
    assert_eq!(
        (edited.pr_label_error, edited.captain_instructions),
        (None, None)
    );
}

#[test]
fn only_a_linear_board_remembers_whether_sessions_get_tickets() {
    let rig = Rig::new();
    let personal = rig.personal("P");
    let off = |board| BoardCommand::Edit(board, BoardField::CreateTicketForSessions(false));
    assert_eq!(rig.run(off(personal)).changes, []);
    assert!(rig.board(personal).create_ticket_for_sessions);
    let linear = rig.linear("Eng", "t", None);
    rig.run(off(linear));
    assert!(!rig.board(linear).create_ticket_for_sessions);
}

#[test]
fn an_icon_image_replaces_the_last_one_and_its_file() {
    let rig = Rig::new();
    let board = rig.personal("P");
    let set = |image: &[u8]| {
        rig.run(BoardCommand::SetIconImage {
            board,
            image: image.to_vec(),
        });
        match rig.board(board).icon.unwrap() {
            BoardIcon::Image { file_name } => file_name,
            BoardIcon::Emoji(emoji) => panic!("{emoji}"),
        }
    };
    let png = crate::ports::fakes::FakeCanvasRenderer::PNG;
    let path = |name: &str| rig.engine.files().icon_path(name).unwrap();
    let first = set(png);
    assert!(path(&first).exists());
    let second = set(png);
    assert_ne!(first, second);
    assert!(!path(&first).exists() && path(&second).exists());
    let refused = rig.refuse(BoardCommand::SetIconImage {
        board,
        image: b"hello".to_vec(),
    });
    assert!(matches!(refused, CommandError::Icon(_)));
    rig.run(BoardCommand::Edit(board, BoardField::Icon(None)));
    assert!(!path(&second).exists());
}

#[test]
fn completing_counts_the_first_time_and_reopening_forgets_it() {
    let rig = Rig::new();
    let board = rig.personal("P");
    rig.run(BoardCommand::SetCompleted(board, true));
    rig.fakes.clock.advance(Span::minutes(5));
    assert_eq!(rig.run(BoardCommand::SetCompleted(board, true)).changes, []);
    assert_eq!(rig.board(board).completed_at, Some(T0));
    rig.run(BoardCommand::SetCompleted(board, false));
    assert_eq!(rig.board(board).completed_at, None);
}

#[test]
fn boards_are_reordered() {
    let rig = Rig::new();
    let [a, b, c] = ["A", "B", "C"].map(|n| rig.personal(n));
    rig.heard();
    rig.run(BoardCommand::Reorder(vec![c, a, b]));
    assert_eq!(rig.view().board_list().personal, [c, a, b]);
    assert!(changes(&rig.heard()).contains(&Change::BoardsChanged));
}

#[test]
fn deleting_a_board_takes_everything_of_it_along() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let kept = rig.personal("Kept");
    let other = rig.add(kept, Todo, "Stays");
    rig.add_synced(board, 1);
    rig.propose(board, "Offline mode");
    let edit = PanelEdit::Open(true);
    rig.run(UiCommand::Panel { board, edit });
    rig.run(UiCommand::ScrollX { board, x: 40.0 });
    let canvas = super::canvases::publish(&rig, board, "Status");
    let page = rig.engine.files().canvas_page(&canvas.id);
    page.unwrap();
    rig.heard();
    let deleted = rig.run(BoardCommand::Delete(board));
    assert_eq!(deleted.errands, [], "Linear keeps its issues");
    for change in [
        Change::BoardsChanged,
        Change::BoardChanged(board),
        Change::CardsChanged(board),
        Change::MissionsChanged(board),
        Change::PanelChanged(board),
    ] {
        assert!(deleted.changes.contains(&change), "{change:?}");
    }
    let view = rig.view();
    let work = view.workspace();
    assert_eq!((work.boards.len(), work.missions.len()), (1, 0));
    assert_eq!(work.cards.iter().map(|c| c.id).collect::<Vec<_>>(), [other]);
    let ui = rig.engine.ui_state();
    assert!(ui.boards.captain_panels.is_empty() && ui.boards.scroll_x.is_empty());
    rig.engine.files().canvas_page(&canvas.id).unwrap_err();
    assert!(matches!(
        rig.refuse(BoardCommand::Delete(board)),
        CommandError::BoardGone
    ));
}

#[test]
fn a_column_is_coloured_hidden_and_collapsed() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let column = rig.column(board, Todo);
    let edit = |field| {
        rig.run(BoardCommand::EditColumn {
            board,
            column,
            field,
        });
        rig.board(board).columns[0].clone()
    };
    let color = |text: &str| ColumnField::Color(Some(text.to_owned()));
    assert!(edit(color("#ff8800")).custom_color_hex.is_some());
    assert!(edit(color("no colour")).custom_color_hex.is_none());
    assert!(edit(ColumnField::Hidden(true)).hidden);
    assert!(edit(ColumnField::Collapsed(true)).collapsed);
    let column = ColumnId::from_bytes([1; 16]);
    let field = ColumnField::Hidden(true);
    let refused = rig.refuse(BoardCommand::EditColumn {
        board,
        column,
        field,
    });
    assert!(matches!(refused, CommandError::ColumnGone));
}

#[test]
fn moving_a_column_skips_the_hidden_ones() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let column = |role| rig.column(board, role);
    rig.run(BoardCommand::EditColumn {
        board,
        column: column(Done),
        field: ColumnField::Hidden(true),
    });
    let go = |role, index, shown: Option<Vec<ColumnRole>>| {
        rig.run(BoardCommand::MoveColumn {
            board,
            column: column(role),
            index,
            shown: shown.map(|s| s.into_iter().map(column).collect()),
        });
        names(&rig, board)
    };
    // Last among the shown ones, and Done stays behind.
    let order = ["Backlog", "In Progress", "In Review", "To Do", "Done"];
    assert_eq!(go(Todo, 3, None), order);
    let order = ["In Review", "Backlog", "In Progress", "To Do", "Done"];
    assert_eq!(go(Review, 0, None), order);
    // Among fewer: past what isn't on screen.
    let shown = Some(vec![InProgress, Review]);
    let order = go(Review, 1, shown);
    let place = |name: &str| order.iter().position(|n| n == name);
    assert!(place("In Review") > place("In Progress"), "{order:?}");
}

#[test]
fn moving_columns_makes_no_card_dirty_and_asks_for_no_sync() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", Some("p"));
    let card = rig.add_synced(board, 1);
    rig.heard();
    rig.run(BoardCommand::MoveColumn {
        board,
        column: rig.column(board, Todo),
        index: 1,
        shown: None,
    });
    assert_eq!(names(&rig, board), ["In Progress", "Todo", "Done"]);
    assert!(!rig.card(card).dirty);
    assert_eq!(
        rig.heard(),
        [crate::events::Event::Change(Change::BoardChanged(board))]
    );
}

#[test]
fn cards_of_a_removed_column_go_to_the_first() {
    let rig = Rig::new();
    let board = rig.personal("P");
    let (todo, done) = (rig.column(board, Todo), rig.column(board, Done));
    let card = rig.add(board, InProgress, "Half way");
    let keep = |id, name: &str, role| (Some(id), name.to_owned(), role);
    let columns = vec![
        keep(todo, "Next", Todo),
        (None, "Blocked".to_owned(), Backlog),
        keep(done, "Done", Done),
    ];
    rig.run(BoardCommand::SetColumns { board, columns });
    assert_eq!(names(&rig, board), ["Next", "Blocked", "Done"]);
    let moved = rig.card(card);
    assert_eq!(moved.column_id, todo);
    let last = moved.last_move.unwrap();
    assert_eq!((last.from.as_str(), last.to.as_str()), ("Doing", "Next"));
    let none = BoardCommand::SetColumns {
        board,
        columns: vec![],
    };
    assert!(matches!(rig.refuse(none), CommandError::NoColumnLeft));
    let linear = rig.linear("Eng", "t", None);
    let columns = vec![(None, "Mine".to_owned(), Todo)];
    let refused = rig.refuse(BoardCommand::SetColumns {
        board: linear,
        columns,
    });
    assert!(matches!(refused, CommandError::LinearColumn));
}

#[test]
fn a_watch_is_replaced_kept_and_handed_to_a_new_thread() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let edit = |edit| {
        rig.run(BoardCommand::Watch(board, edit));
        let watches = rig.board(board).watched_prs;
        let watches = watches
            .into_iter()
            .map(|w| (w.number, w.thread_id.to_string(), w.why));
        watches.collect::<Vec<_>>()
    };
    edit(WatchEdit::Add(watch(1, "old", None)));
    let why = Some("CI".to_owned());
    let again = PrWatch {
        why: why.clone(),
        ..watch(1, "old", None)
    };
    assert_eq!(edit(WatchEdit::Add(again)), [(1, "old".to_owned(), why)]);
    edit(WatchEdit::Add(watch(1, "new", None)));
    edit(WatchEdit::Add(watch(2, "old", None)));
    let rekey = WatchEdit::Rekey {
        from: "old".into(),
        to: "new".into(),
    };
    let new = |number| (number, "new".to_owned(), None);
    assert_eq!(
        edit(rekey),
        [new(1), new(2)],
        "one watch on a pull request stays"
    );
    assert_eq!(edit(WatchEdit::Keep(vec![watch(2, "new", None)])), [new(2)]);
}

#[test]
fn there_is_one_review_board_of_each_kind() {
    let rig = Rig::new();
    let add = |preset| {
        rig.run(BoardCommand::AddReviewBoard(preset))
            .made
            .board()
            .unwrap()
    };
    let mine = add(ReviewPreset::Mine);
    let needs = add(ReviewPreset::NeedsReview);
    assert_eq!(
        (add(ReviewPreset::Mine), add(ReviewPreset::NeedsReview)),
        (mine, needs)
    );
    assert_ne!(mine, needs);
    assert_eq!(rig.board(mine).review, Some(ReviewPreset::Mine.config()));
}

#[test]
fn a_board_turns_into_a_review_board_whose_settings_can_be_edited() {
    let rig = Rig::new();
    let board = rig.personal("PRs");
    let edit = |edit| BoardCommand::EditReview(board, Box::new(edit));
    let refused = rig.refuse(edit(ReviewEdit::ShowsOwn(true)));
    assert!(matches!(refused, CommandError::NotAReviewBoard));
    rig.run(BoardCommand::SetReviewBoard(board, true));
    let pr = ReviewPr {
        repo: "acme/trailhead".to_owned(),
        number: 7,
    };
    let repos = vec!["acme/trailhead".to_owned()];
    let thread = CoordinatorThread::new("t-1", T0);
    let start = ReviewConfig::default();
    let edits = [
        ReviewEdit::Queries(vec!["is:pr".to_owned()]),
        ReviewEdit::Pinned(vec![pr.clone()]),
        ReviewEdit::HiddenRepos(repos.clone()),
        ReviewEdit::ShowsOwn(!start.shows_own),
        ReviewEdit::Hidden(vec![pr.clone()]),
        ReviewEdit::Selected(Some(pr.clone())),
        ReviewEdit::ShowsKanban(!start.shows_kanban),
        ReviewEdit::ChatHidden(!start.chat_hidden),
        ReviewEdit::Thread(pr.name(), Some(thread.clone())),
        ReviewEdit::Actions(Some(vec![])),
        ReviewEdit::ActiveBuddy(Some(BuddyId::from_bytes([1; 16]))),
        ReviewEdit::Viewed(pr.name(), vec!["README.md".to_owned()]),
        ReviewEdit::RepoOrder(repos.clone()),
        ReviewEdit::CollapsedRepos(repos.clone()),
        ReviewEdit::Seen([(pr.name(), T0)].into()),
    ];
    for change in edits {
        let edited = rig.run(edit(change.clone()));
        assert_eq!(edited.changes, [Change::BoardChanged(board)], "{change:?}");
    }
    let review = rig.board(board).review.unwrap();
    assert_eq!(
        (review.pinned, review.selected),
        (vec![pr.clone()], Some(pr.clone()))
    );
    assert_eq!(review.threads, [(pr.name(), thread)].into());
    assert_eq!(
        (review.repo_order, review.collapsed_repos),
        (repos.clone(), repos)
    );
    // Nothing left to remember.
    rig.run(edit(ReviewEdit::Thread(pr.name(), None)));
    rig.run(edit(ReviewEdit::Viewed(pr.name(), vec![])));
    rig.run(edit(ReviewEdit::Buddies(vec![])));
    let review = rig.board(board).review.unwrap();
    assert!(review.threads.is_empty() && review.viewed.is_empty());
    rig.run(BoardCommand::SetReviewBoard(board, false));
    assert_eq!(rig.board(board).review, None);
}

#[test]
fn an_old_review_board_takes_the_kind_that_fits_when_it_is_free() {
    let rig = Rig::new();
    let [old, twin] = ["Old", "Twin"].map(|name| rig.personal(name));
    for board in [old, twin] {
        rig.run(BoardCommand::SetReviewBoard(board, true));
    }
    rig.run(BoardCommand::AdoptReviewBoards);
    let preset = |board| rig.board(board).review.unwrap().preset;
    assert!(preset(old).is_some());
    assert_eq!(preset(twin), None);
    assert_eq!(rig.run(BoardCommand::AdoptReviewBoards).changes, []);
}

#[test]
fn the_first_start_gets_a_board_to_try() {
    let rig = Rig::new();
    let board = rig.run(BoardCommand::Seed).made.board().unwrap();
    assert_eq!(rig.titles(board, Todo).len(), 2);
    let again = rig.run(BoardCommand::Seed);
    assert_eq!((again.made, again.changes), (Made::Nothing, vec![]));
}

#[test]
fn a_due_today_board_is_made_once_and_then_filled() {
    let rig = Rig::new();
    let plan = |numbers: &[u32]| {
        let mut request = Request::new("2026-12-10".parse().unwrap());
        request.include_overdue = true;
        let mut issues: Vec<_> = numbers.iter().map(|n| issue(*n, "Due")).collect();
        for issue in &mut issues {
            issue.due = Some("2026-12-10".parse().unwrap());
        }
        let due = Due {
            issues,
            states: [("t".into(), states())].into(),
        };
        BoardCommand::RefreshDueToday(Box::new(DueTodayPlan { request, due }))
    };
    let day = |command| match rig.run(command).made {
        Made::DueToday(day) => day,
        other => panic!("{other:?}"),
    };
    let nothing = rig.refuse(plan(&[]));
    assert!(matches!(nothing, CommandError::DueToday(_)));
    let first = day(plan(&[1]));
    assert_eq!(first.added.len(), 1);
    let second = day(plan(&[1, 2]));
    assert_eq!((second.board, second.added.len()), (first.board, 1));
    // One the user deletes stays away, until it is chosen.
    rig.run(CardCommand::Delete(first.added[0]));
    assert_eq!(day(plan(&[1, 2])).added, []);
    let add = |chosen| BoardCommand::AddDueIssues {
        board: first.board,
        issues: vec![issue(1, "Due")],
        chosen,
    };
    assert_eq!(rig.run(add(false)).made, Made::Cards(vec![]));
    let Made::Cards(added) = rig.run(add(true)).made else {
        panic!("no cards");
    };
    let titles = |c: &CardId| -> Card { rig.card(*c) };
    assert_eq!(
        added
            .iter()
            .map(titles)
            .map(|c| c.title)
            .collect::<Vec<_>>(),
        ["Due"]
    );
    let pushes = errands(&rig.heard());
    assert!(
        pushes.iter().all(|e| !matches!(e, Errand::PushToLinear(_))),
        "{pushes:?}"
    );
}
