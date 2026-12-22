use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use clawban_domain::card::agent::{AgentStatus, RequestKind};
use clawban_domain::ids::ProjectId;
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::pr::PrState;
use clawban_domain::time::SystemClock;
use serde_json::json;

use super::runs::{RunSignature, needs_refresh};
use super::sample::{Layout, SAMPLE_NOW, SampleHome};
use super::state::{Run, run_status};
use super::*;
use crate::rex::redact::Redactor;
use crate::t3::command::{Command, ProviderSessionId, RunId};
use crate::t3::db::messages::new_messages;
use crate::t3::db::queue::Push;
use crate::t3::fixture::{TestClock, TestHome, TestItem, id};
use crate::t3::models::OptionValue;

fn sample(layout: Layout) -> (SampleHome, Database) {
    let home = SampleHome::build(layout).unwrap();
    let database = Database::new(home.database(), TestClock::sample());
    (home, database)
}

fn missing() -> Database {
    Database::new("/nonexistent/statev2.sqlite", TestClock::sample())
}

#[test]
fn reuses_the_connection_and_reopens_when_the_file_is_replaced() {
    let home = TestHome::new();
    let database = home.database();
    assert_eq!(database.opens(), 0);
    let title = |database: &Database| {
        let threads = database.threads().unwrap();
        threads.first().map(|thread| thread.title.clone())
    };
    home.thread("t", json!({"title": "one"}));
    assert_eq!(title(&database).as_deref(), Some("one"));
    assert_eq!(title(&database).as_deref(), Some("one"));
    assert_eq!(database.opens(), 1);

    let other = TestHome::new();
    other.thread("t", json!({"title": "two"}));
    fs::rename(other.paths().database(), home.paths().database()).unwrap();
    assert_eq!(title(&database).as_deref(), Some("two"));
    assert_eq!(database.opens(), 2);

    database.close();
    assert_eq!(title(&database).as_deref(), Some("two"));
    assert_eq!(database.opens(), 3);
}

#[test]
fn a_missing_database_says_where_it_should_be() {
    let error = missing().threads().unwrap_err();
    assert_eq!(
        error.to_string(),
        "T3 Code has no database at /nonexistent/statev2.sqlite"
    );
    assert_eq!(missing().schema_check(), Err(error));
    assert!(missing().thread_snapshot(&id("x")).is_err());
    assert!(missing().model_selection(&id("x")).is_err());
    assert!(missing().latest_runs().is_err());
}

#[test]
fn a_file_that_is_no_database_is_unreadable() {
    let home = TestHome::new();
    home.write(
        "userdata/statev2.sqlite",
        "not a database, but long enough to be looked at",
    );
    let error = home.database().threads().unwrap_err();
    assert!(matches!(error, DbError::Unreadable(_)), "{error}");
}

#[test]
fn reads_from_many_threads_take_turns() {
    let (_home, database) = sample(Layout::Current);
    std::thread::scope(|scope| {
        let read = || database.threads().unwrap().len();
        let reads: Vec<_> = (0..20).map(|_| scope.spawn(read)).collect();
        for read in reads {
            assert_eq!(read.join().unwrap(), 9);
        }
    });
    assert_eq!(database.opens(), 1);
}

#[test]
fn writes_are_refused() {
    let (home, database) = sample(Layout::Current);
    let before = fs::read(home.database()).unwrap();
    let writes = [
        "INSERT INTO projection_projects (project_id, title, workspace_root, updated_at) VALUES ('x', 'x', 'x', 'x')",
        "UPDATE projection_projects SET title = 'x'",
        "DELETE FROM projection_projects",
        "CREATE TABLE mine (id TEXT)",
    ];
    for write in writes {
        let refused = database.read(|reader| {
            let error = reader.connection.execute_batch(write).unwrap_err();
            Ok(error.sqlite_error_code())
        });
        assert_eq!(
            refused.unwrap(),
            Some(rusqlite::ErrorCode::ReadOnly),
            "{write}"
        );
        // Nor can turning the pragma off open it up.
        let still = database.read(|reader| {
            reader
                .connection
                .pragma_update(None, "query_only", false)
                .unwrap();
            Ok(reader.connection.execute_batch(write).is_err())
        });
        assert!(still.unwrap(), "{write}");
    }
    assert_eq!(fs::read(home.database()).unwrap(), before);
}

