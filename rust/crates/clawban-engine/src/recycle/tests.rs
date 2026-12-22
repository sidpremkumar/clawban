//! ContextPressureAndRecycleTests.swift

use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use clawban_domain::coordinator::updates::CURRENT_VERSION;
use clawban_domain::coordinator::{Captain, HandoffDigest};
use clawban_domain::ids::{BoardId, ThreadId};
use clawban_domain::mission::decisions::MissionDecision;
use clawban_domain::pr::watch::PrWatch;
use clawban_domain::time::Span;
use clawban_integrations::rex::telemetry::{HookSnapshot, HookState};
use clawban_integrations::rex::transcript::project_folder_name;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::db::sample::{Layout, SampleHome};
use rusqlite::Connection;

use super::digest::{Digests, Section, Status, missing_sections, session_of, text_of};
use super::pressure::Level;
use super::rex_meter::{Request, RexMeter, estimate_from_lines};
use super::swap::{Recycled, recover, recycle};
use super::t3_meter::T3Meter;
use crate::command::{
    BoardCommand, CanvasCommand, CanvasDraft, CoordinatorCommand, Seat, WatchEdit,
};
use crate::crew::Place;
use crate::outbound::Outbound;
use crate::outbound::fakes::FakeHands;
use crate::outbox::{Line, Mail};
use crate::ports::fakes::Fakes;
use crate::testing::{Rig, T0, pane};

// How full a session is

/// The sample database with an empty thread of ours.
struct Threads {
    home: SampleHome,
    db: Connection,
}

impl Threads {
    fn new() -> Self {
        let home = SampleHome::build(Layout::Current).unwrap();
        let db = Connection::open(home.database()).unwrap();
        db.execute_batch(
            "INSERT INTO orchestration_v2_projection_threads (thread_id, payload_json) VALUES ('t-1',
                 '{\"modelSelection\":{\"instanceId\":\"claudeAgent\",\"model\":\"claude-opus-4-6\"}}');",
        )
        .unwrap();
        Self { home, db }
    }

    fn add(&self, ordinal: i64, kind: &str, status: &str, payload: &str) {
        self.db
            .execute(
                "INSERT INTO orchestration_v2_projection_turn_items VALUES (?1, 't-1', 'run-1', ?2, ?3, ?4, ?5, ?6)",
                (
                    format!("i{ordinal}"),
                    ordinal,
                    kind,
                    status,
                    format!("2026-12-20T10:0{ordinal}:00Z"),
                    payload,
                ),
            )
            .unwrap();
    }

    fn database(&self) -> Database {
        Database::new(self.home.database(), Fakes::at(T0).clock)
    }
}

