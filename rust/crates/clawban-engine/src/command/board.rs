//! Boards: making, naming, ordering and setting them up, their columns, watched pull requests and review settings.

use std::collections::BTreeMap;

use clawban_domain::board::column::{Column, ColumnRole, reordered};
use clawban_domain::board::icon::ImageKind;
use clawban_domain::board::review::{
    BoardReviewAction, PrName, ReviewBuddy, ReviewConfig, ReviewPr, ReviewPreset,
};
use clawban_domain::board::workspace::{
    ByRole, RexCliChoice, RexWorkspace, T3Workspace, ThreadModel,
};
use clawban_domain::board::{Board, BoardIcon, LinearLink, PERSONAL_COLUMNS, PROJECT_COLUMNS};
use clawban_domain::card::{Card, title};
use clawban_domain::color::HexColor;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, BuddyId, CardId, ColumnId, ThreadId};
use clawban_domain::pr::labels;
use clawban_domain::pr::watch::PrWatch;
use clawban_domain::time::Timestamp;
use clawban_integrations::linear::due_today::{self, Due, Request, Take};
use clawban_integrations::linear::model::{IssueDetail, WorkflowState};
use clawban_integrations::linear::sync::columns::reconcile;
use clawban_store::workspace::Boards;

use super::card_move::{self, By, MoveTo};
use super::{CommandError, DueTodayMade, Made};
use crate::engine::Draft;

/// A new board.
#[derive(Clone, Debug)]
pub struct BoardDraft {
    pub name: String,
    pub columns: ColumnsDraft,
    pub fields: Vec<BoardField>,
}

#[derive(Clone, Debug)]
pub enum ColumnsDraft {
    /// To Do, Doing, Done.
    Personal,
    /// Backlog, To Do, In Progress, In Review, Done.
    Project,
    These(Vec<(String, ColumnRole)>),
    /// A Linear team's workflow, which the columns follow from then on.
    Workflow(Vec<WorkflowState>),
}

/// One thing Board Settings can change.
#[derive(Clone, Debug)]
pub enum BoardField {
    Symbol(String),
    /// An image goes in with [`BoardCommand::SetIconImage`].
    Icon(Option<BoardIcon>),
    Linear(Option<LinearLink>),
    T3(Option<T3Workspace>),
    Rex(Option<RexWorkspace>),
    /// The captain hears when an agent finishes.
    NotifyCaptain(bool),
    CaptainInstructions(Option<String>),
    AutoSettleOnDone(bool),
    /// What the "Create Linear ticket" switch of new sessions starts at. Only a Linear board remembers it.
    CreateTicketForSessions(bool),
    PrLabels(Vec<String>),
    PrLabelError(Option<String>),
    /// The models of the board's T3 threads.
    Models(Option<ByRole<ThreadModel>>),
    /// The models of the board's Rex agents.
    RexModels(Option<ByRole<RexCliChoice>>),
}

/// One thing a column can have changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnField {
    /// Not on a Linear board: the next sync would undo it.
    Name(String),
    /// Clawban's own colour. Text that isn't one clears it.
    Color(Option<String>),
    Hidden(bool),
    Collapsed(bool),
}

/// The tickets due on a day, and the board to make for them if there is none.
#[derive(Clone, Debug)]
pub struct DueTodayPlan {
    pub request: Request,
    pub due: Due,
}

#[derive(Clone, Debug)]
pub enum WatchEdit {
    /// Watches a pull request, in place of the watch the same thread had on it.
    Add(PrWatch),
    /// Leaves only these: after a poll, or when some are done with.
    Keep(Vec<PrWatch>),
    /// Whoever had the old thread has a new one. Of two watches on one pull request, one stays.
    Rekey { from: ThreadId, to: ThreadId },
}