/// Every query compiles against a database with exactly the tables and columns the check asks for, so the check misses
/// none that a query uses.
#[test]
fn the_check_covers_every_query() {
    let home = TestHome::new();
    let path = home.paths().database();
    fs::remove_file(&path).unwrap();
    let connection = Connection::open(&path).unwrap();
    for (table, columns) in schema::REQUIRED {
        connection
            .execute_batch(&format!("CREATE TABLE {table} ({})", columns.join(", ")))
            .unwrap();
    }
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/t3/db/sql");
    let mut queries = 0;
    for file in fs::read_dir(folder).unwrap() {
        let file = file.unwrap().path();
        let sql = fs::read_to_string(&file).unwrap();
        assert!(
            sql.starts_with("-- "),
            "{file:?} doesn't say where it comes from"
        );
        connection
            .prepare(&sql)
            .unwrap_or_else(|e| panic!("{file:?}: {e}"));
        queries += 1;
    }
    assert!(queries > 20);
    assert_eq!(home.database().schema_check(), Ok(()));
}

#[test]
fn a_missing_column_or_table_is_named() {
    for (table, columns) in schema::REQUIRED {
        for column in columns {
            let home = TestHome::new();
            let connection = Connection::open(home.paths().database()).unwrap();
            let renamed = format!("ALTER TABLE {table} RENAME COLUMN {column} TO other");
            connection.execute_batch(&renamed).unwrap();
            let missing = vec![Missing::Column { table, column }];
            assert_eq!(
                home.database().schema_check(),
                Err(SchemaDrift { missing }.into())
            );
        }
        let home = TestHome::new();
        let connection = Connection::open(home.paths().database()).unwrap();
        connection
            .execute_batch(&format!("DROP TABLE {table}"))
            .unwrap();
        let missing = vec![Missing::Table(table)];
        assert_eq!(
            home.database().schema_check(),
            Err(SchemaDrift { missing }.into())
        );
    }
}

#[test]
fn a_query_on_a_changed_database_says_what_is_missing() {
    let (_home, database) = sample(Layout::Drifted);
    let error = database.threads().unwrap_err();
    assert_eq!(
        error.to_string(),
        "T3's database has changed and is missing the column completed_at of orchestration_v2_projection_runs, the \
         table orchestration_v2_projection_provider_sessions"
    );
    assert_eq!(database.schema_check(), Err(error));
}

#[test]
fn lists_threads_as_t3_does() {
    let (_home, database) = sample(Layout::Current);
    assert_eq!(database.schema_check(), Ok(()));
    let threads = database.threads().unwrap();
    let rows: Vec<_> = threads
        .iter()
        .map(|t| (t.id.as_str(), t.title.as_str(), t.status))
        .collect();
    let expected = [
        (
            "thread-elevation",
            "[🦞 Trailhead] Draw the elevation profile",
            AgentStatus::Running,
        ),
        (
            "thread-maps",
            "[🦞 Trailhead] Add offline maps",
            AgentStatus::Waiting,
        ),
        (
            "thread-captain",
            "[⚓ captain]: Trailhead",
            AgentStatus::Completed,
        ),
        (
            "thread-sharing",
            "[🦞 Trailhead] Share a trip by link",
            AgentStatus::Completed,
        ),
        (
            "thread-import",
            "[🦞 Cookbook] Import recipes from a page",
            AgentStatus::Failed,
        ),
        (
            "thread-cleanup",
            "[🦞 Cookbook] Clear out old photos",
            AgentStatus::Waiting,
        ),
        (
            "thread-weather",
            "[🦞 Trailhead] Show the weather on a trip",
            AgentStatus::Running,
        ),
        (
            "thread-captain-cookbook",
            "[⚓ captain]: Cookbook",
            AgentStatus::Completed,
        ),
        (
            "thread-captain-garden",
            "[⚓ captain]: Herb garden",
            AgentStatus::Interrupted,
        ),
    ];
    assert_eq!(rows, expected);
    assert_eq!(threads[1].branch.as_deref(), Some("sample/offline-maps"));
    assert!(threads[7].settled && !threads[8].settled);

    let projects = database.projects().unwrap();
    let names: Vec<_> = projects.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(names, ["Trailhead", "Cookbook"]);
    let titles = database
        .titles(&[id("thread-captain"), id("nope")])
        .unwrap();
    let captain = "[⚓ captain]: Trailhead".to_owned();
    assert_eq!(titles, HashMap::from([(id("thread-captain"), captain)]));
    assert!(database.titles(&[]).unwrap().is_empty());
}

