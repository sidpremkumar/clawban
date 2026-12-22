use std::collections::VecDeque;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::time::Duration;

use clawban_domain::agent_runtime::{RexCli, WorktreeKind};
use clawban_domain::time::SystemClock;
use tempfile::TempDir;

use super::*;
use crate::process::{PATIENT, ProcessRunner, StreamEnd, SystemRunner};
use crate::rex::testing::{NOW, TestClock};

const AGENT: &str = "cb_11111111111111111111111111111111";
const BLOCK: &str = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0012";

struct Home {
    folder: TempDir,
    clock: Arc<TestClock>,
    telemetry: Telemetry,
}

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let states = folder.path().join("states");
        private_files::private_folder(&states).unwrap();
        let clock = Arc::new(TestClock::new());
        let telemetry = Telemetry::new(states, Arc::default(), clock.clone());
        Self {
            folder,
            clock,
            telemetry,
        }
    }

    fn file(&self, agent: &str, block: &str) -> PathBuf {
        self.folder
            .path()
            .join("states")
            .join(file_name(agent, block))
    }

    fn write(&self, state: &str, rest: &str) {
        fs::write(self.file(AGENT, BLOCK), record(BLOCK, state, rest)).unwrap();
    }

    fn state_of(&self, block: &str) -> Option<HookState> {
        self.telemetry.state(&AGENT.into(), &block.into())
    }
}

fn record(block: &str, state: &str, rest: &str) -> String {
    format!(
        r#"{{"agent_id":"{AGENT}","block_id":"{block}","provider":"claude","event":"Stop","state":"{state}"{rest}}}"#
    )
}

#[test]
fn a_state_file_is_read_until_the_program_ends() {
    let home = Home::new();
    assert_eq!(home.state_of(BLOCK), None);
    let rest = r#","updated_at_epoch":1700000000.5,"message":"Use AKIAIOSFODNN7EXAMPLE","tool_name":"Bash""#;
    home.write("waiting", rest);
    let snapshot = home
        .telemetry
        .snapshot(&AGENT.into(), &BLOCK.into())
        .unwrap();
    assert_eq!(
        snapshot.updated_at,
        Timestamp::from_unix_millis(1_700_000_000_500)
    );
    assert_eq!(snapshot.message.as_deref(), Some("Use [REDACTED]"));
    assert_eq!(
        (snapshot.provider, snapshot.state),
        (Some(Provider::Claude), HookState::Waiting)
    );

    // Another length, since the file could have been written twice within one tick of its clock.
    home.write("running", "");
    assert_eq!(home.state_of(BLOCK), Some(HookState::Running));
    // It was killed, so the hook couldn't say so.
    home.telemetry.record_exit(&BLOCK.into(), 137);
    assert_eq!(home.state_of(BLOCK), Some(HookState::Failed));
}

#[test]
fn files_that_could_be_somebody_elses_say_nothing() {
    let home = Home::new();
    let blocks =
        [0x10, 0x11, 0x13, 0x14].map(|n| format!("block:01a2726e-b61e-7f43-9f7e-50d7a73c00{n:x}"));
    let [link, pipe, other, large] = &blocks;
    let outside = home.folder.path().join("outside.json");
    fs::write(&outside, record(link, "completed", "")).unwrap();
    symlink(&outside, home.file(AGENT, link)).unwrap();
    let pipe = home.file(AGENT, pipe);
    let make = ["-c", "mkfifo -m 600 \"$0\"", pipe.to_str().unwrap()];
    let made = SystemRunner::new().run(&Invocation::new(Tool::Zsh, make).timeout(PATIENT));
    assert!(made.unwrap().is_success());
    fs::write(home.file(AGENT, other), record(BLOCK, "completed", "")).unwrap();
    let padding = format!(
        r#","message":"{}""#,
        "x".repeat(MAX_STATE_FILE_BYTES as usize)
    );
    fs::write(
        home.file(AGENT, large),
        record(large, "completed", &padding),
    )
    .unwrap();
    for block in &blocks {
        assert_eq!(home.state_of(block), None, "{block}");
    }
    assert_eq!(home.telemetry.state(&"../../x".into(), &BLOCK.into()), None);

    // A folder that is a link is no better.
    let linked = home.folder.path().join("linked");
    home.write("completed", "");
    symlink(home.folder.path().join("states"), &linked).unwrap();
    let telemetry = Telemetry::new(linked, Arc::default(), home.clock.clone());
    assert_eq!(telemetry.state(&AGENT.into(), &BLOCK.into()), None);
}