/// One thing that can change on a review board.
#[derive(Clone, Debug)]
pub enum ReviewEdit {
    Queries(Vec<String>),
    Pinned(Vec<ReviewPr>),
    HiddenRepos(Vec<String>),
    ShowsOwn(bool),
    Hidden(Vec<ReviewPr>),
    Selected(Option<ReviewPr>),
    ShowsKanban(bool),
    ChatHidden(bool),
    Thread(PrName, Option<CoordinatorThread>),
    Actions(Option<Vec<BoardReviewAction>>),
    Buddies(Vec<ReviewBuddy>),
    ActiveBuddy(Option<BuddyId>),
    Viewed(PrName, Vec<String>),
    RepoOrder(Vec<String>),
    CollapsedRepos(Vec<String>),
    Seen(BTreeMap<PrName, Timestamp>),
}

#[derive(Clone, Debug)]
pub enum BoardCommand {
    /// Adds a board below the others.
    Create(Box<BoardDraft>),
    /// "Needs My Review" or "My PRs". There is one of each, so a second one finds the first.
    AddReviewBoard(ReviewPreset),
    /// The first start: a board that shows how it works. Does nothing once there is a board.
    Seed,
    /// Makes the day's "Due Today" board, or adds the tickets it doesn't have.
    RefreshDueToday(Box<DueTodayPlan>),
    /// Adds tickets to a "Due Today" board. With `chosen`, also those the user had deleted from it.
    AddDueIssues {
        board: BoardId,
        issues: Vec<IssueDetail>,
        chosen: bool,
    },
    /// Renames it in Clawban only: a linked Linear project keeps its name.
    Rename(BoardId, String),
    Edit(BoardId, BoardField),
    /// Makes an image the board's icon.
    SetIconImage {
        board: BoardId,
        image: Vec<u8>,
    },
    /// Marks the board completed (the first time counts), or reopens it.
    SetCompleted(BoardId, bool),
    /// The sidebar's order, first to last.
    Reorder(Vec<BoardId>),
    /// Deletes the board with its cards and missions. What it had in Linear stays there.
    Delete(BoardId),
    EditColumn {
        board: BoardId,
        column: ColumnId,
        field: ColumnField,
    },
    /// Puts a column at `index` among the `shown` ones, or among those that aren't hidden.
    MoveColumn {
        board: BoardId,
        column: ColumnId,
        index: usize,
        shown: Option<Vec<ColumnId>>,
    },
    /// The columns as Board Settings leaves them; those without an id are new. Cards of a removed one go to the first.
    SetColumns {
        board: BoardId,
        columns: Vec<(Option<ColumnId>, String, ColumnRole)>,
    },
    Watch(BoardId, WatchEdit),
    /// Turns the board into a review board, or back into a plain one.
    SetReviewBoard(BoardId, bool),
    EditReview(BoardId, Box<ReviewEdit>),
    /// Review boards from before there were two kinds take the kind that fits, if no board has it.
    AdoptReviewBoards,
}

impl BoardCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        match self {
            Self::Create(board) => return Ok(Made::Board(create(draft, *board)?)),
            Self::AddReviewBoard(preset) => {
                return add_review_board(draft, preset).map(Made::Board);
            }
            Self::Seed => return seed(draft),
            Self::RefreshDueToday(plan) => return refresh_due_today(draft, &plan),
            Self::AddDueIssues {
                board,
                issues,
                chosen,
            } => return add_due_issues(draft, board, &issues, chosen),
            Self::Rename(board, name) => {
                draft.board_mut(board)?.name = title::typed(&name).ok_or(CommandError::NoName)?;
            }
            Self::Edit(board, field) => edit(draft, board, field)?,
            Self::SetIconImage { board, image } => set_icon_image(draft, board, image)?,
            Self::SetCompleted(board, completed) => {
                let now = draft.now;
                let board = draft.board_mut(board)?;
                board.completed_at = completed.then(|| board.completed_at.unwrap_or(now));
            }
            Self::Reorder(ids) => {
                for (order, id) in (0_u32..).zip(ids) {
                    draft.board_mut(id)?.sort_order = f64::from(order);
                }
            }
            Self::Delete(board) => delete(draft, board)?,
            Self::EditColumn {
                board,
                column,
                field,
            } => edit_column(draft.board_mut(board)?, column, field)?,
            Self::MoveColumn {
                board,
                column,
                index,
                shown,
            } => move_column(draft.board_mut(board)?, column, index, shown)?,
            Self::SetColumns { board, columns } => set_columns(draft, board, columns)?,
            Self::Watch(board, edit) => watch(draft.board_mut(board)?, edit),
            Self::SetReviewBoard(board, on) => {
                let board = draft.board_mut(board)?;
                board.review = on.then(|| board.review.take().unwrap_or_default());
            }
            Self::EditReview(board, edit) => {
                let review = draft.board_mut(board)?.review.as_mut();
                edit_review(review.ok_or(CommandError::NotAReviewBoard)?, *edit);
            }
            Self::AdoptReviewBoards => adopt_review_boards(&mut draft.work.boards),
        }
        Ok(Made::Nothing)
    }
}

