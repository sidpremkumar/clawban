//! T3's WebSocket, `/ws`: one-off calls, and streams of what changes.
//!
//! The server speaks Effect's RPC protocol. A client sends a `Request`; a call answers with one `Exit`, a stream with any
//! number of `Chunk`s first, each of which has to be acknowledged before the next one comes.

pub mod messages;

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use clawban_domain::ids::ThreadId;
use clawban_domain::secrets::Redacted;
use clawban_domain::time::{Clock, Span};
use serde::Serialize;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::{HeaderValue, StatusCode, header::AUTHORIZATION};
use tungstenite::{Message, WebSocket};

use crate::poller::{CancelToken, Poller};
use messages::{ServerFrame, ShellMessage, ThreadMessage};

/// How long a call may take.
const CALL_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 60 * 60 } else { 5 });
/// How long a read blocks before the loop looks up, to notice a cancel or a deadline.
const READ_SLICE: Duration = Duration::from_millis(200);
/// How long a stream may be quiet before it is asked whether it is still there.
const PING_EVERY: Duration = Duration::from_secs(10);
/// How long a stream may be quiet before it counts as dropped.
const DEAD_AFTER: Duration = Duration::from_secs(30);
/// The first wait before connecting again; it doubles up to [`LONGEST_WAIT`].
const FIRST_WAIT: Span = Span::seconds(1);
const LONGEST_WAIT: Span = Span::seconds(30);
/// Each connection carries one request.
const REQUEST: &str = "1";

/// Where the server is, and the token it takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// Always on this Mac: T3 may listen on every interface, Clawban only talks to the loopback one.
    pub port: u16,
    pub token: Redacted<String>,
}

/// Why the socket gave no answer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WsError {
    #[error("T3 Code isn't running.")]
    NotRunning,
    #[error("T3 doesn't accept Clawban's token. Connect again in Settings → T3 Code.")]
    TokenRefused,
    #[error("T3 didn't answer in time.")]
    TimedOut,
    /// T3 understood and said no; the text is T3's.
    #[error("{0}")]
    Refused(String),
    #[error("The connection to T3 was lost: {0}.")]
    Dropped(String),
}

#[derive(Serialize)]
#[serde(tag = "_tag")]
enum ClientFrame<'a, P> {
    Request {
        id: &'a str,
        tag: &'a str,
        payload: &'a P,
        /// Always empty; the protocol wants the field.
        headers: [(); 0],
    },
    #[serde(rename_all = "camelCase")]
    Ack {
        request_id: &'a str,
    },
    Ping,
}

/// The frame that calls `method`.
fn request_frame(method: &str, payload: &impl Serialize) -> String {
    frame(&ClientFrame::Request {
        id: REQUEST,
        tag: method,
        payload,
        headers: [],
    })
}

fn frame(frame: &ClientFrame<'_, impl Serialize>) -> String {
    // Only a map with odd keys can fail, and no payload has one.
    serde_json::to_string(frame).unwrap_or_default()
}

/// A connection with its request sent.
struct Socket<'a> {
    socket: WebSocket<TcpStream>,
    clock: &'a dyn Clock,
}

fn dropped(error: &tungstenite::Error) -> WsError {
    match error {
        tungstenite::Error::Http(response)
            if matches!(
                response.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) =>
        {
            WsError::TokenRefused
        }
        tungstenite::Error::Io(error) if is_timeout(error) => WsError::TimedOut,
        tungstenite::Error::Http(response) => {
            WsError::Dropped(format!("it answered HTTP {}", response.status().as_u16()))
        }
        other => WsError::Dropped(other.to_string()),
    }
}

fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

impl<'a> Socket<'a> {
    fn open(endpoint: &Endpoint, clock: &'a dyn Clock) -> Result<Self, WsError> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, endpoint.port));
        let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)
            .map_err(|_| WsError::NotRunning)?;
        let io = |error: io::Error| WsError::Dropped(error.to_string());
        stream.set_read_timeout(Some(CONNECT_TIMEOUT)).map_err(io)?;
        stream
            .set_write_timeout(Some(CONNECT_TIMEOUT))
            .map_err(io)?;
        let url = format!("ws://{address}/ws?orchestrationProtocol=2");
        let mut request = url.into_client_request().map_err(|e| dropped(&e))?;
        let mut token = HeaderValue::from_str(&format!("Bearer {}", endpoint.token.expose()))
            .map_err(|_| WsError::TokenRefused)?;
        token.set_sensitive(true);
        request.headers_mut().insert(AUTHORIZATION, token);
        let (socket, _) = tungstenite::client(request, stream).map_err(|error| match error {
            tungstenite::HandshakeError::Failure(error) => dropped(&error),
            tungstenite::HandshakeError::Interrupted(_) => WsError::TimedOut,
        })?;
        socket
            .get_ref()
            .set_read_timeout(Some(READ_SLICE))
            .map_err(io)?;
        Ok(Self { socket, clock })
    }

    fn send(&mut self, frame: String) -> Result<(), WsError> {
        self.socket
            .send(Message::text(frame))
            .map_err(|error| dropped(&error))
    }

    /// The frames of the next message, or `None` when none came for a moment.
    fn receive(&mut self) -> Result<Option<Vec<ServerFrame>>, WsError> {
        match self.socket.read() {
            Ok(Message::Text(text)) => Ok(Some(ServerFrame::parse(text.as_str()))),
            Ok(Message::Binary(bytes)) => {
                let text = String::from_utf8_lossy(&bytes);
                Ok(Some(ServerFrame::parse(&text)))
            }
            Ok(Message::Close(_)) => Err(WsError::Dropped("T3 closed it".to_owned())),
            Ok(_) => Ok(Some(Vec::new())),
            Err(tungstenite::Error::Io(error)) if is_timeout(&error) => Ok(None),
            Err(error) => Err(dropped(&error)),
        }
    }

    fn elapsed(&self, since: Instant) -> Duration {
        self.clock.instant().saturating_duration_since(since)
    }

    fn close(mut self) {
        // T3 notices either way.
        let _ = self.socket.close(None);
        let _ = self.socket.flush();
    }
}

