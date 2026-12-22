//! The HTTP client the other integrations share.
//!
//! [`HttpClient`] is a plain blocking call with a timeout and a size cap; callers run it off the UI thread. Addresses
//! that come from the user's boards or from agents go through [`guarded`] instead, which can't be pointed at this
//! machine or its network.

pub mod guarded;
pub mod images;
pub mod status;
mod ureq_client;

#[cfg(test)]
pub(crate) mod fake;

use std::fmt;
use std::time::Duration;

use clawban_domain::secrets::Redacted;
use serde::de::DeserializeOwned;
use url::Url;

pub use ureq_client::UreqClient;

/// How long a request may take, from the DNS lookup to the last byte.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// The largest answer an API may give.
pub const DEFAULT_MAX_BYTES: u64 = 32 * 1024 * 1024;

/// What to do when the server answers with a redirect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Redirects {
    /// Hand the 3xx answer back.
    #[default]
    Never,
    /// Follow up to this many. The `Authorization` header is never sent on.
    Follow(u32),
}

/// A request. `Debug` leaves out header values, the body and the URL's query: tokens travel in all three.
#[derive(Clone)]
pub struct Request {
    pub url: Url,
    pub headers: Vec<(&'static str, Redacted<String>)>,
    /// Sent with POST; `None` is a GET.
    pub body: Option<Redacted<Vec<u8>>>,
    pub timeout: Duration,
    pub max_bytes: u64,
    pub redirects: Redirects,
}

impl Request {
    /// A GET.
    pub const fn get(url: Url) -> Self {
        Self {
            url,
            headers: Vec::new(),
            body: None,
            timeout: DEFAULT_TIMEOUT,
            max_bytes: DEFAULT_MAX_BYTES,
            redirects: Redirects::Never,
        }
    }

    /// A POST of `body`.
    pub fn post(url: Url, content_type: &str, body: Vec<u8>) -> Self {
        Self {
            body: Some(Redacted::new(body)),
            ..Self::get(url)
        }
        .header("Content-Type", content_type)
    }

    /// Adds a header.
    #[must_use]
    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, Redacted::new(value.into())));
        self
    }

    /// Changes the time limit.
    #[must_use]
    pub const fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method", &if self.body.is_some() { "POST" } else { "GET" })
            .field("host", &self.url.host_str())
            .field("path", &self.url.path())
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}

/// An answer, whatever its status. `Debug` shows only the body's size: a sign-in's answer is a token.
#[derive(Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// Names in lower case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// 2xx.
    pub const fn is_success(&self) -> bool {
        matches!(self.status, 200..=299)
    }

    /// The header called `name`, in lower case.
    pub fn header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(n, _)| n == name)?;
        Some(&found.1)
    }

    /// The body as JSON, or `None` when it isn't that. The reason is dropped: serde quotes the text it stopped at.
    pub fn json<T: DeserializeOwned>(&self) -> Option<T> {
        serde_json::from_slice(&self.body).ok()
    }
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("bytes", &self.body.len())
            .finish_non_exhaustive()
    }
}

/// Why there is no answer. Never names the address or anything that was sent.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    #[error("the server took too long to answer")]
    TimedOut,
    #[error("the server couldn't be found")]
    HostNotFound,
    #[error("the answer is over {limit} bytes")]
    TooLarge { limit: u64 },
    #[error("too many redirects")]
    TooManyRedirects,
    #[error("the secure connection failed: {0}")]
    Tls(String),
    #[error("the connection failed: {0}")]
    Connection(String),
    #[error("the address can't be requested")]
    InvalidRequest,
}

/// Sends requests. Blocks until the answer is complete.
pub trait HttpClient: Send + Sync {
    /// Sends `request`. Any status is an answer; only a failure to get one is an error.
    fn send(&self, request: &Request) -> Result<Response, HttpError>;
}

/// Text from a server, fit for an error: short, and without `secret` should it have been echoed.
pub(crate) fn quoted(text: &str, secret: &str) -> String {
    let clean = if secret.is_empty() {
        text.to_owned()
    } else {
        text.replace(secret, "[redacted]")
    };
    clean.chars().take(300).collect()
}