fn next_order(draft: &Draft<'_>) -> f64 {
    let orders = draft.work.boards.iter().map(|b| b.sort_order);
    orders.max_by(f64::total_cmp).map_or(0.0, |last| last + 1.0)
}

fn columns(draft: &mut Draft<'_>, list: &[(&str, ColumnRole)]) -> Vec<Column> {
    let new = |(name, role): &(&str, ColumnRole)| {
        let id = ColumnId::random_from(draft.seed.bytes());
        Column::new(id, *name, *role)
    };
    list.iter().map(new).collect()
}

/// Adds a plain board below the others.
pub(super) fn add(
    draft: &mut Draft<'_>,
    name: &str,
    symbol: &str,
    list: &[(&str, ColumnRole)],
) -> BoardId {
    let id = BoardId::random_from(draft.seed.bytes());
    let mut board = Board::new(id, name, columns(draft, list), draft.now);
    symbol.clone_into(&mut board.symbol);
    board.sort_order = next_order(draft);
    draft.work.boards.push(board);
    id
}

fn create(draft: &mut Draft<'_>, new: BoardDraft) -> Result<BoardId, CommandError> {
    let name = title::typed(&new.name).ok_or(CommandError::NoName)?;
    let symbol = Board::new(BoardId::from_bytes([0; 16]), "", Vec::new(), draft.now).symbol;
    let id = match new.columns {
        ColumnsDraft::Personal => add(draft, &name, &symbol, &PERSONAL_COLUMNS),
        ColumnsDraft::Project => add(draft, &name, &symbol, &PROJECT_COLUMNS),
        ColumnsDraft::These(list) => {
            let list: Vec<_> = list.iter().map(|(n, r)| (n.as_str(), *r)).collect();
            add(draft, &name, &symbol, &list)
        }
        ColumnsDraft::Workflow(states) => {
            let id = add(draft, &name, &symbol, &[]);
            let now = draft.now;
            let seed = &mut *draft.seed;
            if let Some(board) = draft.work.boards.get_mut(id) {
                reconcile(board, &mut [], &states, now, || seed.bytes());
            }
            id
        }
    };
    for field in new.fields {
        edit(draft, id, field)?;
    }
    Ok(id)
}

fn add_review_board(draft: &mut Draft<'_>, preset: ReviewPreset) -> Result<BoardId, CommandError> {
    let has = |b: &&Board| b.review.as_ref().is_some_and(|r| r.preset == Some(preset));
    if let Some(board) = draft.work.boards.iter().find(has) {
        return Ok(board.id);
    }
    let id = add(
        draft,
        preset.board_name(),
        preset.symbol(),
        &PERSONAL_COLUMNS,
    );
    draft.board_mut(id)?.review = Some(preset.config());
    Ok(id)
}

/// The name of the board that a first launch makes.
pub const FIRST_BOARD: &str = "Chores";

fn seed(draft: &mut Draft<'_>) -> Result<Made, CommandError> {
    if !draft.work.boards.is_empty() {
        return Ok(Made::Nothing);
    }
    let id = add(draft, FIRST_BOARD, "house", &PERSONAL_COLUMNS);
    let Some(column) = draft.board(id)?.columns.first().map(|c| c.id) else {
        return Ok(Made::Board(id));
    };
    let hints = [
        ("Drag me to Doing", ""),
        (
            "Make a Linear board from the + button",
            "Connect Linear in Settings (⌘,) first.",
        ),
    ];
    for (order, (title, notes)) in (0_u32..).zip(hints) {
        let card = CardId::random_from(draft.seed.bytes());
        let mut card = Card::new(card, id, column, title, draft.now);
        notes.clone_into(&mut card.notes);
        card.sort_order = f64::from(order);
        draft.work.cards.push(card);
    }
    Ok(Made::Board(id))
}

