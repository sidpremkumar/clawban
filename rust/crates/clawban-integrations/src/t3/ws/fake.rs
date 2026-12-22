//! A server on this Mac that speaks T3's protocol for as long as a test needs.

use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use clawban_domain::secrets::Redacted;
use serde_json::{Value, json};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::{Message, WebSocket};

use super::Endpoint;

pub(in crate::t3) const TOKEN: &str = "sample-token";

/// Answers one connection after another, each with the next of its scripts, then stops listening.
pub(in crate::t3) struct FakeServer {
    port: u16,
    received: Arc<Mutex<Vec<Value>>>,
    thread: JoinHandle<()>,
}

/// One client, seen from the server.
pub(in crate::t3) struct Client {
    socket: WebSocket<TcpStream>,
    received: Arc<Mutex<Vec<Value>>>,
}

pub(in crate::t3) type Script = Box<dyn FnOnce(&mut Client) + Send>;

impl FakeServer {
    pub(in crate::t3) fn start(scripts: Vec<Script>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::default());
        let seen = Arc::clone(&received);
        let thread = std::thread::spawn(move || {
            for script in scripts {
                let (stream, _) = listener.accept().unwrap();
                // A client without the token is turned away, and its script is spent.
                let Ok(socket) = tungstenite::accept_hdr(stream, check) else {
                    continue;
                };
                script(&mut Client {
                    socket,
                    received: Arc::clone(&seen),
                });
            }
        });
        Self {
            port,
            received,
            thread,
        }
    }

    /// One that answers every one of `calls` requests with success.
    pub(in crate::t3) fn accepting(calls: usize) -> Self {
        let script = || -> Script { Box::new(|client| client.succeed()) };
        Self::start((0..calls).map(|_| script()).collect())
    }

    pub(in crate::t3) fn port(&self) -> u16 {
        self.port
    }

    pub(in crate::t3) fn endpoint(&self) -> Endpoint {
        Endpoint {
            port: self.port,
            token: Redacted::new(TOKEN.to_owned()),
        }
    }

    /// Waits for the scripts to end. Every frame the clients sent.
    pub(in crate::t3) fn finish(self) -> Vec<Value> {
        self.thread.join().unwrap();
        self.received.lock().unwrap().clone()
    }
}

fn check(request: &Request, response: Response) -> Result<Response, ErrorResponse> {
    let token = request.headers().get("Authorization");
    let is_known = token.is_some_and(|token| token == &format!("Bearer {TOKEN}"));
    let is_protocol = request.uri() == "/ws?orchestrationProtocol=2";
    if is_known && is_protocol {
        return Ok(response);
    }
    let mut refusal = ErrorResponse::new(None);
    *refusal.status_mut() = tungstenite::http::StatusCode::UNAUTHORIZED;
    Err(refusal)
}

impl Client {
    /// The next frame, or `None` once the client is gone.
    pub(in crate::t3) fn receive(&mut self) -> Option<Value> {
        loop {
            match self.socket.read().ok()? {
                Message::Text(text) => {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    self.received.lock().unwrap().push(frame.clone());
                    return Some(frame);
                }
                Message::Close(_) => return None,
                _ => {}
            }
        }
    }

    pub(in crate::t3) fn send(&mut self, frame: &Value) {
        self.socket.send(Message::text(frame.to_string())).unwrap();
    }

    /// Sends stream values and waits until they are acknowledged.
    pub(in crate::t3) fn chunk(&mut self, values: &Value) {
        self.send(&json!({"_tag": "Chunk", "requestId": "1", "values": values}));
        let ack = self.receive().unwrap();
        assert_eq!(ack, json!({"_tag": "Ack", "requestId": "1"}));
    }

    /// Reads the request and says it was done.
    pub(in crate::t3) fn succeed(&mut self) {
        self.receive().unwrap();
        self.send(
            &json!({"_tag": "Exit", "requestId": "1", "exit": {"_tag": "Success", "value": {}}}),
        );
        self.receive();
    }

    /// Reads the request and refuses it.
    pub(in crate::t3) fn refuse(&mut self, why: &str) {
        self.receive().unwrap();
        self.send(&json!({"_tag": "Exit", "requestId": "1", "exit": {
            "_tag": "Failure", "cause": [{"_tag": "Fail", "error": {"message": why}}]}}));
        self.receive();
    }
}
