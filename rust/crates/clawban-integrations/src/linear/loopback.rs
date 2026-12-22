//! The listener that catches the browser's redirect after signing in: on 127.0.0.1 only, for one request.

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use clawban_domain::secrets::Redacted;
use clawban_domain::time::Clock;
use url::Url;

use super::oauth::OAuthError;

const PATH: &str = "/callback";
/// How often to look for the browser.
const POLL: Duration = Duration::from_millis(20);
/// More than any redirect needs.
const MAX_REQUEST: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 16;

/// Waits for one redirect. Its port closes as soon as that came, or when it is dropped.
#[derive(Debug)]
pub(super) struct Loopback {
    listener: TcpListener,
    address: SocketAddr,
}

/// A connection, and what it sent so far.
struct Caller {
    stream: TcpStream,
    sent: Vec<u8>,
}

impl Caller {
    /// Reads what has arrived. `None` when the caller is gone or sends too much.
    fn read(mut self) -> Option<Self> {
        let mut chunk = [0; 2048];
        loop {
            match self.stream.read(&mut chunk) {
                Ok(0) => return None,
                Ok(count) => self.sent.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Some(self),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
            if self.is_complete() {
                return Some(self);
            }
            if self.sent.len() > MAX_REQUEST {
                return None;
            }
        }
    }

    fn is_complete(&self) -> bool {
        self.sent.windows(4).any(|w| w == b"\r\n\r\n")
    }

    fn reply(mut self, status: &str, text: &str) {
        let body = format!(
            "<!doctype html><meta charset=utf-8><title>Clawban</title>\
             <body style=\"font:15px -apple-system;padding:40px\">{text}</body>"
        );
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
        // The browser may already have left; the sign-in goes on either way.
        let _ = self.stream.set_nonblocking(false);
        let _ = self.stream.set_write_timeout(Some(Duration::from_secs(2)));
        let _ = self.stream.write_all(answer.as_bytes());
    }
}

fn failed(error: &std::io::Error) -> OAuthError {
    OAuthError::Listener(error.to_string())
}

impl Loopback {
    /// Listens on a port the system picks.
    pub(super) fn bind() -> Result<Self, OAuthError> {
        let bound = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|listener| {
            listener.set_nonblocking(true)?;
            let address = listener.local_addr()?;
            Ok(Self { listener, address })
        });
        bound.map_err(|e| failed(&e))
    }

    /// The address to give Linear.
    pub(super) fn redirect(&self) -> String {
        format!("http://{}{PATH}", self.address)
    }

    #[cfg(test)]
    pub(super) const fn address(&self) -> SocketAddr {
        self.address
    }

    /// The code from the redirect. The first complete request decides; connections a browser opens ahead of time and
    /// sends nothing on don't count.
    pub(super) fn wait(
        self,
        state: &Redacted<String>,
        clock: &dyn Clock,
        patience: Duration,
    ) -> Result<Redacted<String>, OAuthError> {
        let start = clock.instant();
        let mut callers: Vec<Caller> = Vec::new();
        loop {
            // First, so a redirect that comes too late is refused even if it is already waiting.
            if clock.instant().duration_since(start) >= patience {
                return Err(OAuthError::TimedOut);
            }
            while callers.len() < MAX_CONNECTIONS {
                match self.listener.accept() {
                    Ok((stream, _)) => {
                        if stream.set_nonblocking(true).is_ok() {
                            let sent = Vec::new();
                            callers.push(Caller { stream, sent });
                        }
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    // The caller hung up before it was accepted.
                    Err(error) if error.kind() == ErrorKind::ConnectionAborted => {}
                    Err(error) => return Err(failed(&error)),
                }
            }
            callers = callers.into_iter().filter_map(Caller::read).collect();
            if let Some(at) = callers.iter().position(Caller::is_complete) {
                let caller = callers.swap_remove(at);
                // Closed before answering: nothing after the first request gets in.
                drop(self.listener);
                return answer(caller, state);
            }
            thread::sleep(POLL);
        }
    }
}

fn answer(caller: Caller, state: &Redacted<String>) -> Result<Redacted<String>, OAuthError> {
    let line = caller
        .sent
        .split(|b| *b == b'\r')
        .next()
        .unwrap_or_default();
    let line = String::from_utf8_lossy(line).into_owned();
    let mut words = line.split(' ');
    let is_get = words.next() == Some("GET");
    let target = words.next().unwrap_or_default();
    let url = Url::parse(&format!("http://127.0.0.1{target}")).ok();
    let Some(url) = url.filter(|u| is_get && u.path() == PATH) else {
        caller.reply("404 Not Found", "Not found.");
        return Err(OAuthError::Mismatch);
    };
    let value = |name: &str| {
        let mut pairs = url.query_pairs();
        let found = pairs.find(|(n, _)| n == name)?;
        Some(found.1.into_owned())
    };
    let result = if value("state").as_ref() != Some(state.expose()) {
        Err(OAuthError::Mismatch)
    } else if let Some(error) = value("error") {
        let why = value("error_description").unwrap_or(error);
        let why: String = why.chars().take(300).collect();
        Err(OAuthError::Refused(why.trim_end_matches('.').to_owned()))
    } else {
        value("code").map(Redacted::new).ok_or(OAuthError::Mismatch)
    };
    let text = if result.is_ok() {
        "Signed in to Linear. You can close this tab and go back to Clawban."
    } else {
        "Linear sign-in didn't finish. You can close this tab."
    };
    caller.reply("200 OK", text);
    result
}

#[cfg(test)]
#[path = "loopback_tests.rs"]
mod tests;
