//! The board of the user's Linear tickets due today: made in the morning if they want that, and topped up during the
//! day.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use clawban_domain::board::DueTodayLink;
use clawban_domain::board::workspace::{ByRole, RexCliChoice, ThreadModel};
use clawban_domain::ids::BoardId;
use clawban_domain::time::Timestamp;
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::dates::Day;
use clawban_integrations::linear::due_today::{self, Missing, Request, Workspace};

use super::AskLinear;
use crate::command::{BoardCommand, CommandError, DueTodayMade, DueTodayPlan, Made};
use crate::crew::start_captain;
use crate::engine::Engine;
use crate::outbound::Outbound;
use crate::query::View;
use crate::services::PANICKED;

/// After the launch, so the first sync goes first.
const FIRST: Duration = Duration::from_secs(20);
/// From one look to the next.
const EVERY: Duration = Duration::from_secs(600);

/// Where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Waiting { until: Instant },
    Building,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Some time passed.
    Woke,
    /// Somebody wants the board now.
    Asked,
    Finished,
}

/// The next state, and whether to build now.
fn step(state: State, step: Step, now: Instant) -> (State, bool) {
    match (state, step) {
        (State::Waiting { until }, Step::Woke) if now >= until => (State::Building, true),
        (State::Waiting { .. }, Step::Asked) => (State::Building, true),
        (State::Building, Step::Finished) => {
            let until = now + EVERY;
            (State::Waiting { until }, false)
        }
        _ => (state, false),
    }
}

/// What the user or an agent asked for. The empty parts come from the settings, or from an earlier day's board.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    /// Today, unless it says another.
    pub day: Option<Day>,
    pub include_overdue: Option<bool>,
    pub name: Option<String>,
    pub instructions: Option<String>,
    pub workspace: Option<Workspace>,
    pub models: ByRole<ThreadModel>,
    pub rex_models: ByRole<RexCliChoice>,
    pub without_captain: bool,
}

/// Why there is no board.
#[derive(Debug, thiserror::Error)]
pub enum DueTodayFailed {
    #[error("Already building today's board.")]
    Busy,
    #[error("Connect Linear in Settings first.")]
    NotConnected,
    /// It panicked.
    #[error("{PANICKED}")]
    Broke,
    #[error(transparent)]
    Linear(#[from] LinearError),
    #[error(transparent)]
    Refused(#[from] CommandError),
}

/// How it went the last time, for the settings to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub at: Option<Timestamp>,
    /// "Added 2 new tickets."
    pub outcome: Option<String>,
    pub error: Option<String>,
}

pub struct DueToday {
    engine: Engine,
    out: Outbound,
    linear: AskLinear,
    state: Mutex<State>,
    report: Mutex<Report>,
}

/// The day's board, if there is one.
fn board_of(view: &View, day: Day) -> Option<&DueTodayLink> {
    let day = day.to_string();
    let boards = view.workspace().boards.iter();
    let mut links = boards.filter_map(|board| board.due_today.as_ref());
    links.find(|link| link.day == day)
}

impl DueToday {
    pub fn new(engine: Engine, out: Outbound, linear: AskLinear) -> Self {
        let until = engine.ports().clock.instant() + FIRST;
        Self {
            engine,
            out,
            linear,
            state: Mutex::new(State::Waiting { until }),
            report: Mutex::default(),
        }
    }

    pub fn report(&self) -> Report {
        let report = self.report.lock().unwrap_or_else(PoisonError::into_inner);
        report.clone()
    }

    pub fn is_building(&self) -> bool {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        *state == State::Building
    }

    fn step(&self, event: Step) -> bool {
        let now = self.engine.ports().clock.instant();
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let builds;
        (*state, builds) = step(*state, event, now);
        builds
    }

    fn today(&self) -> Day {
        Day::of(self.engine.now(), &*self.engine.ports().zone)
    }