#[test]
fn a_coordinators_run_ends_with_its_turn_or_its_program() {
    let home = Home::new();
    let coordinator = RexAgentRef {
        agent_id: AGENT.into(),
        session_id: "session:0001".into(),
        window_id: "window:0001".into(),
        block_id: BLOCK.into(),
        cli: RexCli::Claude,
        model: None,
        worktree_kind: WorktreeKind::None,
        pane_count: None,
    };
    let run = || home.telemetry.latest_run(&coordinator);
    let ended = |seconds: i64, cleanly: bool| {
        let at = Some(Timestamp::from_unix(seconds));
        Some(LatestRun::Ended { at, cleanly })
    };
    assert_eq!(run(), None);
    home.write("waiting", r#","updated_at_epoch":1700000000"#);
    assert_eq!(run(), Some(LatestRun::Active));
    home.write("completed", r#","updated_at_epoch":1700000000"#);
    assert_eq!(run(), ended(1_700_000_000, true));
    home.telemetry.record_exit(&BLOCK.into(), 1);
    assert_eq!(run(), ended(NOW as i64, false));
}

#[test]
fn state_files_go_with_their_agent_or_after_a_week() {
    let home = Home::new();
    let other = "cb_22222222222222222222222222222222";
    let of_other = home.file(other, BLOCK);
    home.write("completed", "");
    fs::write(&of_other, "{}").unwrap();
    home.telemetry.record_exit(&BLOCK.into(), 0);
    home.telemetry.forget(&AGENT.into(), &BLOCK.into());
    assert_eq!(home.state_of(BLOCK), None);
    assert!(of_other.exists());

    let age = |path: &Path, days: u64| {
        let at = home.clock.now() - Duration::from_secs(days * 24 * 60 * 60);
        let file = fs::File::options().append(true).open(path).unwrap();
        file.set_modified(at).unwrap();
    };
    age(&of_other, 6);
    home.telemetry.delete_old_states();
    assert!(of_other.exists());
    age(&of_other, 8);
    home.telemetry.delete_old_states();
    assert!(!of_other.exists());
}

type Stream = (Vec<String>, Result<Option<i32>, ProcessError>);

/// Prints the lines of one stream after the other, then cancels.
struct Streams {
    left: Mutex<VecDeque<Stream>>,
    calls: Mutex<Vec<Vec<String>>>,
}

impl ProcessStreamer for Streams {
    fn stream(
        &self,
        run: &Invocation,
        _: usize,
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&[u8]),
    ) -> Result<StreamEnd, ProcessError> {
        self.calls.lock().unwrap().push(run.args_text());
        let (lines, end) = self.left.lock().unwrap().pop_front().unwrap();
        for line in &lines {
            on_line(line.as_bytes());
        }
        if self.left.lock().unwrap().is_empty() {
            cancel.cancel();
        }
        let printed = !lines.is_empty();
        end.map(|status| StreamEnd { status, printed })
    }
}

#[test]
fn listening_goes_on_after_the_stream_ends() {
    // It waits before it listens again, so this needs a clock that goes on.
    let states = tempfile::tempdir().unwrap();
    let telemetry = Telemetry::new(states.path(), Arc::default(), Arc::new(SystemClock));
    let exited = format!(
        r#"{{"type":"session_event","payload":{{"session_id":"session:0001","event":{{"type":"block_event","payload":{{"block_id":"{BLOCK}","name":"child_exited","payload":{{"exit_code":7}}}}}}}}}}"#
    );
    let closed = format!(
        r#"{{"type":"session_event","payload":{{"session_id":"session:0001","event":{{"type":"block_closed","payload":{{"block_id":"{BLOCK}"}}}}}}}}"#
    );
    let streams = Streams {
        left: Mutex::new(VecDeque::from([
            (vec!["not json".to_owned(), exited], Ok(Some(0))),
            (vec![closed], Ok(Some(0))),
        ])),
        calls: Mutex::default(),
    };
    let (mut events, mut gaps) = (Vec::new(), 0);
    let cancel = CancelToken::default();
    let on_event = &mut |event| events.push(event);
    telemetry.listen(&streams, &cancel, on_event, &mut || gaps += 1);
    let session = Some("session:0001".to_owned());
    let expected = [
        RexEvent::ChildExited {
            session: session.clone(),
            block: BLOCK.to_owned(),
            code: 7,
        },
        RexEvent::BlockClosed {
            session,
            block: BLOCK.to_owned(),
        },
    ];
    assert_eq!((&events[..], gaps), (&expected[..], 1));
    let exit = telemetry.exit_of(&BLOCK.into()).unwrap();
    assert_eq!(exit.code, 7);
    let args = ["--autostart=false", "events", "--all", "--json"];
    assert_eq!(*streams.calls.lock().unwrap(), [args, args]);
}
