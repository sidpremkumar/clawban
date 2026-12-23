//! The local HTTP server. It listens on 127.0.0.1 only and answers one request per connection:
//!
//! - `GET /tools`: the MCP tool definitions
//! - `POST /call` `{name, arguments, context}`: runs a tool
//! - `GET /health`: whether it runs, and for whom
//!
//! Every request needs a token, a loopback `Host`, and no `Origin`, so no web page can use it.

pub(crate) mod config;
pub mod http;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use clawban_domain::time::Clock;

use crate::auth::{AuthError, MainToken, NoRandomness};
use crate::profile::McpProfile;
use crate::registry::{self, Call, Router};
pub use config::{Config, ConfigError};
use http::{Head, Malformed, Response, Status};

/// How often a connection that waits looks at the clock and whether the server stops.
const TICK: Duration = Duration::from_millis(100);
/// How long an answer may take to go out.
const WRITE_TIME: Duration = Duration::from_secs(15);
/// How long stopping waits for the tools that still run.
const GRACE: Duration = Duration::from_secs(2);
/// Connections over the limit that are told so at once. Any more are just closed.
const MOST_REFUSING: usize = 16;

/// What the server puts up with.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub connections: usize,
    /// How long a request may stand still before all of it is there.
    pub idle: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: 64,
            idle: Duration::from_secs(15),
        }
    }
}

/// Why the server doesn't run.
#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("can't listen on this Mac: {0}")]
    Listen(#[source] io::Error),
    #[error("can't start the server's thread: {0}")]
    Thread(#[source] io::Error),
    #[error(transparent)]
    NoRandomness(#[from] NoRandomness),
}

/// What a connection is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Reading,
    Answering,
}

#[derive(Default)]
struct Connections {
    open: HashMap<u64, (TcpStream, Phase)>,
    refusing: usize,
    next: u64,
    is_closing: bool,
}

/// What the server's threads share.
struct Shared {
    router: Router,
    token: MainToken,
    profile: McpProfile,
    limits: Limits,
    clock: Arc<dyn Clock>,
    port: u16,
    calls: AtomicU64,
    connections: Mutex<Connections>,
    /// Told when a connection ends.
    ended: Condvar,
}

/// How the server is doing, for Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerStatus {
    pub port: u16,
    /// The tool calls since it started, refused ones too.
    pub calls: u64,
}

/// The server as it runs. Dropping it stops it.
#[must_use = "dropping it stops the server"]
pub struct Server {
    shared: Arc<Shared>,
    listening: Option<JoinHandle<()>>,
    config: Result<(), ConfigError>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("Server");
        out.field("port", &self.port()).finish_non_exhaustive()
    }
}

/// Takes the profile's port, or any free one when another program has it.
fn listen(profile: &McpProfile) -> io::Result<(TcpListener, u16)> {
    let on = |port| {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
        let port = listener.local_addr()?.port();
        // The system picks a free one, which could in theory be the shipped app's.
        if profile.may_use(port) {
            Ok((listener, port))
        } else {
            Err(ErrorKind::AddrInUse.into())
        }
    };
    on(profile.port()).or_else(|_| on(0))
}

