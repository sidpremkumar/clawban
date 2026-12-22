//! An invented repo, and the ways `gh` can fail, both answered without starting it.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clawban_domain::time::{Clock, SystemClock};
use clawban_integrations::github::Client;
use clawban_integrations::process::{FakeRunner, Invocation, Output, ProcessError, Tool};

pub const REPO: &str = "demo/trailhead";

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!(
            "../../../../../crates/clawban-integrations/fixtures/github/",
            $name
        ))
    };
}

/// How a scene's `gh` fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    NotInstalled,
    NotLoggedIn,
    RateLimited,
    NotFound,
    Offline,
}

/// Has [`REPO`] and nothing else. Every pull request in it changes the same files.
pub fn client() -> Client {
    fake(|call| {
        let args = call.args_text();
        let is_files = args.iter().any(|a| a.starts_with("repos/demo/trailhead/"));
        let is_repo = ["owner=demo", "name=trailhead"]
            .iter()
            .all(|var| args.iter().any(|a| a == var));
        if is_files {
            Ok(Output::ok(fixture!("trailhead_files.json")))
        } else if is_repo {
            Ok(Output::ok(fixture!("open_prs.json")))
        } else {
            missing()
        }
    })
}

pub fn failing(failure: Failure) -> Client {
    fake(move |_| match failure {
        Failure::NotInstalled => Err(ProcessError::NotInstalled(Tool::Gh)),
        Failure::NotLoggedIn => Ok(Output::failed(4, "please run:  gh auth login")),
        Failure::RateLimited => Ok(Output::failed(1, "gh: API rate limit exceeded")),
        Failure::NotFound => missing(),
        Failure::Offline => Ok(Output::failed(1, "error connecting to api.github.com")),
    })
}

fn missing() -> Result<Output, ProcessError> {
    Ok(Output {
        status: Some(1),
        ..Output::ok(fixture!("not_found.json"))
    })
}

fn fake(
    answer: impl Fn(&Invocation) -> Result<Output, ProcessError> + Send + Sync + 'static,
) -> Client {
    Client::new(Arc::new(FakeRunner::new(answer)), Arc::new(Noon))
}

/// Always the same moment, so a picture of a scene stays the same.
struct Noon;

impl Clock for Noon {
    fn now(&self) -> SystemTime {
        // 2026-12-01T12:00:00Z
        UNIX_EPOCH + Duration::from_secs(1_796_126_400)
    }

    fn instant(&self) -> Instant {
        SystemClock.instant()
    }
}
