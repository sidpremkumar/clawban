//! `rex-audit.log`: which agents Clawban started, messaged and stopped in Rex. Never what was said.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::agent_runtime::RexAgentRef;
use clawban_domain::ids::{AgentId, BoardId, CardId, RexBlockId};
use clawban_domain::time::{Clock, Timestamp};
use serde::Serialize;

use super::private_files;

/// The log moves to `rex-audit.log.1` before it would grow over this.
const MOST_BYTES: u64 = 5 * 1024 * 1024;
const LONGEST_TEXT: usize = 200;

/// One line of the log. The fields are in the order of the keys, which is alphabetical.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Entry {
    #[serde(skip_serializing_if = "Option::is_none")]
    agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    block_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    board_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    card_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cli: Option<&'static str>,
    event: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool: Option<String>,
    ts: String,
}

impl Entry {
    /// Something that happened, such as `spawn`.
    pub fn new(event: &'static str) -> Self {
        Self {
            event,
            ..Self::default()
        }
    }

    /// Which agent, and where it is.
    #[must_use]
    pub fn agent(mut self, agent: &RexAgentRef) -> Self {
        self.agent_id = Some(agent.agent_id.to_string());
        self.session_id = Some(agent.session_id.to_string());
        self.block_id = Some(agent.block_id.to_string());
        self.cli = Some(super::cli_name(agent.cli));
        self
    }

    /// Who called a tool, as far as it is known: the agent, and the pane it is in.
    #[must_use]
    pub fn caller(mut self, agent: Option<&AgentId>, block: Option<&RexBlockId>) -> Self {
        self.agent_id = agent.map(ToString::to_string);
        self.block_id = block.map(|b| cut(b.as_str()));
        self
    }

    #[must_use]
    pub const fn role(mut self, role: &'static str) -> Self {
        self.role = Some(role);
        self
    }

    #[must_use]
    pub fn on(mut self, board: BoardId, card: Option<CardId>) -> Self {
        self.board_id = Some(board.to_string());
        self.card_id = card.map(|card| card.to_string());
        self
    }

    /// The Clawban tool an agent called.
    #[must_use]
    pub fn tool(mut self, tool: &str) -> Self {
        self.tool = Some(cut(tool));
        self
    }

    #[must_use]
    pub fn reason(mut self, reason: &str) -> Self {
        self.reason = Some(cut(reason));
        self
    }
}

/// As much of somebody else's words as goes into the log.
fn cut(text: &str) -> String {
    text.chars().take(LONGEST_TEXT).collect()
}

/// The log file.
pub struct AuditLog {
    file: PathBuf,
    most: u64,
    clock: Arc<dyn Clock>,
    writing: Mutex<()>,
}

impl AuditLog {
    pub fn new(file: impl Into<PathBuf>, clock: Arc<dyn Clock>) -> Self {
        Self {
            file: file.into(),
            most: MOST_BYTES,
            clock,
            writing: Mutex::default(),
        }
    }

    /// Where the log is in the app's data folder, the path of a `DataRoot`. That is never the shipped app's folder, and
    /// `~/Library/Logs/Clawban` holds the shipped app's own log.
    pub fn file_in(data_root: &Path) -> PathBuf {
        data_root.join("logs/rex-audit.log")
    }

