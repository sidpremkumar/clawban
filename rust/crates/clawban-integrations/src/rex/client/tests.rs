use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::process::FakeRunner;

const SESSION: &str = "session:01a2726e-b61e-7e66-9b31-597c4e9d9d77";
const WINDOW: &str = "window:01a2726e-b62f-72e9-a4b5-76d02c01e3ab";
const BLOCK: &str = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0b42";

/// A client whose `rex` answers with `answer`.
fn client(
    answer: impl Fn(&[String]) -> Output + Send + Sync + 'static,
) -> (RexClient, Arc<FakeRunner>, Arc<AtomicBool>) {
    let runner = Arc::new(FakeRunner::new(move |call| Ok(answer(&call.args_text()))));
    let shown = Arc::new(AtomicBool::new(false));
    let show = Arc::clone(&shown);
    let client = RexClient::new(runner.clone(), "/Users/alice/", move || {
        show.store(true, Ordering::Relaxed);
    });
    (client, runner, shown)
}

fn ids() -> (RexSessionId, RexBlockId) {
    (SESSION.into(), BLOCK.into())
}

fn has(args: &[String], word: &str) -> bool {
    args.iter().any(|arg| arg == word)
}

fn send(
    client: &RexClient,
    cli: RexCli,
    message: &str,
    state: Option<Option<HookState>>,
) -> Result<(), RexError> {
    let (session, block) = ids();
    client.send(
        &session,
        &block,
        cli,
        message,
        state.is_some(),
        state.flatten(),
    )
}

#[test]
fn a_new_window_has_a_full_path_and_no_shell() {
    let answer =
        format!(r#"{{"session_id":"{SESSION}","window_id":"{WINDOW}","block_id":"{BLOCK}"}}"#);
    let (client, runner, _) = client(move |_| Output::ok(answer.clone()));
    let command = strings(&["/opt/homebrew/bin/claude", "--", "Ship it"]);
    let agent = "cb_0123456789abcdef0123456789abcdef";
    let env = [("CLAWBAN_AGENT_ID", agent.to_owned())];
    let window = NewWindow {
        label: "ENG-42",
        folder: "/Users/alice/repo",
        command: &command,
        env: &env,
    };
    let (session, block) = ids();
    let created = client.new_window(&session, &window).unwrap();
    assert_eq!((&created.session, &created.block), (&session, &block));
    client.new_session("clawban-a", &window).unwrap();

    let path = "PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin:\
                /Users/alice/.local/bin:/Users/alice/.cargo/bin:/Users/alice/.bun/bin";
    let id = format!("CLAWBAN_AGENT_ID={agent}");
    let end = ["--env", &id, "--env", path, "--json", "--"];
    let end = [&end[..], &["/opt/homebrew/bin/claude", "--", "Ship it"]].concat();
    let start = [
        "--autostart=true",
        "window",
        "new",
        "ENG-42",
        "-s",
        SESSION,
        "-c",
    ];
    let start = [
        &start[..],
        &["/Users/alice/repo", "--shell=none", "--focus=false"],
    ]
    .concat();
    let calls = runner.calls();
    assert_eq!(calls[0].args_text(), [&start[..], &end].concat());
    let start = [
        "--autostart=true",
        "new",
        "clawban-a",
        "--window",
        "ENG-42",
        "--cwd",
    ];
    let start = [&start[..], &["/Users/alice/repo", "--shell=none"]].concat();
    assert_eq!(calls[1].args_text(), [&start[..], &end].concat());

    let broken = [("CLAWBAN_ROLE", "a\nb".to_owned())];
    let refused = client.new_window(
        &session,
        &NewWindow {
            env: &broken,
            ..window.clone()
        },
    );
    assert_eq!(refused, Err(RexError::BadVariable("CLAWBAN_ROLE".into())));
    let secret = [("ANTHROPIC_API_KEY", "x".to_owned())];
    let refused = client.new_window(
        &session,
        &NewWindow {
            env: &secret,
            ..window.clone()
        },
    );
    assert_eq!(
        refused,
        Err(RexError::BadVariable("ANTHROPIC_API_KEY".into()))
    );
    let refused = client.new_window(
        &session,
        &NewWindow {
            label: "--keep-open",
            ..window
        },
    );
    assert!(refused.is_err());
    assert_eq!(
        runner.calls().len(),
        2,
        "nothing was run for the refused ones"
    );
}

#[test]
fn focus_names_the_block_by_position_and_says_when_remote_control_is_off() {
    let (client, runner, shown) = client(|args| {
        if has(args, "client") {
            Output::ok(
                r#"{"clients":[{"client_id":"client:01a276ce-004a-786a-9b90-dbe9a374297f",
                   "info":{"kind":"app"},"connection_state":"connected","session_ids":[]}]}"#,
            )
        } else if has(args, "session.select") {
            Output::failed(1, "remote control disabled")
        } else {
            Output::ok("")
        }
    });
    let (session, block) = ids();
    assert_eq!(
        client.focus(&session, &block).as_deref(),
        Some(REMOTE_CONTROL_WARNING)
    );
    assert!(shown.load(Ordering::Relaxed));
    let focus = runner.calls().last().unwrap().args_text();
    assert_eq!(
        focus,
        ["--autostart=false", "block", "focus", "-s", SESSION, BLOCK]
    );
}