fn text(letter: &str, count: usize) -> String {
    format!(r#"{{"text":"{}"}}"#, letter.repeat(count))
}

#[test]
fn a_t3_thread_counts_from_its_last_compaction_that_worked() {
    let threads = Threads::new();
    threads.add(1, "assistant_message", "completed", &text("a", 600_000));
    let summary = format!(r#"{{"summary":"{}"}}"#, "s".repeat(4000));
    threads.add(2, "compaction", "completed", &summary);
    threads.add(3, "assistant_message", "completed", &text("p", 40_000));
    let timed_out = r#"{"failure":{"message":"compaction timed out"}}"#;
    threads.add(4, "compaction", "failed", timed_out);
    let limited = r#"{"failed":true,"error":"rate limited"}"#;
    threads.add(5, "compaction", "completed", limited);

    let mut meter = T3Meter::new("t-1".into());
    let health = meter.measure(&threads.database(), None).unwrap().unwrap();
    assert!(!health.is_exact);
    assert_eq!((health.tokens, health.limit), (11_000, 200_000));
    assert_eq!(health.level(), Level::Healthy);
}

#[test]
fn a_t3_message_that_grows_in_place_is_counted_again() {
    let threads = Threads::new();
    threads.add(1, "assistant_message", "running", &text("s", 8));
    let database = threads.database();
    let mut meter = T3Meter::new("t-1".into());
    let first = meter.measure(&database, None).unwrap().unwrap();
    assert_eq!(first.level(), Level::Healthy);

    // Neither its time nor its status changes.
    let grown = text("x", 600_000);
    let change = "UPDATE orchestration_v2_projection_turn_items SET payload_json = ?1 WHERE turn_item_id = 'i1'";
    threads.db.execute(change, [&grown]).unwrap();
    let second = meter.measure(&database, None).unwrap().unwrap();
    assert_eq!(second.tokens, 150_000);
    assert_eq!(second.level(), Level::Elevated);
}

fn usage(input: u32, read: u32, made: u32, pad: usize) -> String {
    let text = "z".repeat(pad);
    format!(
        r#"{{"type":"assistant","message":{{"role":"assistant","model":"claude-opus-4-6","content":[{{"type":"text","text":"{text}"}}],"usage":{{"input_tokens":{input},"cache_read_input_tokens":{read},"cache_creation_input_tokens":{made}}}}}}}"#
    ) + "\n"
}

fn hook(transcript: &Path) -> HookSnapshot {
    HookSnapshot {
        provider: None,
        event: "PostToolUse".to_owned(),
        state: HookState::Running,
        updated_at: T0,
        transcript_path: Some(transcript.to_string_lossy().into_owned()),
        message: None,
        tool_name: None,
        cwd: None,
    }
}

#[test]
fn a_rex_transcript_is_read_again_after_20_kb_or_a_turn() {
    let folder = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(folder.path()).unwrap();
    let (workspace, projects) = (root.join("repo-a"), root.join("projects"));
    let own = projects.join(project_folder_name(&workspace));
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&own).unwrap();
    let transcript = own.join("session-1.jsonl");
    fs::write(&transcript, usage(10_000, 130_000, 8_000, 2)).unwrap();
    let hook = hook(&transcript);
    let running = Request {
        workspace: &workspace,
        projects: &projects,
        hook: Some(&hook),
        model: Some("claude-opus-4-6"),
        turn_ended: false,
    };
    let ended = Request {
        turn_ended: true,
        ..running
    };
    let append = |line: String| {
        let mut file = OpenOptions::new().append(true).open(&transcript).unwrap();
        file.write_all(line.as_bytes()).unwrap();
    };

    let mut meter = RexMeter::default();
    let first = meter.measure(&running).unwrap();
    assert!(first.is_exact);
    assert_eq!((first.tokens, first.level()), (148_000, Level::Elevated));
    assert_eq!(meter.reads(), 1);

    append(usage(15_000, 140_000, 10_000, 2));
    assert_eq!(meter.measure(&running).unwrap().tokens, 148_000);
    assert_eq!(meter.reads(), 1, "a small addition can wait");
    let after = meter.measure(&ended).unwrap();
    assert_eq!((after.tokens, after.level()), (165_000, Level::High));
    assert_eq!(meter.reads(), 2);

    append(usage(20_000, 145_000, 10_000, 22_000));
    assert_eq!(meter.measure(&running).unwrap().tokens, 175_000);
    assert_eq!(meter.reads(), 3);
}

#[test]
fn a_rex_transcript_of_another_project_is_not_read() {
    let folder = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(folder.path()).unwrap();
    let (workspace, projects) = (root.join("repo-a"), root.join("projects"));
    fs::create_dir_all(projects.join(project_folder_name(&workspace))).unwrap();
    fs::create_dir_all(projects.join("other")).unwrap();
    let secret = projects.join("other/secret.jsonl");
    fs::write(&secret, usage(190_000, 0, 0, 2)).unwrap();
    let hook = hook(&secret);
    let request = Request {
        workspace: &workspace,
        projects: &projects,
        hook: Some(&hook),
        model: None,
        turn_ended: false,
    };
    assert_eq!(RexMeter::default().measure(&request), None);
}

#[test]
fn a_rex_transcript_behind_a_link_is_not_read() {
    let folder = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(folder.path()).unwrap();
    let (workspace, projects) = (root.join("repo-a"), root.join("projects"));
    let name = project_folder_name(&workspace);
    let own = projects.join(&name);
    fs::create_dir_all(&own).unwrap();
    let measured = |projects: &Path, transcript: &Path| {
        let hook = hook(transcript);
        RexMeter::default().measure(&Request {
            workspace: &workspace,
            projects,
            hook: Some(&hook),
            model: None,
            turn_ended: false,
        })
    };
    let real = own.join("session.jsonl");
    fs::write(&real, usage(190_000, 0, 0, 2)).unwrap();
    assert_eq!(measured(&projects, &real).unwrap().tokens, 190_000);

    let link = own.join("link.jsonl");
    symlink(&real, &link).unwrap();
    assert_eq!(measured(&projects, &link), None, "even to one of its own");

    // The project's folder is itself a link.
    let elsewhere = root.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    symlink(&own, elsewhere.join(&name)).unwrap();
    let linked = elsewhere.join(&name).join("session.jsonl");
    assert_eq!(measured(&elsewhere, &linked), None);
}

#[test]
fn a_pane_without_a_transcript_is_estimated_from_its_lines() {
    let lines = [
        "old ".repeat(100_000),
        "/compact".to_owned(),
        "new ".repeat(10_000),
        r#"{"type":"compaction","status":"failed","error":"boom"}"#.to_owned(),
    ];
    let health = estimate_from_lines(&lines, Some("gpt-5.4"));
    assert!(!health.is_exact);
    assert_eq!(health.limit, 200_000);
    assert!((9_501..11_000).contains(&health.tokens), "{health:?}");
}

// The handoff

const DIGEST: &str = "## Goal\nShip context pressure.\n\n## Current state\nIn progress on a stacked branch.\n\n\
    ## Open items\n- Finish the tests\n\n## Next action\nRun them.\n\n## Blockers\nNone.\n";

fn digest_by(session: &str) -> String {
    format!("Session: {session}\n\n{DIGEST}")
}

#[test]
fn sections_go_by_many_names() {
    assert_eq!(missing_sections(DIGEST), []);
    let other = "**Objective**: ship\n- Status — fine\n### Remaining\nTwo cards\n**Next step:** merge\nBlocked: no";
    assert_eq!(missing_sections(other), []);
    // Said in passing, "in progress" is no heading, and a heading with nothing under it says nothing.
    let bare = "## Goal\n## Current state\nIn progress\n## Next action\n\n# Notes\nmore";
    let missing = [
        Section::Goal,
        Section::OpenItems,
        Section::NextAction,
        Section::Blockers,
    ];
    assert_eq!(missing_sections(bare), missing);
}

#[test]
fn the_session_is_named_near_the_top() {
    let named = |text: &str| session_of(text).map(|id| id.to_string());
    assert_eq!(
        named("# Digest\n**Session:** `t-9`\n").as_deref(),
        Some("t-9")
    );
    assert_eq!(named("Session:\n"), None);
    assert_eq!(named(&format!("{}Session: t-9", "\n".repeat(20))), None);
}

#[test]
fn a_canvas_is_read_as_lines() {
    let page = "<h3>Goal</h3><p>Ship &amp; <b>rest</b></p><br/>a < b";
    let text = text_of(page);
    let lines: Vec<_> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(lines, ["Goal", "Ship &  rest", "a < b"]);
}

struct Desk {
    rig: Rig,
    board: BoardId,
    folder: PathBuf,
    hands: std::sync::Arc<FakeHands>,
    out: Outbound,
    mail: Mail,
}

impl Desk {
    fn new(change: impl FnOnce(&Rig, BoardId)) -> Self {
        let rig = Rig::new();
        let board = rig.project("Trailhead");
        rig.use_t3(board);
        rig.set_captain(board, "old");
        change(&rig, board);
        let hands = FakeHands::shared();
        let folder = rig.root().path().join("digests");
        fs::create_dir_all(&folder).unwrap();
        Self {
            out: hands.live(rig.fakes.clock.clone()),
            mail: Mail::new(T0),
            rig,
            board,
            folder,
            hands,
        }
    }

    fn digests(&self) -> Digests<'_> {
        Digests::of(&self.rig.engine)
    }

    fn write(&self, text: &str, age: Span) {
        let file = File::create(self.digests().file(self.board)).unwrap();
        (&file).write_all(text.as_bytes()).unwrap();
        let written = T0.unix_millis() - age.as_seconds() * 1000;
        let since = Duration::from_millis(written.unsigned_abs());
        file.set_modified(SystemTime::UNIX_EPOCH + since).unwrap();
    }

    fn check(&self) -> Status {
        let view = self.rig.view();
        let place = Place::find(&view, self.board, Seat::Captain).unwrap();
        let live = &place.thread().unwrap().thread_id;
        self.digests().check(&view, &place, live, T0)
    }

    fn recycle(&self) -> Recycled {
        let who = (self.board, Seat::Captain);
        recycle(&self.rig.engine, &self.out, &self.mail, who).unwrap()
    }

    fn captain(&self) -> Captain {
        self.rig.board(self.board).captain.unwrap()
    }
}

