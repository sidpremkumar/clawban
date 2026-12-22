//! The one door from the conversations to the outside: the engine's services, or in the demo a gate that only writes down.

use std::sync::Arc;

use clawban_domain::agent_runtime::SendRequest;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, ThreadId};
use clawban_domain::mission::mates::MateBrief;
use clawban_engine::command::Seat;
use clawban_engine::crew;
use clawban_engine::engine::Engine;
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::outbound::{Answer, Outbound, ThreadAct};
use clawban_engine::services::Desk;
use clawban_integrations::t3::requests::{PendingRequest, Response};
use clawban_kit::ui::DryRunNotice;

use super::subject::Who;
use crate::shell::state::AppState;

/// Whom a message goes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum To {
    Agent(Box<CardAgent>),
    Coordinator(CoordinatorThread),
}

/// What became of an act.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// It would have been.
    NotSent,
    Failed(String),
}

impl Outcome {
    fn of<T>(answer: Result<Answer<T>, impl std::fmt::Display>) -> Self {
        match answer {
            Ok(Answer::Done(_)) => Self::Sent,
            Ok(Answer::DryRun) => Self::NotSent,
            Err(why) => Self::Failed(why.to_string()),
        }
    }
}

/// Who may act for the user now.
#[derive(Clone)]
enum Door {
    Open(Arc<Desk>),
    /// Nothing gets out of the demo.
    Demo(Outbound),
    /// The services aren't there: not yet, or not any more.
    Closed,
}

#[derive(Clone)]
pub struct Gate {
    engine: Engine,
    door: Door,
}

const CLOSED: &str = "Clawban's services aren't running, so nothing can be sent. Restart Clawban.";

impl Gate {
    pub fn new(engine: &Engine, is_demo: bool) -> Self {
        let door = match engine.services() {
            Some(desk) => Door::Open(desk),
            None if is_demo => Door::Demo(Outbound::dry_run(engine.ports().clock.clone())),
            None => Door::Closed,
        };
        Self {
            engine: engine.clone(),
            door,
        }
    }

    fn through(&self, act: impl FnOnce(&Outbound) -> Outcome) -> Outcome {
        match &self.door {
            Door::Open(desk) => act(&desk.tools.out),
            Door::Demo(out) => act(out),
            Door::Closed => Outcome::Failed(CLOSED.to_owned()),
        }
    }

    fn at_desk(&self, act: impl FnOnce(&Desk) -> Outcome) -> Outcome {
        match &self.door {
            Door::Open(desk) => act(desk),
            Door::Demo(_) => Outcome::NotSent,
            Door::Closed => Outcome::Failed(CLOSED.to_owned()),
        }
    }

    /// Blocks while it sends, as all of these do.
    pub fn send(&self, to: &To, message: String) -> Outcome {
        let request = SendRequest {
            message,
            automated: false,
        };
        self.through(|out| {
            Outcome::of(match to {
                To::Agent(agent) => out.send(agent, &request),
                To::Coordinator(thread) => out.send_to_coordinator(thread, &request),
            })
        })
    }

    /// Stops a turn, or gets something past the queue or out of it.
    pub fn change(&self, thread: &ThreadId, act: &ThreadAct) -> Outcome {
        self.through(|out| Outcome::of(out.change_thread(thread, act)))
    }

    /// Answers a question, an approval or a request for a secret.
    pub fn answer(&self, on: &ThreadId, request: &PendingRequest, answer: &Response) -> Outcome {
        self.through(|out| Outcome::of(out.answer(on, request, answer)))
    }

    /// Starts a captain, and a minion unless there is one. What went wrong with the minion comes beside it.
    pub fn start_crew(&self, board: BoardId) -> (Outcome, Option<String>) {
        let mut trouble = None;
        let started = self.through(|out| {
            let (captain, minion) = crew::start_captain_with_minion(&self.engine, out, board);
            trouble = minion.map(|why| why.to_string());
            Outcome::of(captain)
        });
        (started, trouble)
    }

    /// Starts another session in place of the one `who` has. `message` is what an agent hears besides its card.
    pub fn start_again(&self, board: BoardId, who: Who, message: String) -> Outcome {
        let engine = &self.engine;
        let seat = match who {
            Who::Captain => Seat::Captain,
            Who::Minion => Seat::Minion,
            Who::MissionMate(mission) => Seat::MissionMate(mission),
            Who::Agent(card) => {
                let options = StartOptions {
                    extra: message,
                    replaces_running: true,
                    ..StartOptions::default()
                };
                return self.at_desk(|desk| {
                    Outcome::of(desk.monitor.start_agent(card, &options).map(|(did, _)| did))
                });
            }
        };
        self.through(|out| {
            Outcome::of(match seat {
                Seat::Captain => crew::start_captain(engine, out, board, None),
                Seat::Minion => crew::start_minion(engine, out, board),
                Seat::MissionMate(mission) => {
                    crew::start_mission_mate(engine, out, board, mission, MateBrief::Handoff)
                }
            })
        })
    }

    /// Sends the captain what it hasn't looked at in the inbox again.
    pub fn resend_inbox(&self, board: BoardId) -> Outcome {
        self.at_desk(|desk| Outcome::of(desk.triage.resend(board)))
    }

    /// Tries again to deliver the events that never reached a coordinator.
    pub fn retry_outbox(&self, board: BoardId) -> Outcome {
        self.at_desk(|desk| {
            desk.dispatcher.retry_dead(board);
            if desk.tools.out.is_live() {
                Outcome::Sent
            } else {
                Outcome::NotSent
            }
        })
    }
}

/// The notice on a message that wasn't sent.
pub fn message_notice(who: &str) -> DryRunNotice {
    DryRunNotice::new(format!("Send a message to the {who}"))
}

impl AppState {
    /// The door as it is now.
    pub(super) fn gate(&self) -> Option<Gate> {
        Some(Gate::new(self.engine()?, self.place.is_demo()))
    }
}
