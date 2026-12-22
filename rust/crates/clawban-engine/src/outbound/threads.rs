//! What the user, or a captain for them, does to a thread in T3 beyond sending a message that waits its turn.

use std::fmt;

use clawban_domain::ids::ThreadId;
use clawban_integrations::t3::command::RunId;
use clawban_integrations::t3::db::queue::Push;
use clawban_integrations::t3::models::ModelSelection;
use clawban_integrations::t3::requests::{AnswerError, PendingRequest, Response};
use clawban_integrations::t3::server::ServerError;

use super::{Act, Acted, Asker, Outbound, OutboundError};

/// Something only T3 can do to a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadAct {
    /// Stops the running turn. What is queued stays queued.
    Stop,
    /// Sends a message past the queue: into the running turn, or in its place.
    SendNow { message: String, how: Push },
    /// Gets a message that is queued to the agent now.
    Push { run: RunId, how: Push },
    /// Takes a message back out of the queue.
    CancelQueued(RunId),
    SetModel {
        selection: ModelSelection,
        /// The provider the thread uses now. T3 needs another command to change that.
        from: Option<String>,
    },
}

const fn way(how: Push) -> &'static str {
    match how {
        Push::Steer => "into its running turn",
        Push::Interrupt => "in place of its running turn",
    }
}

impl fmt::Display for ThreadAct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stop => write!(f, "stop its turn"),
            Self::SendNow { message, how } => write!(f, "send {}: {message}", way(*how)),
            Self::Push { run, how } => write!(f, "send queued {run} {}", way(*how)),
            Self::CancelQueued(run) => write!(f, "cancel queued {run}"),
            Self::SetModel { selection, .. } => {
                let model = &selection.model;
                write!(f, "use {} of {}", model.model, model.provider)
            }
        }
    }
}

/// Why a [`ThreadAct`] wasn't done.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ThreadError {
    #[error("This agent runs in Rex. Do that in its pane.")]
    InRex,
    /// [`ServerError::NotSent`] means that a message can be sent again; after any other error it may have arrived.
    #[error(transparent)]
    T3(#[from] ServerError),
}

/// Whether `thread` stands for a pane in Rex.
fn is_in_rex(thread: &ThreadId) -> bool {
    thread.as_str().starts_with("rex:")
}

impl Outbound {
    /// Does `act` to a thread in T3, connecting Clawban first when the user asks. One in Rex is refused.
    pub fn change_thread(
        &self,
        thread: &ThreadId,
        act: &ThreadAct,
        by: Asker,
    ) -> Acted<(), ThreadError> {
        if is_in_rex(thread) {
            return Err(OutboundError::Failed(ThreadError::InRex));
        }
        let entry = Act::ChangeThread {
            thread: thread.clone(),
            act: act.clone(),
        };
        self.act(entry, |hands| hands.change_thread(thread, act, by))
    }

    /// Answers a question, an approval or a request for a secret. What the answer is isn't written down.
    pub fn answer(
        &self,
        thread: &ThreadId,
        request: &PendingRequest,
        response: &Response,
    ) -> Acted<(), AnswerError> {
        let entry = Act::Answer {
            thread: thread.clone(),
            request: request.id.clone(),
        };
        self.act(entry, |hands| hands.answer(thread, request, response))
    }
}