#[test]
fn only_a_whole_new_digest_by_the_live_session_will_do() {
    let desk = Desk::new(|rig, board| {
        rig.propose(board, "Work offline");
    });
    // The mission has just changed, which says nothing about a handoff.
    assert_eq!(desk.check(), Status::Missing);

    desk.write(&digest_by("older"), Span::minutes(5));
    let Status::WrongSession(found) = desk.check() else {
        panic!("{:?}", desk.check());
    };
    assert_eq!(found.session_id.as_str(), "older");
    assert!(matches!(
        desk.recycle(),
        Recycled::Asked(Status::WrongSession(_))
    ));
    let sent = desk.hands.take_sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "old");
    assert!(
        sent[0].1.contains("(include `Session: old`)"),
        "{}",
        sent[0].1
    );
    assert_eq!(desk.hands.take(), ["send old"], "nothing was started");

    desk.write(DIGEST, Span::minutes(5));
    assert!(
        matches!(desk.check(), Status::WrongSession(_)),
        "nobody signed it"
    );
    desk.write(&digest_by("old"), Span::minutes(121));
    let stale = desk.check();
    assert!(matches!(stale, Status::Stale { .. }));
    assert_eq!(
        stale.to_string(),
        "Latest digest is 2h 1m old (must be within 2h)."
    );
    let (partial, _) = DIGEST.split_once("## Blockers").unwrap();
    desk.write(&format!("Session: old\n{partial}"), Span::minutes(2));
    assert_eq!(
        desk.check().to_string(),
        "Digest is missing required sections: Blockers."
    );
    desk.write(&digest_by("old"), Span::minutes(2));
    assert!(matches!(desk.check(), Status::Fresh { .. }));
}

