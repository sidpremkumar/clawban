//! Signing in to Linear without an API key: OAuth 2.1 against Linear's MCP server, which lets any app register itself
//! (RFC 7591) and sign in with PKCE through a redirect to this machine.

use std::fmt;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};
use clawban_domain::time::{Clock, Span, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use url::Url;
use url::form_urlencoded::Serializer;

use super::loopback::Loopback;
use crate::http::{HttpClient, HttpError, Request, Response, quoted};

/// What the tokens are for.
pub(super) const RESOURCE: &str = "https://mcp.linear.app/mcp";

#[expect(clippy::unwrap_used, reason = "constant addresses")]
static ISSUER: LazyLock<Url> = LazyLock::new(|| Url::parse("https://mcp.linear.app").unwrap());

/// How long the user has to agree in the browser.
const PATIENCE: Duration = Duration::from_secs(300);

/// Why signing in, or staying signed in, failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OAuthError {
    #[error("Linear sign-in failed: {0}.")]
    Refused(String),
    #[error("Linear sign-in failed: the reply didn't match the request.")]
    Mismatch,
    #[error("Linear sign-in timed out. Try again.")]
    TimedOut,
    #[error("Your Linear sign-in expired. Sign in again in Settings.")]
    Expired,
    #[error("Linear's sign-in server returned HTTP {0}.")]
    Unavailable(u16),
    #[error("Clawban couldn't listen for the browser: {0}.")]
    Listener(String),
    #[error("The system gave no random numbers.")]
    NoRandomness,
    #[error("Linear can't be reached: {0}.")]
    Http(#[from] HttpError),
}

/// Keeps the text to save under [`SecretKey::LinearOAuthTokens`] when a refresh brings new tokens.
pub type SaveTokens = Box<dyn Fn(Redacted<String>) + Send + Sync>;

/// What signing in gave.
#[derive(Clone, PartialEq, Eq)]
pub struct Tokens {
    access: Redacted<String>,
    refresh: Option<Redacted<String>>,
    expires_at: Option<Timestamp>,
    /// The client registered for this sign-in; refreshes must use the same one.
    client_id: String,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tokens")
            .field("access", &self.access)
            .field("refresh", &self.refresh)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// The saved form, which the Swift app reads and writes too.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedTokens {
    access_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<Timestamp>,
    #[serde(rename = "clientID")]
    client_id: String,
}

impl Tokens {
    /// Reads what [`Tokens::to_saved`] wrote; `None` when it's something else.
    pub fn from_saved(json: &str) -> Option<Self> {
        let saved: SavedTokens = serde_json::from_str(json).ok()?;
        Some(Self {
            access: Redacted::new(saved.access_token),
            refresh: saved.refresh_token.map(Redacted::new),
            expires_at: saved.expires_at,
            client_id: saved.client_id,
        })
    }

    /// The text to keep as the user's secret.
    pub fn to_saved(&self) -> Redacted<String> {
        let whole_seconds = |at: Timestamp| Timestamp::from_unix(at.unix_millis() / 1000);
        let saved = SavedTokens {
            access_token: self.access.expose().clone(),
            refresh_token: self.refresh.as_ref().map(|r| r.expose().clone()),
            // The Swift app can't read fractions of a second.
            expires_at: self.expires_at.map(whole_seconds),
            client_id: self.client_id.clone(),
        };
        Redacted::new(serde_json::to_string(&saved).unwrap_or_default())
    }

    /// A minute early, so a request never goes out with a token that expires on the way.
    fn needs_refresh(&self, now: Timestamp) -> bool {
        self.expires_at
            .is_some_and(|at| at.since(now) < Span::minutes(1))
    }
}

/// Signs in: registers Clawban, has `open` show Linear's consent page in the browser, waits up to five minutes for the
/// redirect and trades its code for tokens. Blocks, so call it off the UI thread.
pub fn sign_in(
    http: &dyn HttpClient,
    clock: &dyn Clock,
    open: &dyn Fn(&Url),
) -> Result<Tokens, OAuthError> {
    let listener = Loopback::bind()?;
    let redirect = listener.redirect();
    let client_id = register(http, &redirect)?;
    let verifier = Redacted::new(random::<48>()?);
    let state = Redacted::new(random::<16>()?);
    open(&consent_page(&client_id, &redirect, &verifier, &state));
    let code = listener.wait(&state, clock, PATIENCE)?;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.expose()),
        ("redirect_uri", &redirect),
        ("client_id", &client_id),
        ("code_verifier", verifier.expose()),
        ("resource", RESOURCE),
    ];
    tokens(http, clock, &form, &client_id)
}

fn random<const N: usize>() -> Result<String, OAuthError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| OAuthError::NoRandomness)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn endpoint(path: &str) -> Url {
    let mut url = ISSUER.clone();
    url.set_path(path);
    url
}

