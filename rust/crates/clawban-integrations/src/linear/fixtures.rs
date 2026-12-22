//! Stand-ins for the world, and invented teams and issues.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use clawban_domain::board::column::{LinearState, LinearStateKind};
use clawban_domain::board::{Board, LinearLink, PERSONAL_COLUMNS, column::Column};
use clawban_domain::card::Priority;
use clawban_domain::ids::{BoardId, ColumnId, LinearProjectId, LinearStateId};
use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};
use clawban_domain::time::{Clock, Span, SystemClock, Timestamp};

use super::model::{IssueDetail, Team, WorkflowState};
use super::sync::columns::reconcile;

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../../fixtures/linear/", $name, ".json"))
    };
}
pub(crate) use fixture;

/// Secrets in memory.
#[derive(Default)]
pub(crate) struct Secrets(pub Vec<(SecretKey, String)>);

impl SecretSource for Secrets {
    fn get(&self, key: SecretKey) -> Option<Redacted<String>> {
        let found = self.0.iter().find(|(k, _)| *k == key)?;
        Some(Redacted::new(found.1.clone()))
    }
}

pub(crate) fn api_key(key: &str) -> Secrets {
    Secrets(vec![(SecretKey::LinearApiKey, key.to_owned())])
}

/// A sign-in with refresh token "refresh-1", `lasts` from the fixed now.
pub(crate) fn sign_in(access: &str, lasts: Span) -> Secrets {
    let json = format!(
        r#"{{"accessToken":"{access}","refreshToken":"refresh-1","expiresAt":"{}","clientID":"client-1"}}"#,
        now() + lasts
    );
    Secrets(vec![(SecretKey::LinearOAuthTokens, json)])
}

pub(crate) fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// The time in every test.
pub(crate) fn now() -> Timestamp {
    at("2026-12-10T12:00:00Z")
}

/// A clock whose wall time stands still and whose instants move on by `step` with each look.
pub(crate) struct TestClock {
    start: Instant,
    looks: AtomicU64,
    step: Duration,
}

impl TestClock {
    pub(crate) fn stepping(step: Duration) -> Arc<Self> {
        Arc::new(Self {
            start: SystemClock.instant(),
            looks: AtomicU64::new(0),
            step,
        })
    }

    pub(crate) fn still() -> Arc<Self> {
        Self::stepping(Duration::ZERO)
    }
}

impl Clock for TestClock {
    fn now(&self) -> SystemTime {
        let millis = u64::try_from(now().unix_millis()).unwrap();
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis)
    }

    fn instant(&self) -> Instant {
        let looks = self.looks.fetch_add(1, Ordering::Relaxed);
        self.start + self.step * u32::try_from(looks).unwrap()
    }
}

/// Keeps what is saved.
#[derive(Clone, Default)]
pub(crate) struct Saved(Arc<Mutex<Vec<String>>>);

impl Saved {
    pub(crate) fn callback(&self) -> super::oauth::SaveTokens {
        let saved = self.0.clone();
        Box::new(move |json| saved.lock().unwrap().push(json.into_exposed()))
    }

    pub(crate) fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

/// Counts up, for ids.
pub(crate) fn ids() -> impl FnMut() -> [u8; 16] {
    let mut next = 1_u128;
    move || {
        next += 1;
        next.to_be_bytes()
    }
}

pub(crate) fn state(id: &str, name: &str, kind: LinearStateKind) -> WorkflowState {
    WorkflowState {
        state: LinearState {
            id: LinearStateId::from(id),
            name: name.to_owned(),
            kind,
        },
        position: 0.0,
        color: None,
    }
}

/// Todo, In Progress, In Review, Done and Canceled.
pub(crate) fn states() -> Vec<WorkflowState> {
    use LinearStateKind::{Canceled, Completed, Started, Unstarted};
    vec![
        state("s-todo", "Todo", Unstarted),
        state("s-prog", "In Progress", Started),
        state("s-rev", "In Review", Started),
        state("s-done", "Done", Completed),
        state("s-cxl", "Canceled", Canceled),
    ]
}

pub(crate) fn link(project: Option<&str>) -> LinearLink {
    LinearLink {
        team_id: "t".into(),
        team_key: "ENG".to_owned(),
        team_name: "Eng".to_owned(),
        project_id: project.map(LinearProjectId::from),
        project_name: project.map(|_| "Auth".to_owned()),
        last_synced_at: None,
        last_sync_error: None,
    }
}

/// A board of team Eng with a column for each of [`states`].
pub(crate) fn linear_board(project: Option<&str>) -> Board {
    let mut board = Board::new(BoardId::from_bytes([7; 16]), "Eng", Vec::new(), now());
    board.linear = Some(link(project));
    reconcile(&mut board, &mut [], &states(), now(), ids());
    board
}

pub(crate) fn personal_board(name: &str) -> Board {
    let mut ids = ids();
    let columns = PERSONAL_COLUMNS
        .iter()
        .map(|(name, role)| Column::new(ColumnId::random_from(ids()), *name, *role))
        .collect();
    Board::new(BoardId::from_bytes([8; 16]), name, columns, now())
}

/// Ticket ENG-42 of team Eng, in progress.
pub(crate) fn detail() -> IssueDetail {
    IssueDetail {
        id: "issue-1".into(),
        identifier: "ENG-42".to_owned(),
        title: "Fix the login bug".to_owned(),
        description: "Steps to reproduce".to_owned(),
        priority: Priority::High,
        url: "https://linear.app/acme/issue/ENG-42/slug".to_owned(),
        updated_at: Some(at("2026-12-01T10:00:00Z")),
        due: None,
        state: state("s-prog", "In Progress", LinearStateKind::Started).state,
        team: Team {
            id: "t".into(),
            key: "ENG".to_owned(),
            name: "Eng".to_owned(),
        },
        project: None,
        labels: vec!["bug".to_owned(), "auth".to_owned()],
        parent: None,
        assignee: None,
        comments: Vec::new(),
    }
}