#[test]
fn a_noted_path_outside_the_folder_is_not_read() {
    let desk = Desk::new(|_, _| {});
    let outside = desk.rig.root().path().join("outside.md");
    fs::write(&outside, digest_by("old")).unwrap();
    let note = |path: String| {
        desk.rig.run(CoordinatorCommand::SetHandoffDigest {
            board: desk.board,
            seat: Seat::Captain,
            digest: Some(Box::new(HandoffDigest {
                session_id: "old".into(),
                written_at: T0,
                path_or_canvas_id: path,
            })),
        });
    };
    note(outside.to_string_lossy().into_owned());
    assert_eq!(desk.check(), Status::Missing);
    note(
        desk.folder
            .join("../outside.md")
            .to_string_lossy()
            .into_owned(),
    );
    assert_eq!(desk.check(), Status::Missing);
}

fn watch(number: u64, thread: &str) -> PrWatch {
    PrWatch {
        url: format!("https://github.com/acme/trailhead/pull/{number}"),
        number,
        thread_id: thread.into(),
        since: T0,
        why: None,
        last_reported: None,
        card_id: None,
    }
}

#[test]
fn a_new_session_takes_over_everything_at_once() {
    let desk = Desk::new(|rig, board| {
        rig.set_minion(board, "minion-1");
        for watch in [watch(42, "old"), watch(99, "minion-1")] {
            rig.run(BoardCommand::Watch(board, WatchEdit::Add(watch)));
        }
        rig.propose(board, "Work offline");
        rig.run(CanvasCommand::Publish {
            board,
            canvas: Box::new(CanvasDraft {
                id: Some("handoff-c1".to_owned()),
                title: Some("Handoff".to_owned()),
                html: "<h3>Goal</h3><p>Ship offline</p><h3>Current state</h3><p>Stage 2</p><h3>Open items</h3>\
                       <p>PR #42</p><h3>Next action</h3><p>Merge #42</p><h3>Blockers</h3><p>None</p>"
                    .to_owned(),
                queries: std::collections::BTreeMap::new(),
                summary: None,
                favorite: None,
                mission: None,
            }),
        });
        rig.run(CoordinatorCommand::SetHandoffDigest {
            board,
            seat: Seat::Captain,
            digest: Some(Box::new(HandoffDigest {
                session_id: "old".into(),
                written_at: T0,
                path_or_canvas_id: "canvas:handoff-c1".to_owned(),
            })),
        });
        rig.run(CoordinatorCommand::SetInstructionsVersion {
            board,
            thread: "old".into(),
            version: CURRENT_VERSION,
        });
    });
    let board = desk.board;
    // The settled decision and the notes, which take a mission's whole planning to get to.
    desk.rig.put(|work| {
        let mission = &mut work.missions.get_mut(&board).unwrap().edit()[0];
        mission.decisions = vec![MissionDecision {
            number: 1,
            question: "Conflict policy?".to_owned(),
            answer: "Keep conflict copy".to_owned(),
            answered_at: T0,
        }];
        mission.notes = Some("Stage 1 merged; Stage 2 running.".to_owned());
    });
    let (old, agent): (ThreadId, ThreadId) = ("old".into(), "agent-1".into());
    {
        let mut mail = desk.mail.lock();
        mail.outbox.queue(&old, Line::new("TRL-10: PR #42 ready"));
        mail.replies
            .asked(&agent, &old, Some(&"minion-1".into()), T0);
    }
    let engine = desk.rig.engine.clone();
    *desk.hands.on_start.lock().unwrap() = Some(Box::new(move || {
        let view = engine.view();
        let captain = view.board(board).unwrap().captain.as_ref().unwrap();
        assert_eq!(
            captain.thread.thread_id.as_str(),
            "old",
            "it keeps the seat until then"
        );
    }));

    let done = Recycled::Replaced {
        old: old.clone(),
        new: "new-1".into(),
        is_old_retired: true,
    };
    assert_eq!(desk.recycle(), done);
    assert_eq!(
        desk.hands.take(),
        ["start [⚓ captain]: Trailhead", "retire old"]
    );
    let prompt = desk.hands.prompts.lock().unwrap()[0].clone();
    for part in [
        "Read and continue from the handoff digest/canvas (`canvas:handoff-c1`)",
        "- D1: Conflict policy? -> Keep conflict copy",
        "Stage 1 merged; Stage 2 running.",
    ] {
        assert!(prompt.contains(part), "missing: {part}\n{prompt}");
    }

    let captain = desk.captain();
    assert_eq!(captain.thread.thread_id.as_str(), "new-1");
    assert_eq!(captain.thread.instructions_version, Some(CURRENT_VERSION));
    let watches = desk.rig.board(board).watched_prs;
    let watchers: Vec<_> = watches.iter().map(|w| w.thread_id.as_str()).collect();
    assert_eq!(watchers, ["new-1", "minion-1"]);
    let mail = desk.mail.lock();
    let threads: Vec<_> = mail.outbox.threads().into_iter().collect();
    assert_eq!(threads, ["new-1".into()]);
    assert_eq!(mail.replies.asker(&agent), Some(&"new-1".into()));
}

