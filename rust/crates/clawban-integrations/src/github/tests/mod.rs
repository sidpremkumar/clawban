//! Tests of the GitHub client, all against a fake `gh` except `github_live`.

mod batches;
mod bodies;
mod client;
mod discovery;
mod labels;
mod live;
mod pictures;
mod pull_requests;
mod review;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clawban_domain::pr::{PrDetails, PrState};
use clawban_domain::time::{Clock, Span, SystemClock, Timestamp};

use super::{Client, PrId, RepoId};
use crate::process::{FakeRunner, Invocation, Output, ProcessError};

/// A clock that moves only when told to.
struct TestClock(Mutex<Timestamp>);

impl TestClock {
    fn advance(&self, span: Span) {
        let mut now = self.0.lock().unwrap();
        *now = *now + span;
    }

    fn time(&self) -> Timestamp {
        *self.0.lock().unwrap()
    }
}

impl Clock for TestClock {
    fn now(&self) -> SystemTime {
        let millis = u64::try_from(self.time().unix_millis()).unwrap();
        UNIX_EPOCH + Duration::from_millis(millis)
    }

    fn instant(&self) -> Instant {
        SystemClock.instant()
    }
}

/// A client with a `gh` that answers from a function, and a clock that stands still.
struct Fake {
    client: Arc<Client>,
    gh: Arc<FakeRunner>,
    clock: Arc<TestClock>,
}

impl Fake {
    fn new(
        answer: impl Fn(&Invocation) -> Result<Output, ProcessError> + Send + Sync + 'static,
    ) -> Self {
        let gh = Arc::new(FakeRunner::new(answer));
        let clock = Arc::new(TestClock(Mutex::new(Timestamp::from_unix(1_000_000))));
        Self {
            client: Arc::new(Client::new(gh.clone(), clock.clone())),
            gh,
            clock,
        }
    }

    fn says(stdout: &'static str) -> Self {
        Self::new(move |_| Ok(Output::ok(stdout)))
    }

    fn fails(status: i32, stderr: &'static str) -> Self {
        Self::new(move |_| Ok(Output::failed(status, stderr)))
    }

    /// The arguments of each call so far.
    fn calls(&self) -> Vec<Vec<String>> {
        self.gh.calls().iter().map(Invocation::args_text).collect()
    }

    /// What the only call sent on stdin.
    fn sent(&self) -> String {
        let calls = self.gh.calls();
        assert_eq!(calls.len(), 1);
        String::from_utf8(calls[0].stdin.clone().unwrap()).unwrap()
    }
}

/// The value of a `-f name=` argument.
fn variable(args: &[String], name: &str) -> Option<String> {
    let start = format!("{name}=");
    let found = args.iter().find_map(|arg| arg.strip_prefix(&start));
    found.map(str::to_owned)
}

fn repo(text: &str) -> RepoId {
    RepoId::parse(text).unwrap()
}

fn pr_id(text: &str) -> PrId {
    PrId::parse(text).unwrap()
}

fn url(number: u64) -> String {
    format!("https://github.com/demo/trailhead/pull/{number}")
}

fn details(number: u64) -> PrDetails {
    PrDetails::open(number, url(number), format!("PR {number}"))
}