fn run(ordinal: i64, status: &str) -> Run {
    Run {
        ordinal,
        status: crate::t3::json::status(status),
        held: false,
        started: true,
        completed_at: None,
        silent: false,
    }
}

fn done(run: Run, at: i64) -> Run {
    Run {
        completed_at: Some(Timestamp::from_unix(at)),
        ..run
    }
}

#[test]
fn no_runs_is_idle() {
    assert_eq!(run_status(Vec::new()), Some(AgentStatus::Idle));
}

#[test]
fn the_latest_run_wins() {
    let status = |a, b| run_status(vec![run(1, a), run(2, b)]);
    assert_eq!(
        status("completed", "interrupted"),
        Some(AgentStatus::Interrupted)
    );
    assert_eq!(status("failed", "completed"), Some(AgentStatus::Completed));
}

#[test]
fn a_live_run_beats_a_later_queued_one() {
    let status = |a| run_status(vec![run(1, a), run(2, "queued")]);
    assert_eq!(status("running"), Some(AgentStatus::Running));
    assert_eq!(status("waiting"), Some(AgentStatus::Waiting));
}

#[test]
fn a_held_queued_run_is_skipped() {
    let queued = |held| Run {
        held,
        ..run(2, "queued")
    };
    let status = |held| run_status(vec![run(1, "completed"), queued(held)]);
    assert_eq!(status(true), Some(AgentStatus::Completed));
    assert_eq!(status(false), Some(AgentStatus::Queued));
}

#[test]
fn silent_compaction_runs_are_ignored() {
    let silent = Run {
        silent: true,
        ..run(2, "running")
    };
    let status = run_status(vec![run(1, "completed"), silent]);
    assert_eq!(status, Some(AgentStatus::Completed));
}

/// A steered message: its run was cancelled before it started, while an earlier one kept going.
#[test]
fn a_run_cancelled_before_it_started_is_skipped_when_an_earlier_one_outlived_it() {
    let cancelled = || Run {
        started: false,
        ..done(run(2, "cancelled"), 100)
    };
    let status = |earlier| run_status(vec![earlier, cancelled()]);
    assert_eq!(
        status(done(run(1, "completed"), 200)),
        Some(AgentStatus::Completed)
    );
    assert_eq!(
        status(done(run(1, "completed"), 50)),
        Some(AgentStatus::Cancelled)
    );
}

#[test]
fn an_unknown_status_leaves_it_to_the_cli() {
    assert_eq!(run_status(vec![run(1, "exploded")]), None);
    let home = TestHome::new();
    home.thread("t", json!({}));
    home.run("t", 1, "exploded", json!({}));
    assert_eq!(home.database().thread_snapshot(&id("t")), Ok(None));
}

#[test]
fn a_snapshot_has_what_the_thread_says() {
    let (_home, database) = sample(Layout::Current);
    let maps = database
        .thread_snapshot(&id("thread-maps"))
        .unwrap()
        .unwrap();
    assert_eq!(maps.status, AgentStatus::Waiting);
    assert_eq!(maps.pending_request_count, 1);
    assert_eq!(maps.branch.as_deref(), Some("sample/offline-maps"));
    let folder = "/Users/sample/code/trailhead-offline-maps";
    assert_eq!(maps.worktree_path.as_deref(), Some(folder));
    assert_eq!(maps.updated_at, "2026-12-07T17:02:00Z".parse().ok());
    assert_eq!(maps.model.unwrap().model.model, "claude-opus-5-5");
    assert_eq!(maps.settled, Some(false));

    let sharing = database
        .thread_snapshot(&id("thread-sharing"))
        .unwrap()
        .unwrap();
    let prs: Vec<_> = sharing
        .pull_requests
        .iter()
        .map(|pr| (pr.number, pr.state))
        .collect();
    assert_eq!(
        prs,
        [(42, Some(PrState::Open))],
        "without the dismissed one"
    );
    let cookbook = id("thread-captain-cookbook");
    let cookbook = database.thread_snapshot(&cookbook).unwrap().unwrap();
    assert_eq!(cookbook.settled, Some(true));
    assert_eq!(database.thread_snapshot(&id("thread-deleted")), Ok(None));
    assert_eq!(database.thread_snapshot(&id("nope")), Ok(None));
}