#[test]
fn a_message_goes_in_clean_on_stdin() {
    let (client, runner, _) = client(|args| match has(args, "process") {
        true => Output::ok(
            r#"{"last_exit":null,"foreground":{"pid":123,"name":"claude","argv0":"claude"}}"#,
        ),
        false => Output::ok(""),
    });
    let dirty = "hello\u{1B}[31m\u{7F}\u{3}\u{9B}\u{2028}\u{202E}\tworld\nline2";
    send(
        &client,
        RexCli::Claude,
        dirty,
        Some(Some(HookState::Running)),
    )
    .unwrap();
    let call = runner.calls().pop().unwrap();
    assert_eq!(
        call.args_text(),
        [
            "--autostart=false",
            "send",
            "--submit",
            "-s",
            SESSION,
            "-b",
            BLOCK
        ]
    );
    assert_eq!(call.stdin.unwrap(), b"hello[31m\tworld\nline2\n");
    assert_eq!(
        send(&client, RexCli::Claude, "\u{1B}\n", None),
        Err(RexError::EmptyMessage)
    );
}

#[test]
fn a_shell_or_a_waiting_agent_gets_no_message() {
    let (client, runner, _) = client(|_| {
        Output::ok(r#"{"last_exit":null,"foreground":{"pid":123,"name":"zsh","argv0":"-zsh"}}"#)
    });
    let typed = send(&client, RexCli::Claude, "run tests", None);
    assert!(matches!(typed, Err(RexError::WrongProgram(_))), "{typed:?}");
    for (cli, state) in [
        (RexCli::Claude, Some(HookState::Waiting)),
        (RexCli::Claude, Some(HookState::Failed)),
        (RexCli::Claude, None),
        (RexCli::Agy, Some(HookState::Running)),
    ] {
        let sent = send(&client, cli, "update", Some(state));
        assert!(matches!(sent, Err(RexError::NotReady(_))), "{sent:?}");
    }
    assert_eq!(
        runner.calls().len(),
        1,
        "an automated send stops before rex runs"
    );
}

#[test]
fn programs_are_told_apart() {
    let program = |name: &str, path: &str| Program {
        name: Some(name.to_owned()),
        path: Some(path.to_owned()),
        ..Program::default()
    };
    assert!(program("Claude", "/x").is(RexCli::Claude));
    assert!(program("codex-aarch64", "/x").is(RexCli::Codex));
    assert!(program("node", "/opt/bin/antigravity").is(RexCli::Agy));
    assert!(program("2.1.0", "/u/.local/share/claude/versions/2.1.0").is(RexCli::Claude));
    assert!(!program("2.1.0", "/u/.local/share/claude/versions/2.1.0").is(RexCli::Codex));
    assert!(!program("claudette", "/x").is(RexCli::Claude));
    let ended = Program {
        exit_code: Some(0),
        ..program("claude", "/x")
    };
    assert!(!ended.is(RexCli::Claude));
}

#[test]
fn a_program_in_front_counts_and_not_what_the_pane_was_opened_with() {
    let child = r#""child":{"name":"2.1.0","path":"/u/.local/share/claude/versions/2.1.0"}"#;
    for (front, is_claude) in [
        ("", true),
        (r#""foreground":null,"#, true),
        (r#""foreground":{"name":"claude"},"#, true),
        (r#""foreground":{"name":"zsh","argv0":"-zsh"},"#, false),
        (
            r#""foreground":{"name":"vim","path":"/usr/bin/vim"},"#,
            false,
        ),
        (r#""foreground":{"pid":7},"#, false),
    ] {
        let program = parse::program(format!("{{{front}{child}}}").as_bytes()).unwrap();
        assert_eq!(program.is(RexCli::Claude), is_claude, "{front}");
    }
}

#[test]
fn a_session_is_only_known_when_all_of_it_can_be_read() {
    let inspect = |rest: &str| {
        let answer = format!(r#"{{"session_id":"{SESSION}"{rest}}}"#);
        let (client, _, _) = client(move |_| Output::ok(answer.clone()));
        let whole = client.inspect(&ids().0);
        let readable = client.inspect_readable(&ids().0).unwrap();
        if let Ok(whole) = &whole {
            assert_eq!(*whole, readable);
        }
        (whole.is_ok(), readable.window_of(&ids().1).is_some())
    };
    let window = |rest: &str| format!(r#","windows":[{{"window_id":"{WINDOW}"{rest}}}]"#);
    let pane = format!(r#"{{"block_id":"{BLOCK}"}}"#);
    for (rest, expected) in [
        (r#","windows":[]"#.to_owned(), (true, false)),
        (window(&format!(r#","blocks":[{pane}]"#)), (true, true)),
        (
            window(&format!(r#","layers":[{{"blocks":[{pane}]}}]"#)),
            (true, true),
        ),
        (window(&format!(r#","blocks":[{pane},7]"#)), (false, true)),
        (String::new(), (false, false)),
        (r#","windows":null"#.to_owned(), (false, false)),
        (r#","windows":{}"#.to_owned(), (false, false)),
        (r#","windows":["x"]"#.to_owned(), (false, false)),
        (
            r#","windows":[{"window_id":7,"blocks":[]}]"#.to_owned(),
            (false, false),
        ),
        (window(""), (false, false)),
        (window(r#","blocks":[{"block_id":7}]"#), (false, false)),
        (window(r#","layers":[{}]"#), (false, false)),
        (window(r#","layers":7,"blocks":[]"#), (false, false)),
    ] {
        assert_eq!(inspect(&rest), expected, "{rest}");
    }
}

#[test]
fn labels_cannot_be_options() {
    assert!(is_safe_label("ENG-42 fix login"));
    for bad in ["", "--keep-open", "bad\0label", "bad\u{9B}label"] {
        assert!(!is_safe_label(bad), "{bad:?}");
    }
}

#[test]
fn every_way_a_program_ends_is_read() {
    let code = |exit: &str| {
        let json = format!(r#"{{"last_exit":{exit}}}"#);
        parse::program(json.as_bytes()).unwrap().exit_code
    };
    assert_eq!(code("null"), None);
    assert_eq!(code("7"), Some(7));
    assert_eq!(code(r#"{"code":3}"#), Some(3));
    assert_eq!(code(r#"{"signal":"KILL"}"#), Some(-1));
}

#[test]
fn a_new_pane_is_found_in_every_shape() {
    let shapes = [
        format!(r#"{{"session_id":"{SESSION}","window_id":"{WINDOW}","block_ids":["{BLOCK}"]}}"#),
        format!(
            r#"{{"session_id":"{SESSION}","initial_windows":[{{"window_id":"{WINDOW}","block_ids":["{BLOCK}"]}}]}}"#
        ),
        format!(
            r#"{{"window":{{"window_id":"{WINDOW}","layers":[{{"blocks":[]}},{{"blocks":[{{"block_id":"{BLOCK}"}}]}}]}}}}"#
        ),
        format!(
            r#"{{"windows":[{{"window_id":"{WINDOW}","blocks":[{{"block_id":"{BLOCK}"}}]}}]}}"#
        ),
    ];
    let (session, block) = ids();
    for shape in shapes {
        let created = parse::created(shape.as_bytes(), Some(&session)).unwrap();
        assert_eq!(
            (created.window.as_str(), &created.block),
            (WINDOW, &block),
            "{shape}"
        );
    }
    let bad = format!(r#"{{"session_id":"{SESSION}","window_id":"--x","block_id":"{BLOCK}"}}"#);
    assert!(parse::created(bad.as_bytes(), None).is_err());
}

#[test]
fn a_missing_rex_and_a_missing_session_are_told_apart() {
    let runner = FakeRunner::always(Err(ProcessError::NotInstalled(Tool::Rex)));
    let client = RexClient::new(Arc::new(runner), "/h", || {});
    assert_eq!(client.sessions(), Err(RexError::NotInstalled));
    assert!(RexError::Failed("Session not found".into()).is_session_missing());
    assert!(!RexError::Failed("connection refused".into()).is_session_missing());
}

/// Opens two windows in the Rex on this Mac and closes them again.
#[test]
#[ignore = "needs a running Rex"]
fn a_real_rex_opens_reads_and_closes_panes() {
    use crate::process::{ProcessRunner, SystemRunner};

    let runner = Arc::new(SystemRunner::new());
    let help = runner.run(&Invocation::new(Tool::Rex, ["--help"])).unwrap();
    assert!(help.stdout_text().contains("--autostart"));

    let client = RexClient::new(runner, "/Users/alice", || {});
    client.sessions().unwrap();
    let env = [("CLAWBAN_RUNTIME", "rex".to_owned())];
    let command = strings(&["/bin/sh", "-c", "echo CLAWBAN_LIVE_OK; sleep 20"]);
    let window = NewWindow {
        label: "w1",
        folder: "/tmp",
        command: &command,
        env: &env,
    };
    let label = format!("clawban-live-{}", crate::rex::random_hex(4));
    let first = client.new_session(&label, &window).unwrap();
    let second = client
        .new_window(
            &first.session,
            &NewWindow {
                label: "w2",
                ..window
            },
        )
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));

    let inspection = client.inspect(&first.session).unwrap();
    let program = client.program(&first.session, &first.block).unwrap();
    let text = client.capture(&first.session, &first.block).unwrap();
    for made in [&second, &first] {
        client.close(&made.session, &made.block).unwrap();
    }
    assert_eq!(inspection.windows.len(), 2);
    assert!(inspection.window_of(&second.block).is_some());
    assert_eq!(program.exit_code, None);
    assert!(text.contains("CLAWBAN_LIVE_OK"), "{text}");
}