fn refresh_due_today(draft: &mut Draft<'_>, plan: &DueTodayPlan) -> Result<Made, CommandError> {
    let order = next_order(draft);
    let seed = &mut *draft.seed;
    // The day's own board, and those a new one takes its workspace from.
    let boards = draft.work.boards.iter();
    let boards = boards.filter(|b| b.due_today.is_some() || b.t3.is_some() || b.rex.is_some());
    let boards: Vec<_> = boards.cloned().collect();
    let day = due_today::board_for(&boards, plan.request.day);
    let cards = day.map_or(&[][..], |day| draft.work.cards.on(day.id));
    let done = due_today::refresh(
        &plan.request,
        &plan.due,
        &boards,
        cards,
        &mut || seed.bytes(),
        draft.now,
        draft.zone,
    )?;
    let made = DueTodayMade {
        board: done.board.id,
        added: done.added.iter().map(|c| c.id).collect(),
        summary: done.summary(),
        wants_captain: done.wants_captain(),
    };
    if done.was_created {
        draft.work.boards.push(Board {
            sort_order: order,
            ..done.board
        });
    } else {
        let id = done.board.id;
        *draft.board_mut(id)? = done.board;
    }
    draft.work.cards.extend(done.added);
    Ok(Made::DueToday(made))
}

fn add_due_issues(
    draft: &mut Draft<'_>,
    board: BoardId,
    issues: &[IssueDetail],
    chosen: bool,
) -> Result<Made, CommandError> {
    draft.board(board)?;
    let take = if chosen { Take::Chosen } else { Take::New };
    let seed = &mut *draft.seed;
    let mut added = Vec::new();
    if let Some(board) = draft.work.boards.get_mut(board) {
        let cards = draft.work.cards.on(board.id);
        let ids = &mut || seed.bytes();
        added = due_today::add(board, cards, issues, take, ids, draft.now, draft.zone);
    }
    let ids = added.iter().map(|c| c.id).collect();
    draft.work.cards.extend(added);
    Ok(Made::Cards(ids))
}

fn edit(draft: &mut Draft<'_>, id: BoardId, field: BoardField) -> Result<(), CommandError> {
    let board = draft.board_mut(id)?;
    match field {
        BoardField::Symbol(symbol) => board.symbol = symbol,
        BoardField::Icon(icon) => {
            let old = std::mem::replace(&mut board.icon, icon.clone());
            forget_icon(draft, old, icon.as_ref());
        }
        BoardField::Linear(link) => board.linear = link,
        BoardField::T3(workspace) => board.t3 = workspace,
        BoardField::Rex(workspace) => board.rex = workspace,
        BoardField::NotifyCaptain(on) => board.notify_captain = on,
        BoardField::CaptainInstructions(text) => {
            let text = text.map(|t| t.trim().to_owned());
            board.captain_instructions = text.filter(|t| !t.is_empty());
        }
        BoardField::AutoSettleOnDone(on) => board.auto_settle_on_done = on,
        BoardField::CreateTicketForSessions(on) => {
            if board.linear.is_some() {
                board.create_ticket_for_sessions = on;
            }
        }
        BoardField::PrLabels(names) => {
            let names = labels::normalize(&names);
            if names != board.pr_labels {
                board.pr_labels = names;
                board.pr_label_error = None;
            }
        }
        BoardField::PrLabelError(error) => board.pr_label_error = error,
        BoardField::Models(models) => board.models = models,
        BoardField::RexModels(models) => {
            if let Some(rex) = &mut board.rex {
                rex.models = models;
            }
        }
    }
    Ok(())
}

