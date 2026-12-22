//! Saving the sheet: a board changed as one step, or a new one made and then filled in. Off the UI thread, as a picture
//! is a file and a new board may ask Linear first.

use std::convert::Infallible;

use clawban_domain::ids::BoardId;
use clawban_engine::command::{
    BoardCommand, BoardDraft, BoardField, ColumnsDraft, Command, DueTodayPlan, Made, PanelEdit,
    UiCommand,
};
use clawban_engine::crew::{CrewError, start_captain, start_captain_with_minion};
use clawban_engine::engine::Engine;
use clawban_engine::outbound::Answer;
use clawban_engine::services::Desk;
use clawban_integrations::linear::due_today;
use clawban_kit::ui::{Toast, ToastTone};
use clawban_store::settings::ui_state::PanelTab;
use rune::Tx;

use super::draft::{Draft, Kind};
use super::state;
use crate::screens::bridge::act::Sent;
use crate::screens::settings::outside::{Outside, Refused};
use crate::shell::route::Over;
use crate::shell::state::AppState;

/// What was saved.
struct Saved {
    board: BoardId,
    /// Something outside Clawban that wasn't done, as the app isn't live.
    withheld: Option<Refused>,
    crew: Crew,
}

/// Who starts on a new board once it is made.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Crew {
    Nobody,
    Captain,
    CaptainAndMinion,
}

/// Everything the work needs, so it reads no screen.
struct Work {
    engine: Engine,
    outside: Outside,
    /// The board as it changes, or as it will be made.
    how: How,
    /// The repo whose t3.json changes.
    clove: Option<(bool, String)>,
}

enum How {
    Change(BoardId),
    Make(Box<BoardDraft>, Option<clawban_domain::ids::LinearTeamId>),
    Day(Box<due_today::Request>),
}

pub fn save(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let settings = app.settings();
    let outside = Outside::of(app);
    let state = state(app);
    if state.saving || !state.can_save() {
        return;
    }
    let draft = &state.draft;
    let how = match (draft.board, draft.kind) {
        (Some(board), _) => How::Change(board),
        (None, Kind::DueDay) => match draft.day_request(&settings) {
            Some(request) => How::Day(Box::new(request)),
            None => return,
        },
        (None, kind) => {
            let mut fields = draft.new_fields(&settings);
            let is_linear = kind == Kind::Linear;
            if is_linear {
                fields.push(BoardField::Linear(state.linear.link(draft)));
            }
            let columns = ColumnsDraft::These(draft.new_columns());
            let board = BoardDraft {
                name: draft.name.text.clone(),
                columns,
                fields,
            };
            How::Make(Box::new(board), draft.team.clone().filter(|_| is_linear))
        }
    };
    let folder = draft.agents.folder().map(str::to_owned);
    let clove = draft
        .agents
        .t3_clove
        .filter(|_| draft.agents.on)
        .zip(folder);
    let work = Work {
        engine,
        outside,
        how,
        clove,
    };
    let draft = draft.clone();
    let is_new = draft.is_new();
    state.saving = true;
    state.error = None;
    let asked = state.ask();
    app.in_background(
        move || work.run(&draft),
        move |app, saved, tx| finish(app, asked, is_new, saved, tx),
        tx,
    );
}

fn finish(
    app: &mut AppState,
    asked: u64,
    is_new: bool,
    saved: Result<Saved, Refused>,
    tx: &mut Tx,
) {
    let state = state(app);
    let is_current = state.is_current(asked);
    state.saving &= !is_current;
    match saved {
        Ok(saved) => {
            if is_current {
                app.sheet = None;
            }
            if is_new && is_current {
                app.over = Over::Nothing;
                app.selected = Some(saved.board);
                app.card = None;
            }
            if let Some(Refused::DryRun(notice)) = saved.withheld {
                app.show_toast(notice.toast(), tx);
            }
            if saved.crew != Crew::Nobody {
                start_crew(app, saved.crew, saved.board, tx);
            }
        }
        Err(why) if is_current => state.error = Some(why),
        // The sheet is gone, but what didn't work mustn't go unsaid.
        Err(Refused::DryRun(notice)) => app.show_toast(notice.toast(), tx),
        Err(Refused::Because(why)) => {
            let toast = Toast::new(ToastTone::Warning, "The board wasn't saved");
            app.show_toast(toast.detail(why), tx);
        }
    }
    app.settle(tx);
}

/// Why the captain and why the minion didn't start.
type Failures = (Option<CrewError>, Option<CrewError>);