fn consent_page(
    client_id: &str,
    redirect: &str,
    verifier: &Redacted<String>,
    state: &Redacted<String>,
) -> Url {
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.expose()));
    let mut url = endpoint("authorize");
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", redirect),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("state", state.expose()),
        ("scope", "read write"),
        ("resource", RESOURCE),
    ]);
    url
}

fn register(http: &dyn HttpClient, redirect: &str) -> Result<String, OAuthError> {
    #[derive(Deserialize)]
    struct Client {
        client_id: String,
    }
    let body = json!({
        "client_name": "Clawban",
        "redirect_uris": [redirect],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let answer = http.send(&Request::post(
        endpoint("register"),
        "application/json",
        body.to_string().into_bytes(),
    ))?;
    let client: Option<Client> = answer.json();
    match client.filter(|_| answer.is_success()) {
        Some(client) => Ok(client.client_id),
        None => Err(refusal(&answer, &[])),
    }
}

fn refusal(answer: &Response, form: &[(&str, &str)]) -> OAuthError {
    #[derive(Default, Deserialize)]
    struct Refusal {
        error: Option<String>,
        error_description: Option<String>,
    }
    if answer.status >= 500 || answer.status == 429 {
        return OAuthError::Unavailable(answer.status);
    }
    let said: Refusal = answer.json().unwrap_or_default();
    let mut why = said
        .error_description
        .or(said.error)
        .unwrap_or_else(|| format!("HTTP {}", answer.status));
    for (name, value) in form {
        if matches!(*name, "code" | "code_verifier" | "refresh_token") {
            why = quoted(&why, value);
        }
    }
    OAuthError::Refused(why.trim_end_matches('.').to_owned())
}

fn tokens(
    http: &dyn HttpClient,
    clock: &dyn Clock,
    form: &[(&str, &str)],
    client_id: &str,
) -> Result<Tokens, OAuthError> {
    #[derive(Deserialize)]
    struct Granted {
        access_token: String,
        refresh_token: Option<String>,
        expires_in: Option<f64>,
    }
    let body = Serializer::new(String::new()).extend_pairs(form).finish();
    let request = Request::post(
        endpoint("token"),
        "application/x-www-form-urlencoded",
        body.into_bytes(),
    )
    .header("Accept", "application/json");
    let answer = http.send(&request)?;
    let granted: Option<Granted> = answer.json();
    let granted = granted
        .filter(|_| answer.is_success())
        .ok_or_else(|| refusal(&answer, form))?;
    let now: Timestamp = clock.now().into();
    let lasts = |seconds: f64| {
        let time = Duration::try_from_secs_f64(seconds).unwrap_or_default();
        Span::seconds(
            i64::try_from(time.as_secs())
                .unwrap_or(0)
                .min(i64::from(u32::MAX)),
        )
    };
    Ok(Tokens {
        access: Redacted::new(granted.access_token),
        refresh: granted.refresh_token.map(Redacted::new),
        expires_at: granted.expires_in.map(|seconds| now + lasts(seconds)),
        client_id: client_id.to_owned(),
    })
}

/// The signed-in user's tokens, refreshed when they expire.
pub(super) struct Session {
    tokens: Mutex<Tokens>,
    http: Arc<dyn HttpClient>,
    clock: Arc<dyn Clock>,
    save: SaveTokens,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("tokens", &self.tokens)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// The sign-in saved in `secrets`, or `None` when there is none that can be read.
    pub(super) fn new(
        secrets: &dyn SecretSource,
        http: Arc<dyn HttpClient>,
        clock: Arc<dyn Clock>,
        save: SaveTokens,
    ) -> Option<Self> {
        let saved = secrets.get(SecretKey::LinearOAuthTokens)?;
        Some(Self {
            tokens: Mutex::new(Tokens::from_saved(saved.expose())?),
            http,
            clock,
            save,
        })
    }

    /// A token for the next request. `rejected` is one Linear just turned down, however long it had left.
    ///
    /// The lock is held while refreshing: a refresh token works once, so callers must share one refresh.
    pub(super) fn access(
        &self,
        rejected: Option<&Redacted<String>>,
    ) -> Result<Redacted<String>, OAuthError> {
        let mut tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        let was_rejected = rejected == Some(&tokens.access);
        if !was_rejected && !tokens.needs_refresh(self.clock.now().into()) {
            return Ok(tokens.access.clone());
        }
        let old = tokens.refresh.clone().ok_or(OAuthError::Expired)?;
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", old.expose()),
            ("client_id", &tokens.client_id),
            ("resource", RESOURCE),
        ];
        let mut new =
            self::tokens(&*self.http, &*self.clock, &form, &tokens.client_id).map_err(|error| {
                match error {
                    OAuthError::Refused(_) => OAuthError::Expired,
                    other => other,
                }
            })?;
        // Servers may keep the refresh token unchanged and leave it out of the reply.
        new.refresh.get_or_insert(old);
        *tokens = new;
        (self.save)(tokens.to_saved());
        Ok(tokens.access.clone())
    }
}

#[cfg(test)]
#[path = "oauth_tests.rs"]
mod tests;
