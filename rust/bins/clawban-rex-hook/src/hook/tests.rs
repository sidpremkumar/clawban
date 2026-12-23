use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use clawban_rex_protocol::state::{HookState, StateFile, file_name};
use tempfile::tempdir;

use super::run as run_hook;
use crate::args::Args;

const AGENT: &str = "cb_0123456789abcdef0123456789abcdef";
const BLOCK: &str = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0001";

/// What the hook answers.
fn run(args: &[&str], pane: Option<(&str, &str)>, payload: &[u8]) -> Vec<u8> {
    let args = Args::parse(args.iter().map(Into::into), None);
    let pane = pane.map(|(agent, block)| (agent.into(), block.into()));
    let mut answer = Vec::new();
    run_hook(&args, pane, payload, &mut answer, || 1_800_000_000.5);
    answer
}

fn hook(provider: &str, state: &Path, block: &str, payload: &str) -> Vec<u8> {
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
    let folder = tempdir().unwrap();
    let state = folder.path().join("state");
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
        assert!(run(&args, pane, stop).is_empty());
        assert!(!state.exists(), "{pane:?}");
    }
    assert!(run(&args[2..], Some((AGENT, BLOCK)), stop).is_empty() && !state.exists());

    // It doesn't even read the payload.
    struct Unread;
    impl std::io::Read for Unread {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("read outside a pane");
        }
    }
    let args = Args::parse(args.iter().map(Into::into), None);
    run_hook(&args, None, Unread, Vec::new(), || 0.0);
}

#[test]
fn a_sibling_pane_does_not_write_over_the_agents_own() {
    let folder = tempdir().unwrap();
    let state = folder.path().join("a/state");
    let sibling = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0002";
    let asks = r#"{"hook_event_name":"PermissionRequest","message":"Approve git push?"}"#;
    assert!(hook("claude", &state, BLOCK, asks).is_empty());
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
    let folder = tempdir().unwrap();
    let state = folder.path().join("state");
    let later = r#"{"hookEventName":"PreInvocation","invocationNum":2}"#;
    assert_eq!(hook("agy", &state, BLOCK, later), b"{}\n");
    assert_eq!(state_of(&state, BLOCK), None);

    let first = r#"{"hookEventName":"PreInvocation","invocationNum":0}"#;
    assert_eq!(hook("agy", &state, BLOCK, first), b"{}\n");
    assert_eq!(state_of(&state, BLOCK), Some(HookState::Running));

    let stop = r#"{"hookEventName":"Stop"}"#;
    assert_eq!(hook("agy", &state, BLOCK, stop), b"{}\n");
    assert_eq!(state_of(&state, BLOCK), Some(HookState::Completed));

    assert_eq!(run(&["--provider=agy"], None, b""), b"{}\n");
}

#[test]
fn it_never_writes_through_a_link() {
    let folder = tempdir().unwrap();
    let root = folder.path();
    let real = root.join("real");
    fs::create_dir(&real).unwrap();
    symlink(&real, root.join("linked")).unwrap();
    let stop = r#"{"hook_event_name":"Stop"}"#;
    for linked in ["linked", "linked/", "linked//"] {
        hook("claude", &root.join(linked), BLOCK, stop);
        assert_eq!(fs::read_dir(&real).unwrap().count(), 0, "{linked}");
    }

    let target = root.join("target.json");
    fs::write(&target, "mine").unwrap();
    symlink(&target, real.join(file_name(AGENT, BLOCK))).unwrap();
    hook("claude", &real, BLOCK, stop);
    assert_eq!(fs::read(&target).unwrap(), b"mine");
    assert_eq!(fs::read_dir(&real).unwrap().count(), 1);
}

/// `hook-outputs/` is what the Swift hook wrote for `hook-inputs/`; `compare-hooks.sh` records it.
#[test]
fn it_writes_the_same_bytes_as_the_swift_hook() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/clawban-integrations/fixtures/rex");
    let folder = tempdir().unwrap();
    let state = folder.path();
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

/// Every file and folder under `folder`, and what is in the files.
fn tree(folder: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        found.push((path.clone(), fs::read(&path).ok()));
        if path.is_dir() {
            found.extend(tree(&path));
        }
    }
    found.sort();
    found
}

/// Runs the hook with `args` for every CLI, in the pane of an agent, by a user whose home folder is `home`.
fn run_at_home(home: &Path, args: &[&str]) {
    for (provider, answer) in [("claude", ""), ("codex", ""), ("agy", "{}\n")] {
        let args = [&["--provider", provider], args].concat();
        let args = Args::parse(args.iter().map(Into::into), Some(home));
        let pane = Some((AGENT.into(), BLOCK.into()));
        let stop = &br#"{"hook_event_name":"Stop"}"#[..];
        let mut said = Vec::new();
        run_hook(&args, pane, stop, &mut said, || 1.0);
        assert_eq!(said, answer.as_bytes(), "{provider}");
    }
}

#[test]
fn without_a_state_folder_it_writes_nothing_under_the_home_folder() {
    let folder = tempdir().unwrap();
    let home = folder.path();
    fs::create_dir_all(home.join("Library/Application Support")).unwrap();
    let before = tree(home);
    for args in [&[][..], &["--state-dir"], &["--state-dir="]] {
        run_at_home(home, args);
        assert_eq!(tree(home), before, "{args:?}");
    }
}

#[test]
fn a_relative_or_empty_state_folder_writes_nothing_where_the_agent_works() {
    let folder = tempdir().unwrap();
    let home = folder.path();
    let repo = home.join("repo");
    fs::create_dir_all(repo.join("rel/x")).unwrap();
    fs::write(repo.join("README.md"), "the user's").unwrap();
    let before = tree(home);
    // The whole test process moves there. No other test here uses a relative path.
    let was = std::env::current_dir().unwrap();
    std::env::set_current_dir(&repo).unwrap();
    for state in ["rel/x", "rel/new", "./rel/x", ".", "..", "../x", "", " "] {
        run_at_home(home, &["--state-dir", state]);
        run_at_home(home, &[&format!("--state-dir={state}")]);
        assert_eq!(tree(home), before, "{state:?}");
    }
    std::env::set_current_dir(was).unwrap();
}

#[test]
fn the_shipped_apps_state_folder_is_left_as_it_was() {
    let folder = tempdir().unwrap();
    let home = folder.path();
    let shipped = home.join("Library/Application Support/Clawban/rex-state");
    fs::create_dir_all(&shipped).unwrap();
    fs::write(shipped.join(file_name(AGENT, BLOCK)), "the shipped app's").unwrap();
    let before = tree(home);
    run_at_home(home, &[]);
    assert_eq!(tree(home), before);

    let ours = home.join("ours");
    run_at_home(home, &["--state-dir", ours.to_str().unwrap()]);
    assert_eq!(state_of(&ours, BLOCK), Some(HookState::Completed));
    fs::remove_dir_all(&ours).unwrap();
    assert_eq!(tree(home), before);
}