/// Starts the new board's crew, after the sheet is gone.
fn start_crew(app: &mut AppState, crew: Crew, board: BoardId, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let has_minion = crew == Crew::CaptainAndMinion;
    let would_have = if has_minion {
        "start a captain and a minion on the new board"
    } else {
        "start a captain on the new board"
    };
    if has_minion && app.is_live() {
        let edit = PanelEdit::OpenOn(PanelTab::Chat);
        app.apply(UiCommand::Panel { board, edit }, tx);
    }
    let start = move |desk: &Desk| {
        let out = &desk.tools.out;
        let (captain, minion) = if has_minion {
            start_captain_with_minion(&engine, out, board)
        } else {
            (start_captain(&engine, out, board, None), None)
        };
        Ok::<_, Infallible>(match captain {
            Ok(Answer::DryRun) => Answer::DryRun,
            // Who didn't start is told apart below.
            Ok(Answer::Done(_)) => Answer::Done((None, minion)),
            Err(why) => Answer::Done((Some(why), minion)),
        })
    };
    let done = |app: &mut AppState, started: Sent<Failures>, tx: &mut Tx| {
        if let Sent::Done((captain, minion)) = started
            && let Some((title, why)) = captain_trouble(captain.as_ref(), minion.as_ref())
        {
            app.show_toast(Toast::new(ToastTone::Warning, title).detail(why), tx);
        }
        app.settle(tx);
    };
    app.act_outside(would_have, start, done, tx);
}

pub(super) fn captain_trouble(
    captain: Option<&CrewError>,
    minion: Option<&CrewError>,
) -> Option<(&'static str, String)> {
    let captain = captain.map(|why| {
        let title = "Made the board, but the captain didn't start";
        (title, why.to_string())
    });
    captain.or_else(|| {
        let title = "Started the captain without a minion";
        Some((title, format!("Couldn't start the minion: {}", minion?)))
    })
}

impl Work {
    fn run(self, draft: &Draft) -> Result<Saved, Refused> {
        let mut withheld = None;
        if let Some((on, folder)) = &self.clove {
            match self.outside.set_clove(&self.engine, *on, folder) {
                Ok(()) => {}
                Err(notice @ Refused::DryRun(_)) => withheld = Some(notice),
                Err(why) => return Err(why),
            }
        }
        let engine = &self.engine;
        let mut crew = Crew::Nobody;
        let board = match self.how {
            How::Change(board) => {
                let view = engine.view();
                let now = view.board(board);
                let now = now.ok_or_else(|| Refused::because("The board was deleted."))?;
                let mut commands = draft.changes(now, &engine.settings());
                commands.extend(picture(draft, board));
                engine.apply_all(commands).map_err(Refused::because)?;
                board
            }
            How::Make(mut new, team) => {
                if let Some(team) = team {
                    let states = self.outside.states(&team)?;
                    new.columns = ColumnsDraft::Workflow(states);
                }
                let made = apply(engine, BoardCommand::Create(new))?;
                let Made::Board(board) = made else {
                    return Err(Refused::because("The board wasn't made."));
                };
                let review = BoardCommand::SetReviewBoard(board, draft.is_review);
                let review = draft.is_review.then(|| review.into());
                fill_in(engine, draft, board, review)?;
                if draft.kind == Kind::Linear && draft.starts_captain && draft.agents.on {
                    crew = Crew::CaptainAndMinion;
                }
                board
            }
            How::Day(request) => {
                let is_new = {
                    let view = engine.view();
                    let boards: Vec<_> = view.boards().into_iter().cloned().collect();
                    due_today::board_for(&boards, request.day).is_none()
                };
                let due = self
                    .outside
                    .due(request.day, request.include_overdue, is_new)?;
                let plan = DueTodayPlan {
                    request: *request,
                    due,
                };
                let made = apply(engine, BoardCommand::RefreshDueToday(Box::new(plan)))?;
                let Made::DueToday(made) = made else {
                    return Err(Refused::because("The board wasn't made."));
                };
                if is_new {
                    let edit = |field| BoardCommand::Edit(made.board, field).into();
                    // Its workspace may come from the last day board, so that stays as it was made.
                    let fields = draft.new_fields(&engine.settings()).into_iter();
                    let own = fields.filter(|field| {
                        matches!(
                            field,
                            BoardField::Symbol(_)
                                | BoardField::Icon(_)
                                | BoardField::AutoSettleOnDone(_)
                                | BoardField::PrLabels(_)
                        )
                    });
                    let review = BoardCommand::SetReviewBoard(made.board, true).into();
                    let review = draft.is_review.then_some(review);
                    fill_in(engine, draft, made.board, own.map(edit).chain(review))?;
                }
                if made.wants_captain && engine.settings().due_today.start_captain {
                    crew = Crew::Captain;
                }
                made.board
            }
        };
        // Columns got their ids only now.
        let view = engine.view();
        let colors = view.board(board).map(|b| draft.new_colors(b));
        if let Some(colors) = colors.filter(|c| !c.is_empty() && draft.kind == Kind::Personal) {
            engine.apply_all(colors).map_err(Refused::because)?;
        }
        Ok(Saved {
            board,
            withheld,
            crew,
        })
    }
}

fn apply(engine: &Engine, command: BoardCommand) -> Result<Made, Refused> {
    let outcome = engine.apply(command).map_err(Refused::because)?;
    Ok(outcome.made)
}

fn picture(draft: &Draft, board: BoardId) -> Option<Command> {
    let image = draft.picture_to_save()?.clone();
    Some(BoardCommand::SetIconImage { board, image }.into())
}

fn fill_in(
    engine: &Engine,
    draft: &Draft,
    board: BoardId,
    more: impl IntoIterator<Item = Command>,
) -> Result<(), Refused> {
    let commands = more.into_iter().chain(picture(draft, board));
    engine.apply_all(commands).map_err(Refused::because)?;
    Ok(())
}
