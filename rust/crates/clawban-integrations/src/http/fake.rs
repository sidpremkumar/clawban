//! An [`HttpClient`] for tests: answers from a function and keeps what it was asked.

use std::fmt;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::{HttpClient, HttpError, Request, Response};

type Answer = dyn Fn(&Request) -> Result<Response, HttpError> + Send + Sync;

pub(crate) struct FakeHttp {
    answer: Box<Answer>,
    seen: Mutex<Vec<Request>>,
}

impl fmt::Debug for FakeHttp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FakeHttp")
    }
}

impl FakeHttp {
    pub fn new(
        answer: impl Fn(&Request) -> Result<Response, HttpError> + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            answer: Box::new(answer),
            seen: Mutex::default(),
        })
    }

    /// One that always gives this answer.
    pub fn always(status: u16, body: &str) -> Arc<Self> {
        let body = body.to_owned();
        Self::new(move |_| Ok(response(status, &body)))
    }

    pub fn requests(&self) -> Vec<Request> {
        self.seen.lock().unwrap().clone()
    }

    pub fn clear(&self) {
        self.seen.lock().unwrap().clear();
    }

    pub fn paths(&self) -> Vec<String> {
        let requests = self.requests();
        requests.iter().map(|r| r.url.path().to_owned()).collect()
    }
}

impl HttpClient for FakeHttp {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        self.seen.lock().unwrap().push(request.clone());
        (self.answer)(request)
    }
}

pub(crate) fn response(status: u16, body: &str) -> Response {
    Response {
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

impl Request {
    pub(crate) fn sent_header(&self, name: &str) -> Option<&str> {
        let found = self.headers.iter().find(|(n, _)| *n == name)?;
        Some(found.1.expose())
    }

    pub(crate) fn text(&self) -> String {
        let body = self.body.as_ref().map(|b| b.expose().clone());
        String::from_utf8(body.unwrap_or_default()).unwrap()
    }

    pub(crate) fn sent_json(&self) -> Value {
        serde_json::from_str(&self.text()).unwrap()
    }
}