#[test]
fn compaction_of_an_idle_thread_is_silent_unless_it_failed() {
    let home = TestHome::new();
    home.thread("t", json!({}));
    home.run(
        "t",
        1,
        "completed",
        json!({"startedAt": "2026-12-07T10:00:00.000Z"}),
    );
    home.run("t", 2, "running", json!({"userMessageId": "m"}));
    home.insert(
        "orchestration_v2_projection_messages",
        json!({"message_id": "m", "payload_json": {"idleCompaction": {}}}),
    );
    let status = || {
        home.database()
            .thread_snapshot(&id("t"))
            .unwrap()
            .unwrap()
            .status
    };
    assert_eq!(status(), AgentStatus::Completed);
    home.insert(
        "orchestration_v2_projection_turn_items",
        json!({
            "turn_item_id": "i", "thread_id": "t", "run_id": "t-run-2", "ordinal": 1, "type": "compaction",
            "status": "failed", "updated_at": "2026-12-07T10:00:00.000Z", "payload_json": {},
        }),
    );
    assert_eq!(status(), AgentStatus::Running);
}

#[test]
fn model_selection_reads_the_thread_and_what_the_provider_reported() {
    let home = TestHome::new();
    let selection = |level: &str| {
        json!({"instanceId": "antigravity", "model": "gemini-4-neon",
               "options": [{"id": "thought_level", "value": level}]})
    };
    home.insert(
        "orchestration_v2_projection_provider_threads",
        json!({"provider_thread_id": "pt-1", "thread_id": "th-1",
               "payload_json": {"nativeMetadata": {"modelSelection": selection("medium")}}}),
    );
    home.insert(
        "orchestration_v2_projection_threads",
        json!({"thread_id": "th-1", "active_provider_thread_id": "pt-1",
               "payload_json": {"modelSelection": selection("xhigh")}}),
    );
    home.insert(
        "orchestration_v2_projection_threads",
        json!({"thread_id": "th-deleted", "deleted_at": "2026-01-01T00:00:00Z",
               "payload_json": {"modelSelection": selection("low")}}),
    );
    let database = home.database();
    let state = database.model_selection(&id("th-1")).unwrap().unwrap();
    let level = |level: &str| Some(OptionValue::Choice(level.to_owned()));
    assert_eq!(state.selection.model.provider, "antigravity");
    assert_eq!(
        state.selection.option("thought_level").cloned(),
        level("xhigh")
    );
    let reported = state.reported.unwrap();
    assert_eq!(reported.option("thought_level").cloned(), level("medium"));
    assert_eq!(database.model_selection(&id("th-deleted")), Ok(None));
    assert_eq!(database.model_selection(&id("th-missing")), Ok(None));
}

#[test]
fn project_default_model_keeps_its_options() {
    let (_home, database) = sample(Layout::Current);
    let default = |project| database.project_default_model(&ProjectId::from(project));
    let trailhead = default("project-trailhead").unwrap().unwrap();
    assert_eq!(trailhead.model.model, "claude-opus-5-5");
    let high = OptionValue::Choice("high".to_owned());
    assert_eq!(trailhead.option("effort"), Some(&high));
    assert_eq!(default("project-cookbook"), Ok(None));
}

fn signature(ordinal: i64, status: &str) -> RunSignature {
    RunSignature {
        ordinal,
        status: status.to_owned(),
    }
}

/// Whether to ask again `seconds` after the last read, with a 20 second interval.
fn refreshes(seconds: i64, now: &RunSignature, before: &RunSignature) -> bool {
    let start = Timestamp::from_unix(1_000_000);
    let at = start + Span::seconds(seconds);
    needs_refresh(Some(start), at, Some(now), Some(before), Span::seconds(20))
}

#[test]
fn a_thread_never_read_is_always_read() {
    let same = signature(1, "running");
    let now = Timestamp::from_unix(1_000_000);
    assert!(needs_refresh(
        None,
        now,
        Some(&same),
        Some(&same),
        Span::seconds(20)
    ));
}

#[test]
fn the_same_run_within_the_interval_is_skipped() {
    let same = signature(1, "running");
    assert!(!refreshes(10, &same, &same));
}

#[test]
fn a_changed_run_is_read_at_once() {
    assert!(refreshes(
        2,
        &signature(1, "completed"),
        &signature(1, "running")
    ));
    assert!(refreshes(
        2,
        &signature(2, "running"),
        &signature(1, "completed")
    ));
}