/// Calls `method` and waits for T3 to say it is done.
pub(super) fn call(
    endpoint: &Endpoint,
    clock: &dyn Clock,
    method: &str,
    payload: &impl Serialize,
) -> Result<(), WsError> {
    let start = clock.instant();
    let mut socket = Socket::open(endpoint, clock)?;
    socket.send(request_frame(method, payload))?;
    while socket.elapsed(start) < CALL_TIMEOUT {
        let frames = socket.receive()?.unwrap_or_default();
        if let Some(reply) = frames.into_iter().find_map(|frame| frame.reply(REQUEST)) {
            socket.close();
            return reply.map_err(WsError::Refused);
        }
    }
    Err(WsError::TimedOut)
}

/// What to follow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subscription {
    /// Every project and thread, as T3's sidebar shows them.
    Shell,
    /// One thread's messages and runs.
    Thread(ThreadId),
}

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum SubscribePayload<'a> {
    Shell {
        request_completion_marker: bool,
    },
    Thread {
        thread_id: &'a ThreadId,
        request_completion_marker: bool,
    },
}

impl Subscription {
    fn frame(&self) -> String {
        match self {
            Self::Shell => request_frame(
                "orchestration.subscribeShell",
                &SubscribePayload::Shell {
                    request_completion_marker: true,
                },
            ),
            Self::Thread(thread_id) => request_frame(
                "orchestration.subscribeThread",
                &SubscribePayload::Thread {
                    thread_id,
                    request_completion_marker: true,
                },
            ),
        }
    }
}

/// Finds the server, each time [`run`] connects: T3 may have restarted on another port.
pub type FindEndpoint = Arc<dyn Fn() -> Result<Endpoint, WsError> + Send + Sync>;

/// A subscription and what it needs to stay up.
#[derive(Clone)]
pub struct Stream {
    pub endpoint: FindEndpoint,
    pub subscription: Subscription,
    pub clock: Arc<dyn Clock>,
}

/// What [`run`] reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A connection is up. T3 sends everything again, so what the last one said is out of date.
    Connected,
    Shell(ShellMessage),
    Thread(ThreadMessage),
    /// The connection is gone, or never came up. Another try follows.
    Disconnected(WsError),
}

/// Follows `stream` until `cancel`, connecting again whenever the connection drops. Waits longer after each failure in a
/// row. Blocks, so give it a thread of its own; `sink` runs on that thread.
pub fn run(stream: &Stream, sink: &mut dyn FnMut(Event), cancel: &CancelToken) {
    let poller = Poller::new(Arc::clone(&stream.clock), FIRST_WAIT, LONGEST_WAIT);
    poller.run(cancel, || {
        let mut heard = false;
        let Err(error) = follow(stream, sink, cancel, &mut heard) else {
            return Ok(());
        };
        sink(Event::Disconnected(error));
        // A connection that worked starts the waits over.
        if heard { Ok(()) } else { Err(()) }
    });
}

/// One connection, from start to end. `Ok` means cancelled. `heard` is set once T3 has sent something.
fn follow(
    stream: &Stream,
    sink: &mut dyn FnMut(Event),
    cancel: &CancelToken,
    heard: &mut bool,
) -> Result<(), WsError> {
    let mut socket = Socket::open(&(stream.endpoint)()?, &*stream.clock)?;
    socket.send(stream.subscription.frame())?;
    sink(Event::Connected);
    let mut last_heard = stream.clock.instant();
    let mut last_ping = last_heard;
    while !cancel.is_cancelled() {
        let Some(frames) = socket.receive()? else {
            if socket.elapsed(last_heard) >= DEAD_AFTER {
                return Err(WsError::TimedOut);
            }
            if socket.elapsed(last_heard.max(last_ping)) >= PING_EVERY {
                socket.send(frame(&ClientFrame::<()>::Ping))?;
                last_ping = stream.clock.instant();
            }
            continue;
        };
        last_heard = stream.clock.instant();
        for received in frames {
            match received {
                ServerFrame::Chunk(chunk) if chunk.request_id == REQUEST => {
                    *heard = true;
                    let events = match stream.subscription {
                        Subscription::Shell => chunk.map(Event::Shell),
                        Subscription::Thread(_) => chunk.map(Event::Thread),
                    };
                    events.into_iter().for_each(&mut *sink);
                    let ack: ClientFrame<'_, ()> = ClientFrame::Ack {
                        request_id: REQUEST,
                    };
                    socket.send(frame(&ack))?;
                }
                other => match other.reply(REQUEST) {
                    Some(Ok(())) => return Err(WsError::Dropped("T3 ended the stream".to_owned())),
                    Some(Err(why)) => return Err(WsError::Refused(why)),
                    None => {}
                },
            }
        }
    }
    socket.close();
    Ok(())
}

#[cfg(any(test, feature = "testing"))]
pub mod fake;
#[cfg(test)]
mod tests;