#[test]
fn whoever_got_the_seat_meanwhile_keeps_it() {
    let desk = Desk::new(|_, _| {});
    desk.write(&digest_by("old"), Span::minutes(1));
    let (engine, board) = (desk.rig.engine.clone(), desk.board);
    *desk.hands.on_start.lock().unwrap() = Some(Box::new(move || {
        let mine = Box::new(Captain::new("mine", T0));
        let set = CoordinatorCommand::SetCaptain(board, Some(mine));
        engine.apply(set).unwrap();
    }));
    let overtaken = Recycled::Overtaken {
        by: Some("mine".into()),
    };
    assert_eq!(desk.recycle(), overtaken);
    assert_eq!(desk.captain().thread.thread_id.as_str(), "mine");
    assert_eq!(
        desk.hands.take(),
        ["start [⚓ captain]: Trailhead"],
        "nobody was retired"
    );
}

#[test]
fn a_rex_captain_is_retired_only_after_its_successor_has_the_seat() {
    let desk = Desk::new(|rig, board| rig.use_rex(board));
    let board = desk.board;
    desk.rig.put(|work| {
        let captain = work.boards.get_mut(board).unwrap().captain.as_mut();
        captain.unwrap().thread.rex = Some(pane("block:old"));
    });
    desk.write(&digest_by("old"), Span::minutes(1));
    assert!(matches!(
        desk.recycle(),
        Recycled::Replaced {
            is_old_retired: true,
            ..
        }
    ));
    assert_eq!(
        desk.hands.take(),
        ["start [⚓ captain]: Trailhead", "retire old"]
    );
}