#[test]
fn the_interval_catches_what_a_run_does_not_show() {
    let same = signature(1, "running");
    assert!(refreshes(20, &same, &same));
}

#[test]
fn latest_runs_by_thread() {
    let (_home, database) = sample(Layout::Current);
    let all = database.latest_runs().unwrap();
    assert_eq!(all[&id("thread-elevation")], signature(2, "queued"));
    assert_eq!(all[&id("thread-elevation")].to_string(), "2:queued");
    assert_eq!(all.len(), 10);
    let one = database
        .latest_runs_of(&[id("thread-maps"), id("nope")])
        .unwrap();
    assert_eq!(
        one,
        HashMap::from([(id("thread-maps"), signature(1, "waiting"))])
    );

    let status = |thread| database.latest_run_status(&id(thread)).unwrap();
    assert_eq!(status("thread-import"), Some(AgentStatus::Failed));
    assert_eq!(status("nope"), None);
}

/// `InboxTests.testLatestRunCountsAWaitingRunAsActive`.
#[test]
fn a_waiting_run_counts_as_going_on() {
    let (_home, database) = sample(Layout::Current);
    let latest = |thread| database.latest_run(&id(thread)).unwrap();
    assert_eq!(latest("thread-maps"), LatestRun::Active);
    assert_eq!(latest("thread-elevation"), LatestRun::Active);
    let ended = LatestRun::Ended {
        at: "2026-12-07T16:40:00Z".parse().ok(),
        cleanly: true,
    };
    assert_eq!(latest("thread-sharing"), ended);
    let never = LatestRun::Ended {
        at: None,
        cleanly: false,
    };
    assert_eq!(latest("nope"), never);
}

#[test]
fn recent_finishes_and_unsettled_threads() {
    let (home, database) = sample(Layout::Current);
    let recent = database.recent_visits().unwrap();
    let sharing = recent[&id("thread-sharing")];
    assert_eq!(sharing.finished_at, "2026-12-07T16:40:00Z".parse().ok());
    assert_eq!(sharing.visited_at, "2026-12-07T16:00:00Z".parse().ok());
    assert!(
        !recent.contains_key(&id("thread-captain-cookbook")),
        "too long ago"
    );

    let garden = HashSet::from([id("thread-captain-garden")]);
    assert_eq!(database.unsettled().unwrap(), garden);
    let among = |threads: &[_]| database.unsettled_of(threads).unwrap();
    assert_eq!(
        among(&[id("thread-captain-garden"), id("thread-maps")]),
        garden
    );
    assert!(among(&[id("thread-maps")]).is_empty() && among(&[]).is_empty());

    let clock = TestClock::at(SAMPLE_NOW + Span::hours(13));
    let later = Database::new(home.database(), clock);
    assert!(later.recent_visits().unwrap().is_empty());
}

#[test]
fn why_a_run_failed() {
    let (_home, database) = sample(Layout::Current);
    let failure = database
        .latest_failure(&id("thread-import"))
        .unwrap()
        .unwrap();
    let said = failure.describe();
    assert_eq!(
        said,
        "Workspace preparation failed: branch_already_exists: a branch named sample/import already exists"
    );
    assert_eq!(failure.code.as_deref(), Some("branch_already_exists"));
    let fix = failures::suggested_fix(Some(&said), Some("sample/import"));
    assert!(fix.contains("(sample/import) already exists"), "{fix}");
    assert_eq!(database.latest_failure(&id("thread-maps")), Ok(None));
}

#[test]
fn the_queue_and_how_to_push_through_it() {
    let (_home, database) = sample(Layout::Current);
    let thread = id("thread-elevation");
    let queue = database.queue(&thread).unwrap();
    let active = RunId::new("run-elevation-1");
    assert_eq!(queue.active, Some(active.clone()));
    let text = "[Captain] Use metres everywhere; the unit setting comes later.";
    assert_eq!(queue.queued[0].text.as_deref(), Some(text));
    let queued = queue.newest_with(text).unwrap().id.clone();
    assert!(queue.holds(&queued) && !queue.queued[0].automatic);
    assert_eq!(queue.newest_with("  "), None);
    let steer = Command::PromoteToSteer {
        thread: thread.clone(),
        queued: queued.clone(),
        target: active.clone(),
    };
    assert_eq!(queue.push(Push::Steer, &thread, &queued), [steer]);
    let stop = Command::interrupt_to_send(thread.clone(), active);
    assert_eq!(queue.push(Push::Interrupt, &thread, &queued), [stop]);

    let idle = database.queue(&id("thread-sharing")).unwrap();
    assert_eq!(idle, queue::Queue::default());
    let sessions = database.live_sessions(&id("thread-maps")).unwrap();
    assert_eq!(sessions, [ProviderSessionId::new("session-maps")]);
}

