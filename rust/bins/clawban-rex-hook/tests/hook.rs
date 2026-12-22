//! Runs the real binary, as a coding agent CLI does.
#![cfg(test)]

use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use clawban_rex_protocol::state::{HookState, StateFile, file_name};

const AGENT: &str = "cb_0123456789abcdef0123456789abcdef";
const BLOCK: &str = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0001";

/// A folder of its own for each test, emptied first.
fn folder(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn run(args: &[&str], pane: Option<(&str, &str)>, payload: &[u8]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_clawban-rex-hook"));
    command
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some((agent, block)) = pane {
        command
            .env("CLAWBAN_AGENT_ID", agent)
            .env("REX_BLOCK", block);
    }
    let mut child = command.spawn().unwrap();
    // Outside a pane the hook leaves without reading it.
    let _ = child.stdin.take().unwrap().write_all(payload);
    child.wait_with_output().unwrap()
}

fn hook(provider: &str, state: &Path, block: &str, payload: &str) -> Output {
    let args = [
        "--provider",
        provider,
        "--state-dir",
        state.to_str().unwrap(),
    ];
    run(&args, Some((AGENT, block)), payload.as_bytes())
}

fn read(state: &Path, block: &str) -> Option<StateFile> {
    let bytes = fs::read(state.join(file_name(AGENT, block))).ok()?;
    Some(serde_json::from_slice(&bytes).unwrap())
}

fn state_of(state: &Path, block: &str) -> Option<HookState> {
    HookState::parse(&read(state, block)?.state)
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn outside_a_managed_pane_it_does_nothing() {
    let state = folder("outside").join("state");
    let args = [
        "--provider",
        "claude",
        "--state-dir",
        state.to_str().unwrap(),
    ];
    let stop = br#"{"hook_event_name":"Stop"}"#;
    for pane in [
        None,
        Some(("", BLOCK)),
        Some(("cb_nope", BLOCK)),
        Some((AGENT, "")),
        Some((AGENT, "block:../../x")),
    ] {
        let output = run(&args, pane, stop);
        assert!(output.status.success());
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
        assert!(!state.exists(), "{pane:?}");
    }
    let no_provider = run(&args[2..], Some((AGENT, BLOCK)), stop);
    assert!(no_provider.status.success() && !state.exists());
}

#[test]
fn a_sibling_pane_does_not_write_over_the_agents_own() {
    let state = folder("sibling").join("a/state");
    let sibling = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0002";
    let asks = r#"{"hook_event_name":"PermissionRequest","message":"Approve git push?"}"#;
    let output = hook("claude", &state, BLOCK, asks);
    assert!(output.status.success() && output.stdout.is_empty());
    hook("claude", &state, sibling, r#"{"hook_event_name":"Stop"}"#);

    let own = read(&state, BLOCK).unwrap();
    assert_eq!(HookState::parse(&own.state), Some(HookState::Waiting));
    assert_eq!(own.message.as_deref(), Some("Approve git push?"));
    assert_eq!(state_of(&state, sibling), Some(HookState::Completed));

    assert_eq!(mode(&state), 0o700);
    assert_eq!(mode(state.parent().unwrap()), 0o700);
    assert_eq!(mode(&state.join(file_name(AGENT, BLOCK))), 0o600);
    assert_eq!(
        fs::read_dir(&state).unwrap().count(),
        2,
        "no temporary file is left"
    );
}

#[test]
fn antigravity_always_gets_an_empty_answer() {
    let state = folder("agy").join("state");
    let later = r#"{"hookEventName":"PreInvocation","invocationNum":2}"#;
    assert_eq!(hook("agy", &state, BLOCK, later).stdout, b"{}\n");
    assert_eq!(state_of(&state, BLOCK), None);

    let first = r#"{"hookEventName":"PreInvocation","invocationNum":0}"#;
    assert_eq!(hook("agy", &state, BLOCK, first).stdout, b"{}\n");
    assert_eq!(state_of(&state, BLOCK), Some(HookState::Running));

    let stop = r#"{"hookEventName":"Stop"}"#;
    assert_eq!(hook("agy", &state, BLOCK, stop).stdout, b"{}\n");
    assert_eq!(state_of(&state, BLOCK), Some(HookState::Completed));

    assert_eq!(run(&["--provider=agy"], None, b"").stdout, b"{}\n");
}

#[test]
fn it_never_writes_through_a_link() {
    let root = folder("links");
    let real = root.join("real");
    fs::create_dir(&real).unwrap();
    symlink(&real, root.join("linked")).unwrap();
    let stop = r#"{"hook_event_name":"Stop"}"#;
    for linked in ["linked", "linked/", "linked//"] {
        assert!(
            hook("claude", &root.join(linked), BLOCK, stop)
                .status
                .success()
        );
        assert_eq!(fs::read_dir(&real).unwrap().count(), 0, "{linked}");
    }

    let target = root.join("target.json");
    fs::write(&target, "mine").unwrap();
    symlink(&target, real.join(file_name(AGENT, BLOCK))).unwrap();
    assert!(hook("claude", &real, BLOCK, stop).status.success());
    assert_eq!(fs::read(&target).unwrap(), b"mine");
    assert_eq!(fs::read_dir(&real).unwrap().count(), 1);
}

/// `hook-outputs/` is what the Swift hook wrote for `hook-inputs/`; `compare-hooks.sh` records it.
#[test]
fn it_writes_the_same_bytes_as_the_swift_hook() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/clawban-integrations/fixtures/rex");
    let state = folder("swift");
    let (mut written, mut silent) = (0, 0);
    for input in fs::read_dir(fixtures.join("hook-inputs")).unwrap() {
        let input = input.unwrap().path();
        let name = input.file_name().unwrap().to_str().unwrap();
        let provider = name.split('-').next().unwrap();
        let out = state.join(name);
        hook(provider, &out, BLOCK, &fs::read_to_string(&input).unwrap());
        let ours = fs::read(out.join(file_name(AGENT, BLOCK))).ok();
        let swift = fs::read(fixtures.join("hook-outputs").join(name)).ok();
        assert_eq!(ours.is_some(), swift.is_some(), "{name}");
        let (Some(ours), Some(swift)) = (ours, swift) else {
            silent += 1;
            continue;
        };
        written += 1;
        // The stamps are last, and blank in the fixtures.
        let before_stamps = |bytes: Vec<u8>| {
            let text = String::from_utf8(bytes).unwrap();
            let at = text.find("\"updated_at\":").unwrap();
            text[..at].to_owned()
        };
        assert_eq!(before_stamps(ours), before_stamps(swift), "{name}");
    }
    assert!(written >= 10 && silent >= 4, "{written} {silent}");
}
