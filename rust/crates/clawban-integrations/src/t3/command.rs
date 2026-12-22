//! What Clawban tells T3's server to do.

use std::collections::BTreeMap;
use std::fmt;

use clawban_domain::ids::ThreadId;
use serde::Serialize;

use super::models::ModelSelection;

macro_rules! id {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// Wraps the id as T3 wrote it.
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            /// The id as T3 wrote it.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    )+};
}

id! {
    /// One turn of a thread's agent.
    RunId,
    /// A question or approval that waits for its answer.
    RequestId,
    /// A live session with a coding agent.
    ProviderSessionId,
}

/// What the user picked or typed for one question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Answer {
    One(String),
    /// For a question that takes several.
    Many(Vec<String>),
}

/// Answers by question id.
pub type Answers = BTreeMap<String, Answer>;

/// A change to a thread, sent with [`super::server::Server::dispatch`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum Command {
    /// File the thread away as done.
    #[serde(rename = "thread.settle")]
    Settle {
        #[serde(rename = "threadId")]
        thread: ThreadId,
    },
    #[serde(rename = "thread.unsettle")]
    Unsettle {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        reason: UnsettleReason,
    },
    /// Rename the thread, which also stops T3 from naming it.
    #[serde(rename = "thread.metadata.update")]
    SetTitle {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        title: String,
    },
    /// Have T3 name the thread from its messages.
    #[serde(rename = "thread.metadata.update")]
    RegenerateTitle {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "regenerateTitle")]
        regenerate: bool,
    },
    /// Another model or other options from the same provider.
    #[serde(rename = "thread.model-selection.set")]
    SetModel {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "modelSelection")]
        selection: ModelSelection,
    },
    /// A model from another provider.
    #[serde(rename = "provider.switch")]
    SwitchProvider {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "modelSelection")]
        selection: ModelSelection,
    },
    /// End an agent session, as T3's own "Restart agent session" does.
    #[serde(rename = "provider-session.detach")]
    DetachSession {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "providerSessionId")]
        session: ProviderSessionId,
        reason: DetachReason,
    },
    /// A message that goes into the running turn, or starts one when the thread is idle.
    #[serde(rename = "message.dispatch")]
    SendNow {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "messageId")]
        message: String,
        text: String,
        #[serde(flatten)]
        delivery: SteerDelivery,
    },
    /// Answer a question the thread is blocked on.
    #[serde(rename = "runtime-request.respond")]
    Answer {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "requestId")]
        request: RequestId,
        answers: Answers,
    },
    /// Approve or decline what the thread is blocked on.
    #[serde(rename = "runtime-request.respond")]
    Decide {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "requestId")]
        request: RequestId,
        /// One of the request's own options.
        decision: String,
        /// For the agent, when it is declined.
        #[serde(skip_serializing_if = "Option::is_none")]
        feedback: Option<String>,
    },
    /// Take a queued message back.
    #[serde(rename = "queued-run.cancel")]
    CancelQueued {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "runId")]
        run: RunId,
    },
    /// Start a queued run. T3 refuses while another run is going.
    #[serde(rename = "queued-run.start")]
    StartQueued {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "runId")]
        run: RunId,
    },
    /// Move a queued run in front of `before`, or to the back.
    #[serde(rename = "queued-run.reorder")]
    ReorderQueued {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "runId")]
        run: RunId,
        #[serde(rename = "beforeRunId")]
        before: Option<RunId>,
    },
    /// Move a queued message into the running turn.
    #[serde(rename = "queued-message.promote-to-steer")]
    PromoteToSteer {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "queuedRunId")]
        queued: RunId,
        #[serde(rename = "targetRunId")]
        target: RunId,
    },
    /// Stop the running turn.
    #[serde(rename = "run.interrupt")]
    Interrupt {
        #[serde(rename = "threadId")]
        thread: ThreadId,
        #[serde(rename = "runId")]
        run: RunId,
        reason: String,
        /// Keep what is queued from starting.
        #[serde(rename = "holdQueue", skip_serializing_if = "std::ops::Not::not")]
        hold_queue: bool,
    },
}

/// Who unsettled a thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UnsettleReason {
    User,
}

/// Why a session ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DetachReason {
    ClientRequested,
}

/// How T3 delivers a message that steers the running turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteerDelivery {
    /// Always empty; T3 wants the field.
    attachments: [(); 0],
    created_by: &'static str,
    creation_source: &'static str,
    delivery_intent: &'static str,
    dispatch_mode: DispatchMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct DispatchMode {
    #[serde(rename = "type")]
    kind: &'static str,
}

const STEER: SteerDelivery = SteerDelivery {
    attachments: [],
    created_by: "agent",
    creation_source: "mcp",
    delivery_intent: "steer",
    dispatch_mode: DispatchMode {
        kind: "queue_after_active",
    },
};

impl Command {
    pub const fn settle(thread: ThreadId, settled: bool) -> Self {
        if settled {
            Self::Settle { thread }
        } else {
            Self::Unsettle {
                thread,
                reason: UnsettleReason::User,
            }
        }
    }

    pub const fn regenerate_title(thread: ThreadId) -> Self {
        Self::RegenerateTitle {
            thread,
            regenerate: true,
        }
    }

    /// Changes the thread's model. T3 takes one command within `current`, the provider it uses now, and another across
    /// providers.
    pub fn set_model(thread: ThreadId, selection: ModelSelection, current: Option<&str>) -> Self {
        if current.is_some_and(|provider| provider != selection.model.provider) {
            Self::SwitchProvider { thread, selection }
        } else {
            Self::SetModel { thread, selection }
        }
    }

    pub const fn detach_session(thread: ThreadId, session: ProviderSessionId) -> Self {
        Self::DetachSession {
            thread,
            session,
            reason: DetachReason::ClientRequested,
        }
    }

    /// `message` is a new id for the message.
    pub const fn send_now(thread: ThreadId, message: String, text: String) -> Self {
        Self::SendNow {
            thread,
            message,
            text,
            delivery: STEER,
        }
    }

    /// Stops the running turn so a queued message can start.
    pub fn interrupt_to_send(thread: ThreadId, run: RunId) -> Self {
        Self::Interrupt {
            thread,
            run,
            reason: "Interrupted to send a message now".to_owned(),
            hold_queue: false,
        }
    }

    /// Stops the running turn for good, like T3's Stop button: nothing queued starts.
    pub fn stop(thread: ThreadId, run: RunId) -> Self {
        Self::Interrupt {
            thread,
            run,
            reason: "Stopped by the user".to_owned(),
            hold_queue: true,
        }
    }
}