#[test]
fn only_what_the_user_typed_is_news() {
    let home = TestHome::new();
    let typed = |item: &str, ordinal, by: &str, text: &str| {
        home.item(
            "t",
            TestItem {
                id: item,
                ordinal,
                kind: "user_message",
                status: "completed",
                at: "2026-12-07T10:00:00.000Z",
                payload: json!({"createdBy": by, "text": text}),
            },
        );
    };
    let database = Arc::new(home.database());
    let latest = || database.latest_user_messages(&[id("t"), id("u")]).unwrap();
    let mut seen = HashMap::new();
    typed("a", 1, "user", "Hello");
    typed("b", 2, "agent", "[Clawban] A card moved.");
    assert_eq!(latest()[&id("t")].text, "Hello");
    assert!(
        new_messages(latest(), &mut seen).is_empty(),
        "the first look"
    );
    typed("c", 3, "user", "And one more");
    assert_eq!(
        new_messages(latest(), &mut seen)[&id("t")].text,
        "And one more"
    );
    assert!(new_messages(latest(), &mut seen).is_empty());
    typed("d", 4, "user", "  ");
    assert!(new_messages(latest(), &mut seen).is_empty());
}

#[test]
fn open_requests_by_thread() {
    let (_home, database) = sample(Layout::Current);
    let request = |thread| {
        database
            .waiting_requests(&id(thread), &Redactor::default())
            .unwrap()
            .pop()
    };
    let maps = request("thread-maps").unwrap();
    assert_eq!(
        (maps.kind, maps.title.as_str()),
        (RequestKind::Question, "Storage limit")
    );
    let cleanup = request("thread-cleanup").unwrap();
    assert_eq!(cleanup.title, "Approve: rm -rf build/old-photos");
    assert_eq!(request("thread-weather").unwrap().title, "Weather API key");
    assert_eq!(request("thread-sharing"), None);
}

/// The thread queries a poll would make are not made at all: one stamp answers for every thread.
#[test]
fn an_unchanged_database_costs_one_query() {
    let (_home, database) = sample(Layout::Current);
    let Reading::Changed(Some(stamp)) = database.changed_since(None) else {
        panic!("a first look is a change");
    };
    database.threads().unwrap();
    database.latest_runs().unwrap();
    take_queries();
    for _ in 0..2 {
        assert_eq!(database.changed_since(Some(stamp)), Reading::Unchanged);
        let queries = take_queries();
        assert_eq!(queries.len(), 1);
        assert!(queries[0].ends_with("PRAGMA data_version\n"));
    }
}

#[test]
fn a_write_changes_the_stamp() {
    let (home, database) = sample(Layout::Current);
    let writer = Connection::open(home.database()).unwrap();
    for mode in ["delete", "wal"] {
        writer.pragma_update(None, "journal_mode", mode).unwrap();
        let before = database.change_stamp().unwrap();
        assert_eq!(database.change_stamp(), Ok(before));
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let rename = "UPDATE projection_projects SET title = 'renamed ' || title";
        writer.execute(rename, []).unwrap();
        assert_eq!(
            database.changed_since(Some(before)),
            Reading::Unchanged,
            "{mode}: nobody can see it yet"
        );
        writer.execute_batch("COMMIT").unwrap();
        let after = database.change_stamp().unwrap();
        assert_ne!(before, after, "{mode}");
        assert_eq!(database.changed_since(Some(after)), Reading::Unchanged);
    }
}

#[test]
fn in_doubt_the_database_has_changed() {
    let (home, database) = sample(Layout::Current);
    let stamp = database.change_stamp().unwrap();
    let is_new = |database: &Database| match database.changed_since(Some(stamp)) {
        Reading::Changed(Some(now)) => now != stamp,
        _ => false,
    };
    let other = Database::new(home.database(), TestClock::sample());
    assert!(is_new(&other), "a stamp of another connection");
    database.close();
    assert!(is_new(&database), "reopened");
    fs::remove_file(home.database()).unwrap();
    assert_eq!(database.changed_since(Some(stamp)), Reading::Changed(None));
    assert!(database.change_stamp().is_err());
}

