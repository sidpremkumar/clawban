use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use tempfile::TempDir;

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

fn rex() -> Invocation {
    Invocation::new(Tool::Rex, [""; 0])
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

#[test]
fn a_hung_process_is_ended_at_its_timeout() {
    let (runner, _home) = runner_with("echo started; exec sleep 600");
    let run = rex().timeout(Duration::from_secs(2));
    let Err(ProcessError::TimedOut { after, partial, .. }) = runner.run(&run) else {
        panic!("it was ended");
    };
    assert_eq!(after, Duration::from_secs(2));
    assert_eq!(partial.stdout_text(), "started\n");
    assert_eq!(partial.status, None, "SIGTERM ended it");
}

#[test]
fn a_process_that_ignores_sigterm_is_killed() {
    // The loop is the shell's own, so SIGTERM reaches nothing that would obey it.
    let (runner, home) = runner_with("trap '' TERM; echo $$ > \"$1\"; while :; do :; done");
    let pid_file = home.path().join("pid");
    let run = Invocation::new(Tool::Rex, [&pid_file]).timeout(Duration::from_secs(2));
    assert!(matches!(
        runner.run(&run),
        Err(ProcessError::TimedOut { .. })
    ));
    let pid = fs::read_to_string(pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let pid = rustix::process::Pid::from_raw(pid).unwrap();
    assert!(
        rustix::process::test_kill_process(pid).is_err(),
        "it is gone and reaped"
    );
}

#[test]
fn a_child_left_behind_does_not_hold_up_the_result() {
    let (runner, _home) = runner_with("sleep 30 & echo done");
    let output = runner.run(&rex().timeout(Duration::from_secs(20))).unwrap();
    assert_eq!(output.stdout_text(), "done\n");
}

#[test]
fn a_flood_of_output_is_refused_and_a_large_one_is_not() {
    let (runner, _home) = runner_with("exec yes");
    let run = rex().output_limit(100_000).timeout(Duration::from_secs(20));
    let too_large = ProcessError::OutputTooLarge {
        tool: Tool::Rex,
        limit: 100_000,
    };
    assert_eq!(runner.run(&run), Err(too_large));

    // More than a pipe holds, on both streams at once.
    let (runner, _home) =
        runner_with("head -c 300000 /dev/zero; head -c 300000 /dev/zero >&2; exit 0");
    let output = runner.run(&rex().timeout(Duration::from_secs(20))).unwrap();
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

#[test]
fn only_spawn_starts_processes() {
    fn starting(folder: &Path, found: &mut Vec<PathBuf>) {
        // In two parts, so this file isn't one of them.
        let start = concat!("Command", "::new");
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                starting(&path, found);
            } else if fs::read_to_string(&path).is_ok_and(|text| text.contains(start)) {
                found.push(path);
            }
        }
    }
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    starting(&src, &mut found);
    assert_eq!(found, [src.join("process/spawn.rs")]);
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
    assert_eq!(lines, ["one", "two", "1234567890"]);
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
fn cancelling_a_stream_ends_the_process() {
    // It ignores SIGTERM, so only SIGKILL ends it.
    let (runner, home) = runner_with(
        "trap '' TERM; echo $$ > \"$HOME/pid\"; echo last; while :; do sleep 0.05; done",
    );
    let runner = SystemRunner {
        env: vec![
            ("HOME", home.path().into()),
            ("PATH", "/bin:/usr/bin".into()),
        ],
        ..runner
    };
    let (end, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(
        (end.unwrap().status, lines),
        (None, vec!["last".to_owned()])
    );
    let pid = fs::read_to_string(home.path().join("pid")).unwrap();
    let pid = rustix::process::Pid::from_raw(pid.trim().parse().unwrap()).unwrap();
    assert!(
        rustix::process::test_kill_process(pid).is_err(),
        "it is gone"
    );
}

#[test]
fn a_stream_ends_with_its_process_even_when_a_child_holds_it() {
    let (runner, _home) = runner_with("sleep 30 & echo one");
    let (end, lines) = stream(&runner, &CancelToken::default());
    assert_eq!(
        (end.unwrap().status, lines),
        (Some(0), vec!["one".to_owned()])
    );
}
