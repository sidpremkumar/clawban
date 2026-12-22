use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rustix::io::Errno;
use rustix::process::{Pid, test_kill_process};
use tempfile::TempDir;

use super::spawn::{self, has_exited, run_waiting, wait_for_exit};
use super::stream::{Lines, run_looking};
use super::system::with_tool_folders;
use super::tool::{find, validated};
use super::version::{VersionError, parse_clove, parse_rex};
use super::*;
use crate::poller::CancelToken;

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

fn folder(parent: &Path, name: &str) -> PathBuf {
    let path = parent.join(name);
    fs::create_dir_all(&path).unwrap();
    allow(&path, 0o700);
    path
}

fn allow(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn script(folder: &Path, name: &str, mode: u32, body: &str) -> PathBuf {
    let path = folder.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    allow(&path, mode);
    path
}

/// A runner in a home of its own, where `rex` is a script with this body.
fn runner_with(body: &str) -> (SystemRunner, TempDir) {
    let home = tempfile::tempdir().unwrap();
    script(&folder(home.path(), ".local/bin"), "rex", 0o755, body);
    let runner = SystemRunner {
        home: home.path().to_owned(),
        kill_grace: Duration::from_millis(200),
        ..SystemRunner::new()
    };
    (runner, home)
}

/// The script without arguments, and with all the time it needs.
fn rex() -> Invocation {
    Invocation::new(Tool::Rex, [""; 0]).timeout(PATIENT)
}

// TrustedBinaryLocatorTests

#[test]
fn accepts_root_owned_git_and_a_trusted_link() {
    let git = Tool::Git.locate(Path::new(""), me()).unwrap();
    assert!(git.is_absolute());

    let temp = tempfile::tempdir().unwrap();
    let (bin, real) = (folder(temp.path(), "bin"), folder(temp.path(), "real"));
    let tool = script(&real, "tool-real", 0o755, "exit 0");
    symlink(&tool, bin.join("mytool")).unwrap();
    let found = find("mytool", [bin], me());
    assert_eq!(found, Some(fs::canonicalize(tool).unwrap()));
}

#[test]
fn rejects_a_relative_path_and_a_writable_file_or_folder() {
    assert_eq!(validated(Path::new("bin/rex"), me()), None);
    assert_eq!(find("rex", [PathBuf::from("./relative/bin")], me()), None);

    let temp = tempfile::tempdir().unwrap();
    let bin = folder(temp.path(), "safe");
    let tool = script(&bin, "tool", 0o755, "exit 0");
    assert!(validated(&tool, me()).is_some());
    for mode in [0o777, 0o775, 0o757, 0o644] {
        allow(&tool, mode);
        assert_eq!(validated(&tool, me()), None, "{mode:o}");
    }
    allow(&tool, 0o700);
    for mode in [0o777, 0o770] {
        allow(&bin, mode);
        assert_eq!(validated(&tool, me()), None, "folder {mode:o}");
    }
    assert_eq!(validated(&bin, me()), None, "a folder isn't a program");
}

#[test]
fn rejects_a_file_someone_else_owns() {
    let temp = tempfile::tempdir().unwrap();
    let tool = script(&folder(temp.path(), "bin"), "tool", 0o755, "exit 0");
    assert_eq!(validated(&tool, me() + 1), None);
}

#[test]
fn reads_versions_and_enforces_the_minimum() {
    let version = parse_rex(r#"{"rex_version":"1.0.2-preview.2","api_revision":37}"#).unwrap();
    assert_eq!(version.version, "1.0.2-preview.2");
    assert_eq!(version.api_revision, 37);
    assert_eq!(
        parse_rex(r#"{"rex_version":"1.0.0","api_revision":36}"#),
        Err(VersionError::OldRex(36))
    );
    assert_eq!(parse_rex("{}"), Err(VersionError::UnreadableRex));

    assert_eq!(parse_clove("clove 0.1.48\n").as_deref(), Ok("0.1.48"));
    assert_eq!(
        parse_clove("clove 0.1.47\n"),
        Err(VersionError::OldClove("0.1.47".to_owned()))
    );
    assert!(matches!(
        parse_clove("clove"),
        Err(VersionError::UnreadableClove(_))
    ));
}

#[test]
fn rex_is_found_in_its_app_when_it_is_not_linked() {
    let home = tempfile::tempdir().unwrap();
    let app = "Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS";
    let inside = script(&folder(home.path(), app), "rex", 0o755, "exit 0");
    let folders = [home.path().join(".local/bin"), home.path().join(app)];
    assert_eq!(
        find("rex", folders, me()),
        Some(fs::canonicalize(&inside).unwrap())
    );
    // On a machine with Rex installed, that copy comes first.
    assert!(Tool::Rex.locate(home.path(), me()).is_some());
}

// The runner

#[test]
fn runs_with_its_arguments_folder_stdin_and_status() {
    let (runner, home) = runner_with(r#"echo "$1|$(pwd -P)|$(cat)"; echo oops >&2; exit 3"#);
    let run = Invocation::new(Tool::Rex, ["$HOME; `id`"])
        .timeout(PATIENT)
        .in_folder(home.path())
        .stdin("typed");
    let output = runner.run(&run).unwrap();
    let here = fs::canonicalize(home.path()).unwrap();
    assert_eq!(
        output.stdout_text(),
        format!("$HOME; `id`|{}|typed\n", here.display()),
        "no shell reads the arguments"
    );
    assert_eq!(output.stderr_text(), "oops\n");
    assert_eq!(output.status, Some(3));
}

#[test]
fn the_environment_is_the_allow_list_and_what_the_call_adds() {
    let (mut runner, _home) = runner_with("/usr/bin/env");
    runner.env = with_tool_folders(vec![("PATH", "/mine".into()), ("USER", "sam".into())]);
    let output = runner.run(&rex().env("NO_COLOR", "1")).unwrap();
    let text = output.stdout_text();
    let mut names: Vec<_> = text
        .lines()
        .filter_map(|l| Some(l.split_once('=')?.0))
        // The shell that runs the script adds these.
        .filter(|name| !["PWD", "SHLVL", "_"].contains(name))
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["NO_COLOR", "PATH", "USER"]);
    assert!(text.contains("PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/mine\n"));
}

#[test]
fn a_tool_that_is_nowhere_is_not_installed() {
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(find("clove", [empty.path().to_owned()], me()), None);
    let error = ProcessError::NotInstalled(Tool::Clove);
    assert_eq!(
        error.to_string(),
        "clove isn't installed where Clawban looks for it"
    );
}

/// What a run that never ends by itself had printed at its timeout. A busy Mac can take long to start a script, so one
/// that wasn't `ready` by then gets another run with twice the time, for as often as that takes.
fn timed_out(
    run: impl Fn(Duration) -> Result<Output, ProcessError>,
    ready: impl Fn(&Output) -> bool,
) -> Output {
    for timeout in (1..).map(|tries| Duration::from_secs(1 << tries)) {
        let Err(ProcessError::TimedOut { after, partial, .. }) = run(timeout) else {
            panic!("it was ended");
        };
        assert_eq!(after, timeout);
        if ready(&partial) {
            return *partial;
        }
    }
    unreachable!("it goes on until the script is ready")
}

/// Whether something was written to `file`.
fn is_written(file: &Path) -> bool {
    fs::metadata(file).is_ok_and(|meta| meta.len() > 0)
}

#[test]
fn a_hung_process_is_ended_at_its_timeout() {
    let (runner, _home) = runner_with("echo started; exec sleep 86400");
    let partial = timed_out(
        |timeout| runner.run(&rex().timeout(timeout)),
        |partial| !partial.stdout.is_empty(),
    );
    assert_eq!(partial.stdout_text(), "started\n");
    assert_eq!(partial.status, None, "SIGTERM ended it");
}

#[test]
fn a_process_that_ignores_sigterm_is_killed() {
    // The loop is the shell's own, so SIGTERM reaches nothing that would obey it.
    let (runner, home) = runner_with("trap '' TERM; echo $$ > \"$1\"; while :; do :; done");
    let pid_file = home.path().join("pid");
    let run = Invocation::new(Tool::Rex, [&pid_file]);
    timed_out(
        |timeout| runner.run(&run.clone().timeout(timeout)),
        |_| is_written(&pid_file),
    );
    wait_until_gone(&pid_file);
}

/// Returns once the process whose id is in this file is gone. One that isn't our child is reaped by launchd, soon after.
/// What the scripts leave running sleeps for a day, so it is gone only when it was ended.
fn wait_until_gone(pid_file: &Path) {
    let pid = fs::read_to_string(pid_file).unwrap();
    let pid = Pid::from_raw(pid.trim().parse().unwrap()).unwrap();
    while test_kill_process(pid).is_ok() {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Shell text that starts a process which ignores SIGTERM, then writes its id and the shell's own to files in `$HOME`.
const WITH_A_STUBBORN_CHILD: &str = "cd \"$HOME\"
(trap '' TERM; while :; do sleep 0.05; done) &
echo $! > child; echo $$ > parent";

/// [`runner_with`], whose script has that home as `$HOME`.
fn runner_at_home(body: &str) -> (SystemRunner, TempDir) {
    let (mut runner, home) = runner_with(body);
    runner.env = vec![
        ("HOME", home.path().into()),
        ("PATH", "/bin:/usr/bin".into()),
    ];
    (runner, home)
}

#[test]
fn a_timeout_ends_everything_the_process_started() {
    let (runner, home) = runner_at_home(&format!(
        "echo up; {WITH_A_STUBBORN_CHILD}; exec sleep 86400"
    ));
    let parent = home.path().join("parent");
    let partial = timed_out(
        |timeout| runner.run(&rex().timeout(timeout)),
        |_| is_written(&parent),
    );
    assert_eq!(partial.stdout_text(), "up\n");
    wait_until_gone(&parent);
    wait_until_gone(&home.path().join("child"));
}

#[test]
fn what_the_process_started_gets_the_grace_too() {
    let (mut runner, home) = runner_at_home(
        "cd \"$HOME\"
(trap 'sleep 0.3; echo > tidied; exit' TERM; echo > ready; while :; do sleep 0.05; done) &
exec sleep 86400",
    );
    // Over as soon as the child is.
    runner.kill_grace = PATIENT;
    timed_out(
        |timeout| runner.run(&rex().timeout(timeout)),
        |_| is_written(&home.path().join("ready")),
    );
    assert!(
        home.path().join("tidied").exists(),
        "SIGTERM ended the parent at once, and the child still got to finish"
    );
}

/// Runs the runner's `rex` with `wait` in place of the real wait.
fn run_with_wait(
    runner: &SystemRunner,
    timeout: Duration,
    wait: impl Fn(Pid) -> Result<(), Errno> + Send + 'static,
) -> Result<Output, ProcessError> {
    let program = runner.locate(Tool::Rex).unwrap();
    let run = rex().timeout(timeout);
    run_waiting(&program, &run, &runner.env, runner.kill_grace, wait)
}

#[test]
fn a_failed_wait_ends_in_a_timeout() {
    // It closes its streams, so only the timeout is left to wait for.
    let (runner, home) = runner_at_home(
        "echo $$ > \"$HOME/pid\"; exec >&- 2>&-; sleep 0.5; echo > \"$HOME/late\"; exec sleep 86400",
    );
    // `late` is there only when it had its full time.
    timed_out(
        |timeout| run_with_wait(&runner, timeout, |_| Err(Errno::CHILD)),
        |_| is_written(&home.path().join("late")),
    );
    wait_until_gone(&home.path().join("pid"));
}

#[test]
fn an_interrupted_wait_is_made_again() {
    let (runner, _home) = runner_with("echo done; exit 3");
    let waits = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&waits);
    let result = run_with_wait(&runner, PATIENT, move |pid| {
        if count.fetch_add(1, Ordering::Relaxed) < 2 {
            return Err(Errno::INTR);
        }
        wait_for_exit(pid)
    });
    let output = result.unwrap();
    assert_eq!(
        (output.status, output.stdout_text()),
        (Some(3), "done\n".into())
    );
    assert_eq!(waits.load(Ordering::Relaxed), 3);
}

#[test]
fn a_child_left_behind_does_not_hold_up_the_result() {
    let (runner, _home) = runner_with("sleep 86400 & echo done");
    let output = runner.run(&rex()).unwrap();
    assert_eq!(output.stdout_text(), "done\n");
}

#[test]
fn a_flood_of_output_is_refused_and_a_large_one_is_not() {
    let (runner, _home) = runner_with("exec yes");
    let run = rex().output_limit(100_000);
    let too_large = ProcessError::OutputTooLarge {
        tool: Tool::Rex,
        limit: 100_000,
    };
    assert_eq!(runner.run(&run), Err(too_large));

    // More than a pipe holds, on both streams at once.
    let (runner, _home) =
        runner_with("head -c 300000 /dev/zero; head -c 300000 /dev/zero >&2; exit 0");
    let output = runner.run(&rex()).unwrap();
    assert_eq!(
        (output.stdout.len(), output.stderr.len()),
        (300_000, 300_000)
    );
}

#[test]
fn stdin_nobody_reads_is_no_failure() {
    let (runner, _home) = runner_with("exit 0");
    let output = runner.run(&rex().stdin(vec![0; 1_000_000])).unwrap();
    assert!(output.is_success());
}

#[test]
fn the_fake_records_its_calls() {
    let fake = FakeRunner::always(Ok(Output::ok("hi")));
    let run = Invocation::new(Tool::Gh, ["auth", "status"]);
    assert_eq!(fake.run(&run).unwrap().stdout_text(), "hi");
    assert_eq!(fake.calls(), [run]);
}

// Streaming

fn stream(
    runner: &SystemRunner,
    cancel: &CancelToken,
) -> (Result<StreamEnd, ProcessError>, Vec<String>) {
    let mut lines = Vec::new();
    let end = runner.stream(&rex(), 10, cancel, &mut |line| {
        lines.push(String::from_utf8_lossy(line).into_owned());
        if line == b"last" {
            cancel.cancel();
        }
    });
    (end, lines)
}

#[test]
fn lines_arrive_whole_and_the_long_ones_are_dropped() {
    let (runner, _home) = runner_with(
        "printf 'on'; printf 'e\\n\\ntwo\\n12345678901\\n1234567890\\nunfinished'; exit 3",
    );
    let (end, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(lines, ["one", "two", "1234567890", "unfinished"]);
    let expected = StreamEnd {
        status: Some(3),
        printed: true,
    };
    assert_eq!(end, Ok(expected));

    let missing = SystemRunner {
        home: "/nonexistent".into(),
        ..runner
    };
    // A real `rex` in a shared folder would be found; there is none in this one.
    if missing.locate(Tool::Rex).is_none() {
        let (end, _) = stream(&missing, &CancelToken::default());
        assert_eq!(end, Err(ProcessError::NotInstalled(Tool::Rex)));
    }
}

#[test]
fn a_last_line_without_a_newline_is_handed_over() {
    // The end of the stream, and the end of a process whose child still holds the stream.
    for body in ["printf 'one\\nend'", "sleep 86400 & printf 'one\\nend'"] {
        let (runner, _home) = runner_with(body);
        let (end, lines) = stream(&runner, &CancelToken::default());
        assert_eq!(end.unwrap().status, Some(0), "{body}");
        assert_eq!(lines, ["one", "end"], "{body}");
    }

    // Cancelled while the process runs on.
    let (runner, _home) = runner_with("printf 'last\\nend'; exec sleep 86400");
    let (end, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(end.unwrap().status, None);
    assert_eq!(lines, ["last", "end"]);
}

#[test]
fn a_last_line_that_is_too_long_is_dropped() {
    let (runner, _home) = runner_with("printf 'one\\n12345678901'");
    let (_, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(lines, ["one"]);
}

#[test]
fn cancelling_a_stream_ends_everything_the_process_started() {
    let (runner, home) = runner_at_home(&format!(
        "{WITH_A_STUBBORN_CHILD}; echo last; exec sleep 86400"
    ));
    let (end, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(
        (end.unwrap().status, lines),
        (None, vec!["last".to_owned()])
    );
    wait_until_gone(&home.path().join("parent"));
    wait_until_gone(&home.path().join("child"));
}

#[test]
fn cancelling_a_stream_ends_the_process() {
    // It ignores SIGTERM, so only SIGKILL ends it.
    let (runner, home) = runner_at_home(
        "trap '' TERM; echo $$ > \"$HOME/pid\"; echo last; while :; do sleep 0.05; done",
    );
    let (end, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(
        (end.unwrap().status, lines),
        (None, vec!["last".to_owned()])
    );
    wait_until_gone(&home.path().join("pid"));
}

#[test]
fn a_stream_ends_with_its_process_even_when_a_child_holds_it() {
    let (runner, home) = runner_at_home("sleep 86400 & echo $! > \"$HOME/child\"; echo one");
    let (end, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(
        (end.unwrap().status, lines),
        (Some(0), vec!["one".to_owned()])
    );
    wait_until_gone(&home.path().join("child"));
}

#[test]
fn a_stream_that_closes_takes_what_the_process_started_along() {
    let (mut runner, home) = runner_at_home(
        "sleep 86400 > /dev/null & echo $! > \"$HOME/child\"; echo one; exec >&-; sleep 0.1; exit 3",
    );
    runner.kill_grace = PATIENT;
    let (end, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(
        (end.unwrap().status, lines),
        (Some(3), vec!["one".to_owned()]),
        "it got the time to exit by itself"
    );
    wait_until_gone(&home.path().join("child"));
}

/// A script that exits at once and leaves a child which prints `last` every `gap` seconds. The child ignores SIGTERM and
/// a closed stream, so only SIGKILL ends it.
fn leaves_a_chatty_child(gap: &str) -> String {
    format!(
        "cd \"$HOME\"
(trap '' TERM PIPE; while [ ! -s parent ]; do sleep 0.01; done; while :; do sleep {gap}; echo last; done) &
echo $! > child; echo $$ > parent"
    )
}

/// Streams the runner's `rex` with `look` in place of the real look at whether it has exited.
fn stream_looking(
    runner: &SystemRunner,
    cancel: &CancelToken,
    on_line: &mut dyn FnMut(&[u8]),
    look: impl Fn(Pid) -> Result<bool, Errno>,
) -> Result<StreamEnd, ProcessError> {
    let program = runner.locate(Tool::Rex).unwrap();
    let command = spawn::command(&program, &rex(), &runner.env);
    let lines = Lines::new(10, on_line);
    run_looking(command, Tool::Rex, lines, cancel, runner.kill_grace, look)
}

#[test]
fn cancelling_a_stream_ends_a_child_that_outlived_the_process() {
    // Around the time between two looks, so the cancel comes before and after the exit was seen.
    for gap in ["0.01", "0.04", "0.06", "0.08"] {
        let (runner, home) = runner_at_home(&leaves_a_chatty_child(gap));
        let (end, _) = stream(&runner, &CancelToken::default());
        assert_eq!(end.unwrap().status, Some(0), "{gap}");
        wait_until_gone(&home.path().join("parent"));
        wait_until_gone(&home.path().join("child"));
    }
}

#[test]
fn a_cancel_right_after_the_exit_was_seen_ends_the_child_too() {
    let (runner, home) = runner_at_home(&leaves_a_chatty_child("0.2"));
    let cancel = CancelToken::default();
    let end = stream_looking(&runner, &cancel, &mut |_| {}, |pid| {
        let exited = has_exited(pid)?;
        if exited {
            cancel.cancel();
        }
        Ok(exited)
    });
    assert_eq!(end.unwrap().status, Some(0));
    assert!(cancel.is_cancelled());
    wait_until_gone(&home.path().join("parent"));
    wait_until_gone(&home.path().join("child"));
}

#[test]
fn a_failed_look_ends_everything_and_is_the_error() {
    let quiet = WITH_A_STUBBORN_CHILD.replace(") &", ") > /dev/null &");
    // While the process holds its stream, and after it closed it.
    for then in ["", "exec >&-; "] {
        let (runner, home) = runner_at_home(&format!("{quiet}; {then}exec sleep 86400"));
        let parent = home.path().join("parent");
        let end = stream_looking(&runner, &CancelToken::default(), &mut |_| {}, |_| {
            // Not before the script is ready.
            if is_written(&parent) {
                Err(Errno::CHILD)
            } else {
                Ok(false)
            }
        });
        let failed = ProcessError::Start {
            tool: Tool::Rex,
            reason: std::io::Error::from(Errno::CHILD).to_string(),
        };
        assert_eq!(end, Err(failed), "{then}");
        wait_until_gone(&parent);
        wait_until_gone(&home.path().join("child"));
    }
}

#[test]
fn a_panic_over_a_line_ends_everything() {
    let (runner, home) = runner_at_home(&format!(
        "{WITH_A_STUBBORN_CHILD}; echo last; exec sleep 86400"
    ));
    let caught = std::panic::catch_unwind(|| {
        runner.stream(&rex(), 10, &CancelToken::default(), &mut |_| {
            panic!("on purpose")
        })
    });
    assert!(caught.is_err());
    wait_until_gone(&home.path().join("parent"));
    wait_until_gone(&home.path().join("child"));
}