#[test]
fn turn_items_say_when_nothing_is_new() {
    let home = TestHome::new();
    let say = |name: &str, ordinal| {
        home.item(
            "t",
            TestItem {
                id: name,
                ordinal,
                kind: "assistant_message",
                status: "completed",
                at: "2026-12-07T10:00:00.000Z",
                payload: json!({"text": name}),
            },
        );
    };
    say("a", 1);
    let database = home.database();
    let mut reader = turn_items::TurnItemReader::new(id("t"), turn_items::FIRST_READ);
    let mut read = || match reader.read_changes(&database).unwrap() {
        Reading::Unchanged => None,
        Reading::Changed(items) => Some(items.iter().map(|i| i.id.to_string()).collect::<Vec<_>>()),
    };
    assert_eq!(read(), Some(vec!["a".to_owned()]));
    take_queries();
    assert_eq!((read(), read()), (None, None));
    assert_eq!(take_queries().len(), 2, "one stamp each");
    say("b", 2);
    assert_eq!(read(), Some(vec!["b".to_owned()]));
}

/// The numbers in the pull request: `cargo test --release -p clawban-integrations polling_200 -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn polling_200_unchanged_threads() {
    const ROUNDS: u32 = 20;
    let home = TestHome::new();
    let writer = Connection::open(home.paths().database()).unwrap();
    writer.pragma_update(None, "journal_mode", "wal").unwrap();
    writer.execute_batch("BEGIN").unwrap();
    let table = "orchestration_v2_projection";
    for thread in 0..200 {
        writer
            .execute_batch(&format!(
                "INSERT INTO {table}_threads (thread_id, project_id, payload_json)
                 VALUES ('t{thread}', 'p', '{{\"title\":\"T\"}}');
                 INSERT INTO {table}_runs (run_id, thread_id, ordinal, status, payload_json)
                 VALUES ('t{thread}-r', 't{thread}', 1, 'completed', '{{}}');"
            ))
            .unwrap();
        for item in 0..50 {
            writer
                .execute_batch(&format!(
                    "INSERT INTO {table}_turn_items
                     (turn_item_id, thread_id, run_id, ordinal, type, status, updated_at, payload_json)
                     VALUES ('t{thread}-{item}', 't{thread}', 't{thread}-r', {item}, 'assistant_message', 'completed',
                             '2026-12-07T10:00:{item:02}.000Z', '{{\"text\":\"hello\"}}');"
                ))
                .unwrap();
        }
    }
    writer.execute_batch("COMMIT").unwrap();

    let database = home.database();
    let threads: Vec<_> = (0..200).map(|n| id(&format!("t{n}"))).collect();
    let attachments = home.paths().attachments();
    let new_reader =
        |id: &ThreadId| crate::t3::transcript::TranscriptReader::new(id.clone(), Arc::default());
    let mut readers: Vec<_> = threads.iter().map(new_reader).collect();
    for reader in &mut readers {
        reader.read_changes(&database, &attachments).unwrap();
    }
    let stamp = database.change_stamp().unwrap();
    let redactor = Redactor::default();
    let measure = |what: &str, poll: &mut dyn FnMut()| {
        take_queries();
        let start = SystemClock.instant();
        (0..ROUNDS).for_each(|_| poll());
        let each = start.elapsed() / ROUNDS;
        let queries = take_queries().len() / ROUNDS as usize;
        println!("{what}: {each:?} and {queries} queries for 200 threads");
    };
    measure("before, status reads", &mut || {
        for thread in &threads {
            database.thread_snapshot(thread).unwrap();
            database.waiting_requests(thread, &redactor).unwrap();
            database.background_work(thread).unwrap();
        }
    });
    measure("before, transcripts with read", &mut || {
        for reader in &mut readers {
            assert_eq!(reader.read(&database, &attachments).unwrap().items, []);
        }
    });
    measure("after, transcripts with read_changes", &mut || {
        for reader in &mut readers {
            let read = reader.read_changes(&database, &attachments).unwrap();
            assert_eq!(read, Reading::Unchanged);
        }
    });
    measure("after, changed_since", &mut || {
        assert_eq!(database.changed_since(Some(stamp)), Reading::Unchanged);
    });
}
