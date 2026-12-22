//! What the tests of this module share: a T3 home folder of their own, and a clock they move.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use clawban_domain::ids::ThreadId;
use clawban_domain::time::{Clock, Span, SystemClock, Timestamp};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::db::{Database, sample};
use super::paths::T3Paths;

/// A clock that only moves when told to.
pub(super) struct TestClock {
    now: Mutex<Timestamp>,
    start: Instant,
}

impl TestClock {
    pub(super) fn at(now: Timestamp) -> Arc<Self> {
        Arc::new(Self {
            now: Mutex::new(now),
            start: SystemClock.instant(),
        })
    }

    pub(super) fn sample() -> Arc<Self> {
        Self::at(sample::SAMPLE_NOW)
    }

    pub(super) fn advance(&self, by: Span) {
        let mut now = self.now.lock().unwrap();
        *now = *now + by;
    }
}

impl Clock for TestClock {
    fn now(&self) -> SystemTime {
        let millis = self.now.lock().unwrap().unix_millis();
        SystemTime::UNIX_EPOCH + Duration::from_millis(millis.try_into().unwrap())
    }

    fn instant(&self) -> Instant {
        let since = self.now.lock().unwrap().unix_millis() - sample::SAMPLE_NOW.unix_millis();
        self.start + Duration::from_millis(since.try_into().unwrap_or(0))
    }
}

/// A T3 home folder with an empty database.
pub(super) struct TestHome {
    folder: TempDir,
}

impl TestHome {
    pub(super) fn new() -> Self {
        let home = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        sample::create_empty(&home.paths().database());
        home
    }

    pub(super) fn paths(&self) -> T3Paths {
        T3Paths::new(self.folder.path())
    }

    pub(super) fn database(&self) -> Database {
        Database::new(self.paths().database(), TestClock::sample())
    }

    /// Writes a file of T3's, given its path under the home folder.
    pub(super) fn write(&self, file: &str, text: &str) {
        let path = self.folder.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Adds a row, as T3 would. Objects are stored as JSON text.
    pub(super) fn insert(&self, table: &str, row: Value) {
        let row = row.as_object().unwrap();
        let columns: Vec<_> = row.keys().map(String::as_str).collect();
        let marks = vec!["?"; columns.len()].join(", ");
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({marks})",
            columns.join(", ")
        );
        let values = row.values().map(|value| match value {
            Value::Null => rusqlite::types::Value::Null,
            Value::Number(number) => number.as_i64().unwrap().into(),
            Value::String(text) => text.clone().into(),
            other => other.to_string().into(),
        });
        let connection = Connection::open(self.paths().database()).unwrap();
        connection
            .execute(&sql, rusqlite::params_from_iter(values))
            .unwrap();
    }

    pub(super) fn thread(&self, id: &str, payload: Value) {
        self.insert(
            "orchestration_v2_projection_threads",
            json!({"thread_id": id, "project_id": "project-1", "payload_json": payload}),
        );
    }

    pub(super) fn run(&self, thread: &str, ordinal: i64, status: &str, payload: Value) {
        self.insert(
            "orchestration_v2_projection_runs",
            json!({
                "run_id": format!("{thread}-run-{ordinal}"),
                "thread_id": thread,
                "ordinal": ordinal,
                "status": status,
                "completed_at": payload["completedAt"],
                "payload_json": payload,
            }),
        );
    }

    /// `at` is its `updated_at`.
    pub(super) fn item(&self, thread: &str, item: TestItem<'_>) {
        self.insert(
            "orchestration_v2_projection_turn_items",
            json!({
                "turn_item_id": item.id,
                "thread_id": thread,
                "run_id": format!("{thread}-run-1"),
                "ordinal": item.ordinal,
                "type": item.kind,
                "status": item.status,
                "updated_at": item.at,
                "payload_json": item.payload,
            }),
        );
    }

    /// Changes one column of the rows where `key` is `id`.
    pub(super) fn update(&self, table: &str, key: (&str, &str), column: &str, value: &str) {
        let sql = format!("UPDATE {table} SET {column} = ?1 WHERE {} = ?2", key.0);
        let connection = Connection::open(self.paths().database()).unwrap();
        let changed = connection.execute(&sql, [value, key.1]).unwrap();
        assert!(changed > 0);
    }
}

pub(super) struct TestItem<'a> {
    pub(super) id: &'a str,
    pub(super) ordinal: i64,
    pub(super) kind: &'a str,
    pub(super) status: &'a str,
    pub(super) at: &'a str,
    pub(super) payload: Value,
}

pub(super) fn id(thread: &str) -> ThreadId {
    ThreadId::from(thread)
}