// ChatErrorRecoveryAndToastTests

#[test]
fn a_captain_whose_thread_broke_is_replaced_without_a_handoff_and_leaves_its_watches() {
    let desk = Desk::new(|rig, board| {
        let add = WatchEdit::Add(watch(10, "old"));
        rig.run(BoardCommand::Watch(board, add));
    });
    let line = Line::new("PR #10 is ready");
    desk.mail.lock().outbox.queue(&"old".into(), line);
    let who = (desk.board, Seat::Captain);
    let recovered = recover(&desk.rig.engine, &desk.out, &desk.mail, who).unwrap();
    let replaced = Recycled::Replaced {
        old: "old".into(),
        new: "new-1".into(),
        is_old_retired: false,
    };
    assert_eq!(recovered, replaced);
    let started = ["start [⚓ captain]: Trailhead"];
    assert_eq!(desk.hands.take(), started, "the old thread is left alone");
    let watches = desk.rig.board(desk.board).watched_prs;
    assert_eq!(watches[0].thread_id.as_str(), "new-1");
    let threads = desk.mail.lock().outbox.threads();
    assert_eq!(threads.into_iter().collect::<Vec<_>>(), ["new-1".into()]);
}

#[test]
fn a_dry_run_keeps_the_old_session() {
    let mut desk = Desk::new(|_, _| {});
    desk.out = Outbound::dry_run(desk.rig.fakes.clock.clone());
    assert_eq!(desk.recycle(), Recycled::DryRun, "nobody was asked");
    desk.write(&digest_by("old"), Span::minutes(1));
    assert_eq!(desk.recycle(), Recycled::DryRun);
    assert_eq!(desk.captain().thread.thread_id.as_str(), "old");
}
