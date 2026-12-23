//! Keeps boards and Linear the same: when to sync, and one pass after the other.
//!
//! What a pass has to do is worked out in [`clawban_integrations::linear::sync`]; here it is given the board, its
//! changes go through the gate, and what came of them is put in the workspace.

pub mod due_today;
mod pass;
mod reader;
pub mod suggest;

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use clawban_domain::board::column::ColumnRole;
use clawban_domain::ids::{BoardId, LinearIssueId, MissionId};
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::sync::Op;
use clawban_integrations::linear::sync::columns::follow_move;
use clawban_integrations::linear::sync::schedule::{self, Effect, Event as Step, State};

use crate::automation::log::Log;
use crate::command::{LinearCommand, SettingsCommand};
use crate::engine::Engine;
use crate::events::{Change, Errand, Event};
use crate::outbound::{Answer, MilestoneWrite, Outbound};
use pass::PassError;

pub use reader::LinearReader;

/// Asks for the user's Linear, which comes and goes with their key.
pub type AskLinear = Arc<dyn Fn() -> Option<LinearReader> + Send + Sync>;

/// A card that only refers to an issue changed column.
struct Moved {
    issue: LinearIssueId,
    role: ColumnRole,
    column: String,
}

/// What was asked for since the last look.
#[derive(Default)]
struct Asked {
    edited: bool,
    now: bool,
    moves: VecDeque<Moved>,
}

/// What a dry run wrote down already. It is worked out again in every pass, and once is enough.
#[derive(Default)]
struct Withheld {
    boards: HashMap<BoardId, Vec<Op>>,
    missions: HashMap<MissionId, MilestoneWrite>,
}