/// The image of an icon that was replaced goes with it.
fn forget_icon(draft: &mut Draft<'_>, old: Option<BoardIcon>, new: Option<&BoardIcon>) {
    if let Some(BoardIcon::Image { file_name }) = &old
        && old.as_ref() != new
    {
        draft.files.old_icons.push(file_name.clone());
    }
}

fn set_icon_image(
    draft: &mut Draft<'_>,
    board: BoardId,
    image: Vec<u8>,
) -> Result<(), CommandError> {
    let kind = ImageKind::of(&image)?;
    draft.board(board)?;
    let [a, b, c, d, ..] = draft.seed.bytes();
    // A new name each time, so nobody shows a picture kept from the old one.
    let mark = u32::from_be_bytes([a, b, c, d]);
    let file_name = format!("{board}-{mark:08x}.{}", kind.extension());
    draft.files.icons.push((file_name.clone(), image));
    edit(
        draft,
        board,
        BoardField::Icon(Some(BoardIcon::Image { file_name })),
    )
}

fn delete(draft: &mut Draft<'_>, id: BoardId) -> Result<(), CommandError> {
    let board = draft.board_mut(id)?;
    let icon = board.icon.take();
    let canvases: Vec<_> = board.canvases.iter().map(|c| c.id.clone()).collect();
    forget_icon(draft, icon, None);
    draft.files.old_canvas_pages.extend(canvases);
    let work = &mut draft.work;
    work.boards.remove(id);
    work.cards.remove_board(id);
    work.missions.remove(&id);
    work.linear_sync.remove(&id);
    draft.ui.boards.captain_panels.remove(&id);
    draft.ui.boards.scroll_x.remove(&id);
    draft.deleted_boards.push(id);
    Ok(())
}

fn edit_column(
    board: &mut Board,
    column: ColumnId,
    field: ColumnField,
) -> Result<(), CommandError> {
    let is_linear = board.linear.is_some();
    let found = board.columns.iter_mut().find(|c| c.id == column);
    let column = found.ok_or(CommandError::ColumnGone)?;
    match field {
        ColumnField::Name(_) if is_linear => return Err(CommandError::LinearColumn),
        ColumnField::Name(name) => {
            column.name = title::typed(&name).ok_or(CommandError::NoName)?;
        }
        ColumnField::Color(color) => {
            column.custom_color_hex = color.as_deref().and_then(HexColor::parse);
        }
        ColumnField::Hidden(hidden) => column.hidden = hidden,
        ColumnField::Collapsed(collapsed) => column.collapsed = collapsed,
    }
    Ok(())
}

fn move_column(
    board: &mut Board,
    column: ColumnId,
    index: usize,
    shown: Option<Vec<ColumnId>>,
) -> Result<(), CommandError> {
    let all: Vec<_> = board.columns.iter().map(|c| c.id).collect();
    if !all.contains(&column) {
        return Err(CommandError::ColumnGone);
    }
    let shown: Vec<_> = match shown {
        // In the board's order, whatever order they came in.
        Some(shown) => all.iter().copied().filter(|c| shown.contains(c)).collect(),
        None => {
            let shown = board.columns.iter().filter(|c| !c.hidden);
            shown.map(|c| c.id).collect()
        }
    };
    if let Some(order) = reordered(&all, &shown, column, index) {
        let place = |c: &Column| order.iter().position(|id| *id == c.id);
        board.columns.sort_by_key(place);
    }
    Ok(())
}

