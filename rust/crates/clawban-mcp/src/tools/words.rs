//! Whose words an error is in. Clawban's own go into an answer as they are, since they say what to do. What a server or
//! another program said is marked as theirs.

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::chat::fence::Fence;
use clawban_engine::crew::CrewError;
use clawban_engine::for_mcp::{
    AnswerError, CliError, GrafanaError, ImageError, LinearError, OAuthError, RexError,
    ServerError, WsError,
};
use clawban_engine::monitor::acts::ActError;
use clawban_engine::monitor::start::StartError;
use clawban_engine::outbound::OutboundError;
use clawban_engine::outbound::ThreadError;
use clawban_engine::ports::PictureError;
use clawban_engine::sync::due_today::DueTodayFailed;

use super::refusal::Refusal;
use super::{Ask, ToolError, reason};

/// An error that may pass on what somebody else said.
pub(super) trait Voice: ToString {
    /// Whether all of it is Clawban's own. Each lists those that are, so a new one is marked until it is looked at.
    fn is_ours(&self) -> bool;
}

impl Voice for LinearError {
    fn is_ours(&self) -> bool {
        match self {
            Self::Refused(_) => false,
            Self::SignIn(why) => !matches!(why, OAuthError::Refused(_)),
            Self::NotConnected
            | Self::KeyRefused
            | Self::SignInRefused
            | Self::RateLimited { .. }
            | Self::NoIssue(_)
            | Self::Unavailable(_)
            | Self::Unreadable
            | Self::Http(_) => true,
        }
    }
}

impl Voice for GrafanaError {
    fn is_ours(&self) -> bool {
        !matches!(
            self,
            Self::Query(_)
                | Self::Unavailable {
                    message: Some(_),
                    ..
                }
        )
    }
}

impl Voice for CliError {
    fn is_ours(&self) -> bool {
        matches!(self, Self::NotInstalled | Self::NoToken)
    }
}

impl Voice for ServerError {
    fn is_ours(&self) -> bool {
        match self {
            Self::Socket(why) => matches!(
                why,
                WsError::NotRunning | WsError::TokenRefused | WsError::TimedOut
            ),
            Self::Cli(why) | Self::NotSent(why) => why.is_ours(),
            Self::NotConnected
            | Self::TokenNotSaved(_)
            | Self::Database(_)
            | Self::StillRunning(_)
            | Self::NotQueued
            | Self::NotStopped
            | Self::NoRandomness => true,
        }
    }
}

impl Voice for ThreadError {
    fn is_ours(&self) -> bool {
        match self {
            Self::InRex => true,
            Self::T3(why) => why.is_ours(),
        }
    }
}

impl Voice for AnswerError {
    fn is_ours(&self) -> bool {
        match self {
            Self::Server(why) => why.is_ours(),
            _ => true,
        }
    }
}

impl Voice for RexError {
    fn is_ours(&self) -> bool {
        !matches!(
            self,
            Self::Failed(_) | Self::NotReady(_) | Self::WrongProgram(_)
        )
    }
}

impl Voice for RuntimeError {
    fn is_ours(&self) -> bool {
        !matches!(self, Self::Failed(_))
    }
}

impl Voice for PictureError {
    fn is_ours(&self) -> bool {
        !matches!(self, Self::Image(ImageError::Download(_)))
    }
}

impl<E: Voice> Voice for OutboundError<E>
where
    Self: ToString,
{
    fn is_ours(&self) -> bool {
        match self {
            Self::Held(_) | Self::BranchTaken(_) => true,
            Self::Busy(_) => false,
            Self::Failed(why) => why.is_ours(),
        }
    }
}

impl Voice for ActError {
    fn is_ours(&self) -> bool {
        match self {
            Self::Outbound(why) => why.is_ours(),
            Self::NoAgent | Self::RexStaysSettled | Self::Command(_) => true,
        }
    }
}

impl Voice for StartError {
    fn is_ours(&self) -> bool {
        match self {
            Self::Outbound(why) => why.is_ours(),
            Self::AlreadyStarting(_)
            | Self::AlreadyRunning(_)
            | Self::Refused(_)
            | Self::NowhereToWork
            | Self::Command(_) => true,
        }
    }
}

impl Voice for CrewError {
    fn is_ours(&self) -> bool {
        match self {
            Self::Outbound(why) => why.is_ours(),
            Self::Command(_) | Self::NobodyThere(_) | Self::NowhereToWork => true,
        }
    }
}

impl Voice for DueTodayFailed {
    fn is_ours(&self) -> bool {
        match self {
            Self::Linear(why) => why.is_ours(),
            Self::Busy | Self::NotConnected | Self::Broke | Self::Refused(_) => true,
        }
    }
}

impl Refusal {
    /// Whether it needs no mark of its own. A reason that a sentence was made with is marked in it already.
    fn is_ours(&self) -> bool {
        match self {
            Self::Linear(why) => why.is_ours(),
            Self::Grafana(why) => why.is_ours(),
            Self::DueToday(why) => why.is_ours(),
            Self::Crew(why) => why.is_ours(),
            Self::Picture(why) => why.is_ours(),
            _ => true,
        }
    }

    /// What the agent reads.
    pub(super) fn said(&self, fence: &Fence) -> String {
        if self.is_ours() {
            self.to_string()
        } else {
            fence.inline(&self.to_string())
        }
    }
}

impl ToolError {
    /// What the agent reads.
    pub(crate) fn said(&self, fence: &Fence) -> String {
        match self {
            Self::Refused(why) => why.said(fence),
            _ => self.to_string(),
        }
    }
}

impl Ask<'_> {
    /// Why something went wrong, to go into a sentence.
    pub(super) fn why(&self, why: &impl Voice) -> String {
        let said = reason(why);
        if why.is_ours() {
            said
        } else {
            self.quote(&said)
        }
    }
}