/// The sync with Linear. One thread calls [`Syncer::tick`].
pub struct Syncer {
    engine: Engine,
    out: Outbound,
    linear: AskLinear,
    log: Log,
    asked: Arc<Mutex<Asked>>,
    state: Mutex<State>,
    withheld: Mutex<Withheld>,
    has_team_keys: Mutex<bool>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Syncer {
    /// Hears of every edit from now on.
    pub fn new(engine: Engine, out: Outbound, linear: AskLinear) -> Self {
        let asked = Arc::<Mutex<Asked>>::default();
        let heard = Arc::downgrade(&asked);
        engine.listen(move |event| {
            let Some(asked) = heard.upgrade() else {
                return false;
            };
            match event {
                Event::Errand(Errand::PushToLinear(_)) => lock(&asked).edited = true,
                Event::Errand(Errand::MoveReferencedIssue {
                    issue,
                    role,
                    column,
                }) => lock(&asked).moves.push_back(Moved {
                    issue: issue.clone(),
                    role: *role,
                    column: column.clone(),
                }),
                _ => {}
            }
            true
        });
        Self {
            log: Log::new(&engine, "sync.log"),
            engine,
            out,
            linear,
            asked,
            state: Mutex::default(),
            withheld: Mutex::default(),
            has_team_keys: Mutex::default(),
        }
    }

    /// The user wants a pass now.
    pub fn sync_now(&self) {
        lock(&self.asked).now = true;
    }

    pub fn is_syncing(&self) -> bool {
        matches!(*lock(&self.state), State::Running { .. })
    }

    /// Does what is due. Blocks for as long as a pass takes.
    pub fn tick(&self) {
        let Asked { edited, now, moves } = std::mem::take(&mut *lock(&self.asked));
        let Some(linear) = (self.linear)() else {
            self.step(Step::Stop);
            return;
        };
        let care = self.engine.care();
        for moved in moves {
            care.once("a move in Linear", || self.follow(&linear, &moved));
        }
        let is_stopped = matches!(*lock(&self.state), State::Stopped);
        let events = [
            is_stopped.then_some(Step::Start),
            edited.then_some(Step::Edited),
            now.then_some(Step::SyncNow),
            Some(Step::Woke),
        ];
        for event in events.into_iter().flatten() {
            if self.step(event) == Effect::Run {
                self.engine.announce(Change::SyncChanged);
                // One that panicked is over too, or there would never be another.
                let retry_after = care.once("a sync with Linear", || self.sync(&linear));
                let retry_after = retry_after.flatten();
                self.step(Step::Finished { retry_after });
                self.engine.announce(Change::SyncChanged);
                // It took in everything that was asked for before.
                return;
            }
        }
    }

    fn step(&self, event: Step) -> Effect {
        let now = self.engine.ports().clock.instant();
        let mut state = lock(&self.state);
        let effect;
        (*state, effect) = schedule::step(*state, event, now);
        effect
    }

    /// One pass over every board. Returns how long Linear wants to be left alone, if it does.
    fn sync(&self, linear: &LinearReader) -> Option<Duration> {
        self.read_team_keys(linear);
        let view = self.engine.view();
        {
            // Only a pass adds any, so none is of something newer than the view.
            let mut withheld = lock(&self.withheld);
            withheld.boards.retain(|id, _| view.board(*id).is_some());
            withheld
                .missions
                .retain(|id, _| view.mission(*id).is_some());
        }
        let boards = view.workspace().boards.iter();
        let boards: Vec<_> = boards.filter(|b| b.linear.is_some()).collect();
        for board in boards {
            let error = match self.pass(linear, board.id) {
                Ok(pass::Passed::Synced) => None,
                // Linear lacks what this dry run didn't send, so the board isn't in sync.
                Ok(pass::Passed::Withheld) | Err(PassError::Gone(_)) => continue,
                Err(why) => Some(why),
            };
            if let Some(why) = &error {
                self.log.note(&format!("{}: {why}", board.name));
            }
            let _ = self.engine.apply(LinearCommand::Finished {
                board: board.id,
                error: error.as_ref().map(ToString::to_string),
            });
            if let Some(PassError::Linear(LinearError::RateLimited { until })) = error {
                // The other boards would only be told the same.
                let wait = until.map_or(schedule::INTERVAL, |until| {
                    let millis = until.unix_millis() - self.engine.now().unix_millis();
                    Duration::from_millis(u64::try_from(millis).unwrap_or_default())
                });
                return Some(wait);
            }
        }
        None
    }

    /// Reads which teams there are once per launch, to tell a ticket (`PLA-7`) from `UTF-8`.
    fn read_team_keys(&self, linear: &LinearReader) {
        if *lock(&self.has_team_keys) {
            return;
        }
        let Ok(teams) = linear.teams() else { return };
        let mut keys: Vec<_> = teams.iter().map(|t| t.key.to_uppercase()).collect();
        keys.sort();
        keys.dedup();
        let mut settings = self.engine.settings().linear.clone();
        if settings.team_keys != keys {
            settings.team_keys = keys;
            let _ = self
                .engine
                .apply(SettingsCommand::Linear(Box::new(settings)));
        }
        *lock(&self.has_team_keys) = true;
    }

    /// Sets the issue to the state that is named like the card's column, else the one for the column's role. When its
    /// team has neither, or Linear refuses, the issue stays as it is.
    fn follow(&self, linear: &LinearReader, moved: &Moved) {
        let Moved {
            issue,
            role,
            column,
        } = moved;
        let states = match linear.issue_team_states(issue) {
            Ok(states) => states.into_iter().map(|s| s.state).collect::<Vec<_>>(),
            Err(why) => {
                let line = format!("{issue}: couldn't update Linear state: {why}");
                return self.log.note(&line);
            }
        };
        let Some(state) = follow_move(&states, column, *role) else {
            let line = format!("{issue}: no Linear state for {}", role.label());
            return self.log.note(&line);
        };
        match self.out.move_issue(issue, state) {
            Ok(Answer::Done(())) => self
                .log
                .note(&format!("{issue}: Linear state → {}", state.name)),
            Ok(Answer::DryRun) => {}
            Err(why) => {
                let line = format!("{issue}: couldn't update Linear state: {why}");
                self.log.note(&line);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod fakes;
#[cfg(test)]
mod tests;
