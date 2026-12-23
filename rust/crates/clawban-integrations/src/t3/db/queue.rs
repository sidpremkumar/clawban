//! Messages waiting behind a thread's running turn: T3's own queue, whoever sent them.

use clawban_domain::chat::provenance::Provenance;
use clawban_domain::ids::ThreadId;

use super::{Database, DbError, flag, text};
use crate::t3::command::{Command, RunId};
use crate::t3::legacy;

const QUEUED: &str = include_str!("sql/queued_runs.sql");
const ACTIVE: &str = include_str!("sql/active_run.sql");

/// A message that waits for its turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedRun {
    pub id: RunId,
    /// `None` until T3 has recorded it.
    pub text: Option<String>,
    /// T3 delivers it by itself, such as a delegated task finishing. It can't be steered in or started early.
    pub automatic: bool,
}

impl QueuedRun {
    /// One of Clawban's own event messages to a coordinator.
    pub fn is_clawban_event(&self) -> bool {
        self.text
            .as_deref()
            .is_some_and(|text| text.starts_with(Provenance::Clawban.prefix()))
    }
}

/// What a thread runs, and what waits behind it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    /// Oldest first.
    pub queued: Vec<QueuedRun>,
    /// The run a steer goes into or an interrupt stops. `None` when the thread is idle.
    pub active: Option<RunId>,
}

/// How to get a queued message to the agent now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Push {
    /// Into the running turn: the agent reads it between steps.
    Steer,
    /// Stop the running turn and make this message the next one.
    Interrupt,
}

impl Queue {
    pub fn holds(&self, run: &RunId) -> bool {
        self.queued.iter().any(|queued| queued.id == *run)
    }

    /// The newest queued run that carries `message`, which was just sent.
    pub fn newest_with(&self, message: &str) -> Option<&QueuedRun> {
        let want = message.trim();
        if want.is_empty() {
            return None;
        }
        let find = |is_it: &dyn Fn(&str) -> bool| {
            let mut newest_first = self.queued.iter().rev();
            newest_first.find(|run| run.text.as_deref().is_some_and(|text| is_it(text.trim())))
        };
        find(&|text| text == want).or_else(|| find(&|text| text.starts_with(want)))
    }

    /// The commands that push `run` through. An idle thread just starts it. T3 starts no queued run while another is
    /// going, so an interrupt first moves the run to the head of the queue, then stops the active one.
    pub fn push(&self, how: Push, thread: &ThreadId, run: &RunId) -> Vec<Command> {
        let thread = thread.clone();
        let run = run.clone();
        let Some(active) = self.active.clone() else {
            return vec![Command::StartQueued { thread, run }];
        };
        match how {
            Push::Steer => vec![Command::PromoteToSteer {
                thread,
                queued: run,
                target: active,
            }],
            Push::Interrupt => {
                let head = self.queued.first().map(|head| head.id.clone());
                let reorder = head
                    .filter(|head| *head != run)
                    .map(|head| Command::ReorderQueued {
                        thread: thread.clone(),
                        run,
                        before: Some(head),
                    });
                let stop = Command::interrupt_to_send(thread, active);
                reorder.into_iter().chain([stop]).collect()
            }
        }
    }
}

impl Database {
    /// The thread's queued runs and its active one.
    pub fn queue(&self, id: &ThreadId) -> Result<Queue, DbError> {
        self.read(|reader| {
            let queued = reader.rows(QUEUED, [id.as_str()], |row| {
                Some(QueuedRun {
                    id: RunId::new(text(row, 0)?),
                    text: text(row, 1).map(|text| legacy::message(&text).into_owned()),
                    automatic: flag(row, 2),
                })
            })?;
            let active = reader.first(ACTIVE, [id.as_str()], |row| text(row, 0).map(RunId::new))?;
            Ok(Queue { queued, active })
        })
    }
}
