use super::*;

fn state(provider: Provider, json: &str) -> Option<HookState> {
    Payload::parse(json.as_bytes()).state(provider)
}

#[test]
fn the_first_filled_key_wins_and_other_types_are_skipped() {
    let payload = Payload::parse(
        br#"{"message":null,"last_assistant_message":"","reason":5,"title":"t","hook_event_name":"","event":"Stop",
            "toolName":"Bash","working_directory":"/w","transcriptPath":"/t","x":[{"message":"no"}]}"#,
    );
    assert_eq!(payload.message.as_deref(), Some("t"));
    assert_eq!(payload.event, "Stop");
    assert_eq!(payload.tool_name.as_deref(), Some("Bash"));
    assert_eq!(payload.cwd.as_deref(), Some("/w"));
    assert_eq!(payload.transcript_path.as_deref(), Some("/t"));
    let twice = Payload::parse(br#"{"event":"Stop","event":"PermissionRequest"}"#);
    assert_eq!(twice.event, "Stop");
}

#[test]
fn anything_but_an_object_is_an_empty_payload() {
    let deep = format!(
        r#"{{"event":"Stop","d":{}{}}}"#,
        "[".repeat(400),
        "]".repeat(400)
    );
    assert_eq!(Payload::parse(deep.as_bytes()).event, "Stop");
    assert_eq!(
        Payload::parse(b"\xef\xbb\xbf{\"event\":\"Stop\"}").event,
        "Stop"
    );
    let bad: [&[u8]; 8] = [
        b"",
        b"[{\"event\":\"Stop\"}]",
        b"{\"event\":\"Stop\"} x",
        b"{\"event\":\"Stop\"",
        b"{\"event\":\"Stop\",\"message\":\"a\xff\"}",
        b"{\"event\":\"Stop\",\"message\":\"a\nb\"}",
        b"{\"event\":\"Stop\",\"message\":\"\\ud800\"}",
        b"{\"event\":\"Stop\",\"n\":01}",
    ];
    for bytes in bad {
        assert_eq!(Payload::parse(bytes), Payload::default(), "{bytes:?}");
    }
}

#[test]
fn each_cli_event_has_its_state() {
    use HookState::{Completed, Running, Waiting};
    use Provider::{Agy, Claude, Codex};
    for (provider, event, expected) in [
        (Claude, "UserPromptSubmit", Some(Running)),
        (Claude, "PermissionRequest", Some(Waiting)),
        (Claude, "Notification", Some(Waiting)),
        (Claude, "Stop", Some(Completed)),
        (Claude, "SubagentStop", None),
        (Claude, "stop", None),
        (Codex, "user_prompt_submit", Some(Running)),
        (Codex, "PermissionRequest", Some(Waiting)),
        (Codex, "stop", Some(Completed)),
        (Codex, "Notification", None),
        (Agy, "PreInvocation", Some(Running)),
        (Agy, "stop", Some(Completed)),
        (Agy, "UserPromptSubmit", None),
        (Claude, "", None),
    ] {
        let json = format!(r#"{{"hook_event_name":"{event}"}}"#);
        assert_eq!(state(provider, &json), expected, "{provider:?} {event}");
    }
}

#[test]
fn only_notifications_that_ask_something_wait() {
    let waits = |kind: &str| {
        let json = format!(r#"{{"event":"Notification","notificationType":"{kind}"}}"#);
        state(Provider::Claude, &json).is_some()
    };
    assert!(waits("permission_prompt") && waits("Idle_Prompt") && waits("elicitation_dialog"));
    assert!(waits(""), "as if it had no type");
    assert!(!waits("auth_success"));
}

#[test]
fn only_the_first_invocation_of_a_turn_starts_it() {
    let runs = |number: &str| {
        let json = format!(r#"{{"event":"PreInvocation","invocationNum":{number}}}"#);
        state(Provider::Agy, &json).is_some()
    };
    for first in ["0", "0.5", "-0", "false", "null", "\"1\""] {
        assert!(runs(first), "{first}");
    }
    for later in ["1", "true", "1.5", "-1", "99999999999999999999", "1e30"] {
        assert!(!runs(later), "{later}");
    }
    let second_key = r#"{"event":"PreInvocation","invocationNum":"x","invocation_num":3}"#;
    assert_eq!(state(Provider::Agy, second_key), None);
}
