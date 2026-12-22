//! Whether T3's database still has the tables and columns the queries use.

use std::fmt;

use super::{Database, DbError, Reader, text};

pub(super) const COLUMNS: &str = include_str!("sql/table_columns.sql");

/// Every table the queries read, with the columns they use.
pub(super) const REQUIRED: [(&str, &[&str]); 9] = [
    (
        "projection_projects",
        &[
            "project_id",
            "title",
            "workspace_root",
            "updated_at",
            "deleted_at",
            "archived_at",
            "default_model_selection_json",
        ],
    ),
    (
        "orchestration_v2_projection_threads",
        &[
            "thread_id",
            "project_id",
            "active_provider_thread_id",
            "updated_at",
            "archived_at",
            "deleted_at",
            "payload_json",
        ],
    ),
    (
        "orchestration_v2_projection_runs",
        &[
            "run_id",
            "thread_id",
            "ordinal",
            "status",
            "completed_at",
            "payload_json",
        ],
    ),
    (
        "orchestration_v2_projection_messages",
        &["message_id", "payload_json"],
    ),
    (
        "orchestration_v2_projection_turn_items",
        &[
            "turn_item_id",
            "thread_id",
            "run_id",
            "ordinal",
            "type",
            "status",
            "updated_at",
            "payload_json",
        ],
    ),
    (
        "orchestration_v2_projection_runtime_requests",
        &["thread_id", "status"],
    ),
    (
        "orchestration_v2_projection_provider_threads",
        &["provider_thread_id", "thread_id", "payload_json"],
    ),
    (
        "orchestration_v2_projection_provider_sessions",
        &["provider_session_id", "thread_id", "status"],
    ),
    (
        "orchestration_v2_projection_subagents",
        &[
            "thread_id",
            "status",
            "started_at",
            "updated_at",
            "payload_json",
        ],
    ),
];

/// Something a query uses that T3's database doesn't have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    Table(&'static str),
    Column {
        table: &'static str,
        column: &'static str,
    },
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Table(table) => write!(f, "the table {table}"),
            Self::Column { table, column } => write!(f, "the column {column} of {table}"),
        }
    }
}

/// T3 changed its database: it lacks what the queries use.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("T3's database has changed and is missing {}", list(.missing))]
pub struct SchemaDrift {
    pub missing: Vec<Missing>,
}

fn list(missing: &[Missing]) -> String {
    let names: Vec<_> = missing.iter().map(ToString::to_string).collect();
    names.join(", ")
}

impl Database {
    /// Whether every table and column the queries use is there; the error names what isn't.
    pub fn schema_check(&self) -> Result<(), DbError> {
        self.read(check)
    }
}

pub(super) fn check(reader: &Reader<'_>) -> Result<(), DbError> {
    let mut missing = Vec::new();
    for (table, columns) in REQUIRED {
        let found = reader.rows(COLUMNS, [table], |row| text(row, 0))?;
        if found.is_empty() {
            missing.push(Missing::Table(table));
            continue;
        }
        let absent = columns
            .iter()
            .filter(|column| !found.iter().any(|name| name == *column));
        missing.extend(absent.map(|column| Missing::Column { table, column }));
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(SchemaDrift { missing }.into())
    }
}
