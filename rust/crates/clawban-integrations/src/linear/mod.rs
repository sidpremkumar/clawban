//! Linear: sign-in, issues and projects, and the two-way sync with a board.
//!
//! There are two ways in. A personal API key talks to Linear's GraphQL API ([`graphql`]). Signing in ([`oauth`]) gives
//! tokens that only work on Linear's MCP server, so everything goes through its tools instead ([`mcp`]). Both are a
//! [`LinearApi`]; [`connect`] picks one.

pub mod api;
pub mod dates;
pub mod donzo;
pub mod due_today;
pub mod graphql;
pub mod import;
mod loopback;
pub mod mcp;
mod mcp_rows;
pub mod model;
pub mod oauth;
pub mod status;
pub mod sync;
pub mod urls;

use std::sync::Arc;

use clawban_domain::secrets::{SecretKey, SecretSource};
use clawban_domain::time::{Clock, Span, Timestamp};

use crate::http::{HttpClient, HttpError, Response};
pub use api::{IssueWriter, LinearApi};
use graphql::GraphQlClient;
use mcp::McpClient;
use oauth::{OAuthError, SaveTokens};

/// Why Linear didn't do something.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LinearError {
    #[error("Linear isn't connected. Sign in, or add an API key, in Settings.")]
    NotConnected,
    #[error("Linear rejected the API key.")]
    KeyRefused,
    #[error("Linear rejected the sign-in. Sign in again in Settings.")]
    SignInRefused,
    #[error("Linear is getting too many requests from you. Try again later.")]
    RateLimited {
        /// When it accepts requests again, if it said.
        until: Option<Timestamp>,
    },
    /// Linear understood and said no; the text is Linear's.
    #[error("{0}")]
    Refused(String),
    #[error("Linear has no issue {0}.")]
    NoIssue(String),
    #[error("Linear returned HTTP {0}.")]
    Unavailable(u16),
    #[error("Linear's answer couldn't be read.")]
    Unreadable,
    #[error("Linear can't be reached: {0}.")]
    Http(#[from] HttpError),
    #[error(transparent)]
    SignIn(#[from] OAuthError),
}

impl LinearError {
    /// Linear turned down this very change, so sending it again won't help. Anything else may pass.
    pub const fn is_refusal(&self) -> bool {
        matches!(self, Self::Refused(_) | Self::NoIssue(_))
    }
}

/// The user's Linear: through the sign-in if there is one, else with the API key. `save` keeps the tokens a refresh
/// brings.
pub fn connect(
    secrets: &dyn SecretSource,
    http: Arc<dyn HttpClient>,
    clock: Arc<dyn Clock>,
    save: SaveTokens,
) -> Result<Box<dyn LinearApi>, LinearError> {
    if secrets.get(SecretKey::LinearOAuthTokens).is_some() {
        return Ok(Box::new(McpClient::new(secrets, http, clock, save)?));
    }
    Ok(Box::new(GraphQlClient::new(secrets, http, clock)?))
}

/// The error for an answer that says to slow down.
fn rate_limited(answer: &Response, now: Timestamp) -> LinearError {
    let number = |name| answer.header(name)?.trim().parse::<i64>().ok();
    let until = number("retry-after")
        .map(|seconds| now + Span::seconds(seconds.clamp(0, 86_400)))
        .or(number("x-ratelimit-requests-reset").map(Timestamp::from_unix_millis));
    LinearError::RateLimited { until }
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