fn set_columns(
    draft: &mut Draft<'_>,
    id: BoardId,
    list: Vec<(Option<ColumnId>, String, ColumnRole)>,
) -> Result<(), CommandError> {
    let board = draft.board(id)?;
    if board.linear.is_some() {
        return Err(CommandError::LinearColumn);
    }
    let old = board.clone();
    let mut new = Vec::with_capacity(list.len());
    for (column, name, role) in list {
        let name = title::typed(&name).ok_or(CommandError::NoName)?;
        let kept = old.columns.iter().find(|c| Some(c.id) == column);
        new.push(match kept {
            Some(kept) => Column {
                name,
                role,
                ..kept.clone()
            },
            None => Column::new(ColumnId::random_from(draft.seed.bytes()), name, role),
        });
    }
    let first = new.first().ok_or(CommandError::NoColumnLeft)?.id;
    // The move is noted while the old column still has a name.
    let moved: Vec<_> = {
        let mut cards = draft.work.cards.on(id).iter();
        let is_gone = |c: &&Card| new.iter().all(|n| n.id != c.column_id);
        cards.by_ref().filter(is_gone).map(|c| c.id).collect()
    };
    let old_columns = old.columns.into_iter();
    let gone: Vec<_> = old_columns
        .filter(|c| new.iter().all(|n| n.id != c.id))
        .collect();
    let board = draft.board_mut(id)?;
    board.columns = new;
    let kept = board.columns.len();
    board.columns.extend(gone);
    for card in moved {
        let by = By::Other("its column was removed in Board Settings".to_owned());
        card_move::shift(draft, card, MoveTo::Column(first), &by)?;
    }
    draft.board_mut(id)?.columns.truncate(kept);
    Ok(())
}

pub(super) fn watch(board: &mut Board, edit: WatchEdit) {
    let watches = &mut board.watched_prs;
    match edit {
        WatchEdit::Add(watch) => {
            watches.retain(|w| (&w.url, &w.thread_id) != (&watch.url, &watch.thread_id));
            watches.push(watch);
        }
        WatchEdit::Keep(kept) => *watches = kept,
        WatchEdit::Rekey { from, to } => {
            if from == to {
                return;
            }
            let has = watches.iter().filter(|w| w.thread_id == to);
            let mut seen: Vec<_> = has.map(|w| w.url.clone()).collect();
            watches.retain_mut(|w| {
                if w.thread_id != from {
                    return true;
                }
                if seen.contains(&w.url) {
                    return false;
                }
                seen.push(w.url.clone());
                w.thread_id = to.clone();
                true
            });
        }
    }
}

fn edit_review(review: &mut ReviewConfig, edit: ReviewEdit) {
    match edit {
        ReviewEdit::Queries(queries) => review.queries = queries,
        ReviewEdit::Pinned(prs) => review.pinned = prs,
        ReviewEdit::HiddenRepos(repos) => review.hidden_repos = repos,
        ReviewEdit::ShowsOwn(on) => review.shows_own = on,
        ReviewEdit::Hidden(prs) => review.hidden = prs,
        ReviewEdit::Selected(pr) => review.selected = pr,
        ReviewEdit::ShowsKanban(on) => review.shows_kanban = on,
        ReviewEdit::ChatHidden(on) => review.chat_hidden = on,
        ReviewEdit::Thread(pr, Some(thread)) => {
            review.threads.insert(pr, thread);
        }
        ReviewEdit::Thread(pr, None) => {
            review.threads.remove(&pr);
        }
        ReviewEdit::Actions(actions) => review.actions = actions,
        ReviewEdit::Buddies(buddies) => review.buddies = buddies,
        ReviewEdit::ActiveBuddy(buddy) => review.active_buddy = buddy,
        ReviewEdit::Viewed(pr, files) if files.is_empty() => {
            review.viewed.remove(&pr);
        }
        ReviewEdit::Viewed(pr, files) => {
            review.viewed.insert(pr, files);
        }
        ReviewEdit::RepoOrder(repos) => review.repo_order = repos,
        ReviewEdit::CollapsedRepos(repos) => review.collapsed_repos = repos,
        ReviewEdit::Seen(seen) => review.seen = Some(seen),
    }
}

fn adopt_review_boards(boards: &mut Boards) {
    let presets = boards.iter().filter_map(|b| b.review.as_ref()?.preset);
    let mut taken: Vec<_> = presets.collect();
    let old = boards.iter().filter_map(|b| {
        let review = b.review.as_ref().filter(|r| r.preset.is_none())?;
        Some((b.id, ReviewPreset::fitting(review)))
    });
    for (id, fitting) in old.collect::<Vec<_>>() {
        if !taken.contains(&fitting) {
            let review = boards.get_mut(id).and_then(|b| b.review.as_mut());
            if let Some(review) = review {
                review.preset = Some(fitting);
                taken.push(fitting);
            }
        }
    }
}
