//! The one door from the conversations to the outside. The engine's own gate, the triage and the mailer will be handed to
//! the window with its services; until then this holds a gate that only writes down, so nothing here can be sent. Only
//! this file changes when they come.

use std::sync::Arc;

use clawban_domain::agent_runtime::SendRequest;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ThreadId;
use clawban_domain::time::Clock;
use clawban_engine::outbound::{Acted, Answer, Outbound, ThreadAct};
use clawban_integrations::t3::requests::{PendingRequest, Response};
use clawban_kit::ui::DryRunNotice;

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
    fn of<T, E: std::fmt::Display>(acted: Acted<T, E>) -> Self {
        match acted {
            Ok(Answer::Done(_)) => Self::Sent,
            Ok(Answer::DryRun) => Self::NotSent,
            Err(why) => Self::Failed(why.to_string()),
        }
    }
}

#[derive(Clone)]
pub struct Gate(Outbound);

impl Gate {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self(Outbound::dry_run(clock))
    }

    /// Blocks while it sends.
    pub fn send(&self, to: &To, message: String) -> Outcome {
        let request = SendRequest {
            message,
            automated: false,
        };
        Outcome::of(match to {
            To::Agent(agent) => self.0.send(agent, &request),
            To::Coordinator(thread) => self.0.send_to_coordinator(thread, &request),
        })
    }

    /// Stops a turn, or gets something past the queue or out of it. Blocks.
    pub fn change(&self, thread: &ThreadId, act: &ThreadAct) -> Outcome {
        Outcome::of(self.0.change_thread(thread, act))
    }

    /// Answers a question, an approval or a request for a secret. Blocks.
    pub fn answer(&self, on: &ThreadId, request: &PendingRequest, answer: &Response) -> Outcome {
        Outcome::of(self.0.answer(on, request, answer))
    }

    /// What was let through or written down, for tests.
    #[cfg(test)]
    pub fn sends(&self) -> Vec<String> {
        let entries = self.0.entries().into_iter();
        entries.map(|entry| entry.act.to_string()).collect()
    }
}

/// An act that waits for S15's services. It is never done; the user is told what it would have been.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    Start,
    Resend,
    ResetLoop,
}

impl Pending {
    /// A message that wasn't sent.
    pub fn message(who: &str) -> DryRunNotice {
        DryRunNotice::new(format!("Send a message to the {who}"))
    }

    /// `who`: "captain", "minion", "mission mate" or "agent".
    pub fn notice(self, who: &str) -> DryRunNotice {
        DryRunNotice::new(match self {
            Self::Start => format!("Start a new {who} session"),
            Self::Resend => format!("Send the {who} what it is owed again"),
            Self::ResetLoop => "Reset the loop and resume the agent".to_owned(),
        })
    }
}