impl Server {
    pub(crate) fn start(
        router: Router,
        profile: McpProfile,
        limits: Limits,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, ServeError> {
        let (listener, port) = listen(&profile).map_err(ServeError::Listen)?;
        let token = MainToken::random()?;
        router.secrets().register(token.expose());
        let shared = Arc::new(Shared {
            router,
            token,
            profile,
            limits,
            clock,
            port,
            calls: AtomicU64::new(0),
            connections: Mutex::default(),
            ended: Condvar::new(),
        });
        let accepting = Arc::clone(&shared);
        let listening = std::thread::Builder::new()
            .name("clawban-mcp".to_owned())
            .spawn(move || accept(&accepting, &listener))
            .map_err(ServeError::Thread)?;
        Ok(Self {
            config: config::write(&shared.profile, port, shared.token.expose()),
            shared,
            listening: Some(listening),
        })
    }

    /// The port it has.
    pub fn port(&self) -> u16 {
        self.shared.port
    }

    pub fn status(&self) -> ServerStatus {
        ServerStatus {
            port: self.port(),
            calls: self.shared.calls.load(Ordering::Relaxed),
        }
    }

    /// Why the bridge can't find it, if it can't.
    pub fn trouble(&self) -> Option<&ConfigError> {
        self.config.as_ref().err()
    }

    /// Stops it. No tool starts from now on, and those that run get a moment to end.
    pub fn stop(mut self) {
        self.end();
    }

    fn end(&mut self) {
        let Some(listening) = self.listening.take() else {
            return;
        };
        config::withdraw(&self.shared.profile);
        {
            let mut all = self.shared.lock();
            all.is_closing = true;
            for (stream, phase) in all.open.values() {
                if *phase == Phase::Reading {
                    let _ = stream.shutdown(Shutdown::Both);
                }
            }
        }
        // Wakes the thread that listens. When that can't be done it isn't waited for.
        let own = SocketAddr::from((Ipv4Addr::LOCALHOST, self.shared.port));
        if TcpStream::connect_timeout(&own, GRACE).is_ok() {
            let _ = listening.join();
        }
        let all = self.shared.lock();
        let is_busy = |all: &mut Connections| !all.open.is_empty();
        drop(self.shared.ended.wait_timeout_while(all, GRACE, is_busy));
        let shared = &self.shared;
        shared.router.secrets().unregister(shared.token.expose());
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.end();
    }
}

/// What became of a new connection.
enum Admission {
    Admitted(u64),
    /// There are too many, but there is time to say so.
    Refused,
    Dropped,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Connections> {
        // Counting is all that is done under it, so a panic leaves nothing half done.
        self.connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn admit(&self, stream: &TcpStream) -> Admission {
        let mut all = self.lock();
        if all.open.len() >= self.limits.connections {
            if all.refusing >= MOST_REFUSING {
                return Admission::Dropped;
            }
            all.refusing += 1;
            return Admission::Refused;
        }
        let Ok(handle) = stream.try_clone() else {
            return Admission::Dropped;
        };
        let id = all.next;
        all.next += 1;
        all.open.insert(id, (handle, Phase::Reading));
        Admission::Admitted(id)
    }

    /// The request is there: from here on, stopping waits for its answer. `false` when the server stops already.
    fn begin(&self, id: u64) -> bool {
        let mut all = self.lock();
        if all.is_closing {
            return false;
        }
        if let Some((_, phase)) = all.open.get_mut(&id) {
            *phase = Phase::Answering;
        }
        true
    }
}

/// Gives a connection's place back, however its thread ends.
struct Placed<'a> {
    shared: &'a Shared,
    id: Option<u64>,
}

impl Drop for Placed<'_> {
    fn drop(&mut self) {
        let mut all = self.shared.lock();
        match self.id {
            Some(id) => {
                all.open.remove(&id);
            }
            None => all.refusing -= 1,
        }
        drop(all);
        self.shared.ended.notify_all();
    }
}

fn accept(shared: &Arc<Shared>, listener: &TcpListener) {
    for stream in listener.incoming() {
        if shared.lock().is_closing {
            return;
        }
        let Ok(stream) = stream else {
            // Out of file handles, say. Going round at full speed wouldn't help.
            std::thread::sleep(TICK);
            continue;
        };
        let id = match shared.admit(&stream) {
            Admission::Admitted(id) => Some(id),
            Admission::Refused => None,
            Admission::Dropped => continue,
        };
        let place = Arc::clone(shared);
        let thread = std::thread::Builder::new().name("clawban-mcp-call".to_owned());
        let spawned = thread.spawn(move || {
            let placed = Placed { shared: &place, id };
            serve_one(&place, stream, id);
            drop(placed);
        });
        if spawned.is_err() {
            drop(Placed { shared, id });
        }
    }
}

/// How reading a request ended.
enum Received {
    Request(Head, Vec<u8>),
    Refused(Malformed),
    /// The other side went away or took too long, or the server stops.
    Nothing,
}

