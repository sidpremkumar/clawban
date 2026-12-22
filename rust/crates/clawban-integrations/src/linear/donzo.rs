//! Which of Donzo's tasks a ticket is, so its link can open there. Donzo keeps that in a database of its own, which is only
//! read here.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension};

/// Where Donzo keeps its database under the user's `home`.
pub fn database(home: &Path) -> PathBuf {
    home.join("Library/Application Support/app.donzo.sidpremkumar/donzo.db")
}

/// The id of the task that is linked to a ticket. `None` too when Donzo isn't here or its database can't be read: the
/// link opens in Linear then.
pub fn task(database: &Path, identifier: &str) -> Option<String> {
    const LINKED: &str = "SELECT task_id FROM linear_issue_links \
         WHERE identifier = ?1 COLLATE NOCASE AND deleted_at IS NULL LIMIT 1";
    let read = || {
        let donzo = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        donzo.busy_timeout(Duration::from_millis(500))?;
        donzo
            .query_row(LINKED, [identifier], |row| row.get::<_, String>(0))
            .optional()
    };
    read().ok().flatten().filter(|id| !id.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    // LinearOpenerTests
    #[test]
    fn a_ticket_is_looked_up_in_donzos_database() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("donzo.db");
        let donzo = Connection::open(&path).unwrap();
        donzo
            .execute_batch(
                "CREATE TABLE linear_issue_links (task_id TEXT, identifier TEXT, deleted_at INTEGER);
                 INSERT INTO linear_issue_links VALUES ('tsk-1', 'PLA-7', NULL), ('tsk-2', 'PLA-8', 123);",
            )
            .unwrap();
        assert_eq!(task(&path, "pla-7").as_deref(), Some("tsk-1"));
        assert_eq!(task(&path, "PLA-8"), None, "a deleted link doesn't count");
        assert_eq!(task(&path, "PLA-9"), None);
        let missing = folder.path().join("missing.db");
        assert_eq!(task(&missing, "PLA-7"), None);
        assert!(!missing.exists(), "reading makes no database");
    }
}