    /// Builds today's board if it is time and the user wants that. One that is there gets new tickets either way.
    pub fn tick(&self) {
        if !self.step(Step::Woke) {
            return;
        }
        let _ = self.finish(|| {
            let view = self.engine.view();
            let is_there = || board_of(&view, self.today()).is_some();
            let is_wanted = self.engine.settings().due_today.auto || is_there();
            if (self.linear)().is_some() && is_wanted {
                self.build(Ask::default())?;
            }
            Ok(())
        });
    }

    /// Builds the day's board, or adds newly due tickets to it. Blocks until that is done and its captain has started.
    pub fn run(&self, ask: Ask) -> Result<DueTodayMade, DueTodayFailed> {
        if !self.step(Step::Asked) {
            return Err(DueTodayFailed::Busy);
        }
        self.finish(|| self.build(ask))
    }

    /// Does the work, and can be asked again however it ended.
    fn finish<T>(
        &self,
        work: impl FnOnce() -> Result<T, DueTodayFailed>,
    ) -> Result<T, DueTodayFailed> {
        let done = self.engine.care().once("the board of the day", work);
        let done = done.unwrap_or_else(|| {
            let mut report = self.report();
            report.error = Some(PANICKED.to_owned());
            self.tell(report);
            Err(DueTodayFailed::Broke)
        });
        self.step(Step::Finished);
        done
    }

    fn tell(&self, mut report: Report) {
        report.at = Some(self.engine.now());
        *self.report.lock().unwrap_or_else(PoisonError::into_inner) = report;
    }

    fn build(&self, ask: Ask) -> Result<DueTodayMade, DueTodayFailed> {
        let starts_captain = !ask.without_captain;
        let made = self.fill(ask);
        let mut report = self.report();
        match &made {
            Ok(made) => {
                report.outcome = Some(made.summary.clone());
                report.error = None;
                if starts_captain
                    && made.wants_captain
                    && self.engine.settings().due_today.start_captain
                    && let Err(why) = start_captain(&self.engine, &self.out, made.board, None)
                {
                    let why = format!("Built the board, but the captain didn't start: {why}");
                    report.error = Some(why);
                }
            }
            Err(why) => report.error = Some(why.to_string()),
        }
        self.tell(report);
        made
    }

    fn fill(&self, ask: Ask) -> Result<DueTodayMade, DueTodayFailed> {
        let linear = (self.linear)().ok_or(DueTodayFailed::NotConnected)?;
        let settings = self.engine.settings();
        let day = ask.day.unwrap_or_else(|| self.today());
        let view = self.engine.view();
        let there = board_of(&view, day);
        let include_overdue = ask
            .include_overdue
            .or(there.map(|link| link.include_overdue))
            .unwrap_or(settings.due_today.include_overdue);
        let due = linear.due(day, include_overdue, there.is_none())?;
        let given = ask.instructions.filter(|text| !text.trim().is_empty());
        let instructions = given.unwrap_or_else(|| settings.due_today.instructions.clone());
        let request = Request {
            day,
            include_overdue,
            name: ask.name,
            instructions: Some(instructions),
            workspace: ask.workspace,
            models: ask.models,
            rex_models: ask.rex_models,
        };
        let plan = Box::new(DueTodayPlan { request, due });
        match self.engine.apply(BoardCommand::RefreshDueToday(plan))?.made {
            Made::DueToday(made) => Ok(made),
            _ => Err(CommandError::BoardGone.into()),
        }
    }

    /// The tickets due on a board's day that aren't on it, for the user to pick from: new ones, and ones they deleted.
    pub fn missing(&self, board: BoardId) -> Result<Vec<Missing>, DueTodayFailed> {
        let linear = (self.linear)().ok_or(DueTodayFailed::NotConnected)?;
        let view = self.engine.view();
        let board = view.board(board).ok_or(CommandError::BoardGone)?;
        let Some(link) = &board.due_today else {
            return Ok(Vec::new());
        };
        let day = link.day.parse().unwrap_or_else(|_| self.today());
        let issues = linear.due_issues(day, link.include_overdue)?;
        let cards = view.workspace().cards.on(board.id);
        Ok(due_today::missing(board, cards, issues))
    }
}