fn serve_one(shared: &Shared, mut stream: TcpStream, id: Option<u64>) {
    if stream.set_read_timeout(Some(TICK)).is_err()
        || stream.set_write_timeout(Some(WRITE_TIME)).is_err()
    {
        return;
    }
    let Some(id) = id else {
        let busy = Response::error(Status::Unavailable, "Too many concurrent connections.");
        answer_early(&mut stream, &busy);
        return;
    };
    match receive(shared, &mut stream) {
        Received::Request(head, body) => {
            if shared.begin(id) {
                let answer = catch_unwind(AssertUnwindSafe(|| respond(shared, &head, &body)));
                let answer = answer.unwrap_or_else(|_| registry::broke());
                let _ = stream.write_all(&answer.bytes());
            }
        }
        Received::Refused(why) => {
            answer_early(
                &mut stream,
                &Response::error(why.status(), &why.to_string()),
            );
        }
        Received::Nothing => {}
    }
}

/// Answers a request that isn't all read. What still comes is read and forgotten for a moment: closing over it would
/// take the answer away from the other side.
fn answer_early(stream: &mut TcpStream, response: &Response) {
    if stream.write_all(&response.bytes()).is_err() || stream.shutdown(Shutdown::Write).is_err() {
        return;
    }
    let mut rest = [0; 16 * 1024];
    for _ in 0..1024 {
        if !matches!(stream.read(&mut rest), Ok(1..)) {
            return;
        }
    }
}

fn receive(shared: &Shared, stream: &mut TcpStream) -> Received {
    let mut bytes = Vec::new();
    let mut chunk = vec![0; 64 * 1024];
    let mut head: Option<Head> = None;
    let mut last = shared.clock.instant();
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return Received::Nothing,
            Ok(count) => {
                // An end of the head can straddle two reads.
                let looked_at = bytes.len().saturating_sub(3);
                bytes.extend_from_slice(&chunk[..count]);
                last = shared.clock.instant();
                let is_worth_it = || {
                    bytes.len() > http::MOST_HEAD
                        || bytes[looked_at..].windows(4).any(|w| w == b"\r\n\r\n")
                };
                if head.is_none() && is_worth_it() {
                    match Head::parse(&bytes) {
                        Ok(found) => head = found,
                        Err(why) => return Received::Refused(why),
                    }
                }
                if let Some(found) = head.take_if(|h| bytes.len() - h.length >= h.body_length) {
                    let body = bytes[found.length..found.length + found.body_length].to_vec();
                    return Received::Request(found, body);
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                let idle = shared.clock.instant().saturating_duration_since(last);
                if idle >= shared.limits.idle || shared.lock().is_closing {
                    return Received::Nothing;
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return Received::Nothing,
        }
    }
}

fn respond(shared: &Shared, head: &Head, body: &[u8]) -> Response {
    if head.has_origin {
        return Response::error(Status::Forbidden, "Cross-origin requests are not allowed.");
    }
    if !head.is_for(shared.port) {
        return Response::error(Status::Forbidden, "Invalid Host header.");
    }
    let bearer = match shared.token.check(head.bearer(), shared.router.panes()) {
        Ok(bearer) => bearer,
        Err(why @ AuthError::NotYet) => {
            return Response::error(Status::Unavailable, &why.to_string());
        }
        Err(why @ AuthError::Nobody) => {
            let file = shared.profile.config_file();
            let message = format!("{why} Read it from {}.", file.display());
            return Response::error(Status::Unauthorized, &message);
        }
    };
    match (head.method.as_str(), head.path.as_str()) {
        ("GET", "/tools") => Response {
            status: Status::Ok,
            body: registry::definitions().as_bytes().into(),
        },
        ("GET", "/health") => {
            let body = format!(r#"{{"ok":true,"pid":{}}}"#, std::process::id());
            Response {
                status: Status::Ok,
                body: body.into_bytes().into(),
            }
        }
        ("POST", "/call") => match Call::parse(body, bearer) {
            Ok(call) => {
                shared.calls.fetch_add(1, Ordering::Relaxed);
                shared.router.call(&call).into()
            }
            Err(why) => Response::error(Status::BadRequest, &why.to_string()),
        },
        (method, path) => Response::error(
            Status::NotFound,
            &format!("Unknown endpoint {method} {path}"),
        ),
    }
}