    /// Adds `entry`. A log that can't be written never stops the work it is about.
    pub fn record(&self, mut entry: Entry) {
        entry.ts = Timestamp::from(self.clock.now()).to_string();
        let Ok(mut line) = serde_json::to_vec(&entry) else {
            return;
        };
        line.push(b'\n');
        let _writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = private_files::append(&self.file, &line, self.most);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;
    use crate::rex::testing::TestClock;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn each_entry_is_a_line_and_a_full_log_moves_aside() {
        let folder = tempfile::tempdir().unwrap();
        let file = AuditLog::file_in(folder.path());
        let mut log = AuditLog::new(&file, Arc::new(TestClock::new()));
        log.record(Entry::new("send").reason(&"é".repeat(300)).tool("a/b"));
        let line = fs::read_to_string(&file).unwrap();
        assert_eq!(
            line,
            format!(
                "{{\"event\":\"send\",\"reason\":\"{}\",\"tool\":\"a/b\",\"ts\":\"{}\"}}\n",
                "é".repeat(200),
                Timestamp::from(TestClock::new().now())
            )
        );
        assert_eq!((mode(&file), mode(file.parent().unwrap())), (0o600, 0o700));

        log.most = 500;
        log.record(Entry::new("spawn").role("card"));
        let old = file.with_file_name("rex-audit.log.1");
        assert_eq!(fs::read_to_string(&old).unwrap(), line);
        assert!(fs::read_to_string(&file).unwrap().contains("spawn"));

        fs::remove_file(&file).unwrap();
        symlink(&old, &file).unwrap();
        log.record(Entry::new("detach"));
        assert_eq!(
            fs::read_to_string(&old).unwrap(),
            line,
            "links aren't followed"
        );
    }

    #[test]
    fn what_a_caller_can_put_in_an_entry_is_cut() {
        let folder = tempfile::tempdir().unwrap();
        let file = AuditLog::file_in(folder.path());
        let log = AuditLog::new(&file, Arc::new(TestClock::new()));
        let long = "é".repeat(100_000);
        let block = RexBlockId::from(long.as_str());
        let entry = Entry::new("auth_deny").tool(&long).reason(&long);
        log.record(entry.caller(None, Some(&block)));
        let text = fs::read_to_string(&file).unwrap();
        let line: serde_json::Value = serde_json::from_str(&text).unwrap();
        for field in ["tool", "reason", "block_id"] {
            assert_eq!(line[field], "é".repeat(LONGEST_TEXT), "{field}");
        }
    }

    #[test]
    fn a_caller_is_named_as_far_as_it_is_known() {
        let folder = tempfile::tempdir().unwrap();
        let file = AuditLog::file_in(folder.path());
        let log = AuditLog::new(&file, Arc::new(TestClock::new()));
        let (agent, block) = (AgentId::from("cb_1"), RexBlockId::from("block:1"));
        log.record(Entry::new("auth_deny").caller(Some(&agent), Some(&block)));
        log.record(Entry::new("auth_deny").caller(None, None));
        let text = fs::read_to_string(&file).unwrap();
        let lines: Vec<_> = text.lines().collect();
        assert!(lines[0].starts_with(
            "{\"agent_id\":\"cb_1\",\"block_id\":\"block:1\",\"event\":\"auth_deny\""
        ));
        assert!(lines[1].starts_with("{\"event\":\"auth_deny\",\"ts\""));
    }

    #[test]
    fn the_log_is_in_the_data_folder_and_never_in_one_of_the_shipped_app() {
        let folder = tempfile::tempdir().unwrap();
        let library = folder.path().join("Library");
        let shipped = ["Logs/Clawban", "Application Support/Clawban"].map(|f| library.join(f));
        for folder in &shipped {
            fs::create_dir_all(folder).unwrap();
            fs::write(folder.join("rex-audit.log"), "the shipped app's").unwrap();
        }
        // The folder of a dev build, and one that `$CLAWBAN_HOME` names.
        for root in [
            library.join("Application Support/Clawban-RuneDev"),
            folder.path().join("elsewhere"),
        ] {
            let file = AuditLog::file_in(&root);
            assert!(file.starts_with(&root), "{file:?}");
            assert!(!shipped.iter().any(|folder| file.starts_with(folder)));
            AuditLog::new(&file, Arc::new(TestClock::new())).record(Entry::new("spawn"));
            assert!(fs::read_to_string(&file).unwrap().contains("spawn"));
        }
        for folder in &shipped {
            assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
            let log = fs::read_to_string(folder.join("rex-audit.log")).unwrap();
            assert_eq!(log, "the shipped app's");
        }
    }
}
