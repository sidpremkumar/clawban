//! One line of `rex events --all --json`.

use serde_json::{Map, Value};

use crate::id;

/// The longest line that is read; Rex's own are far shorter.
pub const MAX_LINE_BYTES: usize = 64 * 1024;

/// Something that happened to a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RexEvent {
    /// The program in the block ended. The code is -1 when Rex didn't say.
    ChildExited {
        session: Option<String>,
        block: String,
        code: i32,
    },
    BlockClosed {
        session: Option<String>,
        block: String,
    },
}

impl RexEvent {
    /// The event a line describes. `None` for any other event, and for a line that isn't one.
    pub fn parse(line: &[u8]) -> Option<Self> {
        if line.len() > MAX_LINE_BYTES {
            return None;
        }
        let line: Map<String, Value> = serde_json::from_slice(line).ok()?;
        let kind = ["type", "event", "kind"]
            .iter()
            .find_map(|key| line.get(*key)?.as_str())?
            .to_lowercase();
        if kind == "session_event"
            && let Some(event) = nested(&line)
        {
            return event;
        }
        let data = object(&line, "data").or_else(|| object(&line, "payload"));
        let data = data.unwrap_or(&line);
        let session = text(&line, "session_id").or_else(|| text(data, "session_id"));
        let block = text(&line, "block_id").or_else(|| text(data, "block_id"));
        let code = exit_code(&[(data, "exit_code"), (data, "code"), (&line, "exit_code")]);
        Self::new(&kind, session, block, code)
    }

    fn new(kind: &str, session: Option<&str>, block: Option<&str>, code: i32) -> Option<Self> {
        let session = session.filter(|s| id::is_session(s)).map(str::to_owned);
        let block = block.filter(|b| id::is_block(b))?.to_owned();
        match kind.replace('-', "_").as_str() {
            "child_exited" | "process_exited" => Some(Self::ChildExited {
                session,
                block,
                code,
            }),
            "block_close" | "block_closed" => Some(Self::BlockClosed { session, block }),
            _ => None,
        }
    }
}

/// Rex 1.0.2 and later wrap a block's events in their session's, and a program's in their block's:
/// `{"type":"session_event","payload":{"session_id":…,"event":{"type":"block_event","payload":{"block_id":…,
/// "name":"child_exited","payload":{"exit_code":7}}}}}`. `None` when the line isn't wrapped like that.
fn nested(line: &Map<String, Value>) -> Option<Option<RexEvent>> {
    let session = object(line, "payload")?;
    let event = object(session, "event")?;
    let kind = text(event, "type")?.to_lowercase();
    let payload = object(event, "payload")?;
    let is_closing = matches!(
        kind.replace('-', "_").as_str(),
        "block_close" | "block_closed"
    );
    let name = match kind.as_str() {
        _ if is_closing => kind,
        "block_event" => text(payload, "name").unwrap_or_default().to_lowercase(),
        _ => return Some(None),
    };
    // A block's own event can't close it.
    if !is_closing && name.contains("close") {
        return Some(None);
    }
    let inner = object(payload, "payload");
    let code = inner.map_or_else(
        || exit_code(&[(payload, "exit_code")]),
        |inner| {
            exit_code(&[
                (inner, "exit_code"),
                (inner, "code"),
                (payload, "exit_code"),
            ])
        },
    );
    Some(RexEvent::new(
        &name,
        text(session, "session_id"),
        text(payload, "block_id"),
        code,
    ))
}

fn object<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Map<String, Value>> {
    map.get(key)?.as_object()
}

fn text<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    map.get(key)?.as_str()
}

/// The first of these that is a whole number, kept in range; -1 without one.
fn exit_code(places: &[(&Map<String, Value>, &str)]) -> i32 {
    let code = places.iter().find_map(|(map, key)| map.get(*key)?.as_i64());
    code.map_or(-1, |code| {
        i32::try_from(code).unwrap_or(if code < 0 { i32::MIN } else { i32::MAX })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exited(session: Option<&str>, code: i32) -> Option<RexEvent> {
        Some(RexEvent::ChildExited {
            session: session.map(str::to_owned),
            block: "block:01".into(),
            code,
        })
    }

    #[test]
    fn a_wrapped_event_is_unwrapped() {
        let exit = br#"{"type":"session_event","payload":{"session_id":"session:0a","event":{"type":"block_event",
            "payload":{"block_id":"block:01","name":"child_exited","payload":{"exit_code":7}}}}}"#;
        assert_eq!(RexEvent::parse(exit), exited(Some("session:0a"), 7));
        let close = br#"{"type":"session_event","payload":{"session_id":"session:0a","event":{"type":"block_closed",
            "payload":{"block_id":"block:01"}}}}"#;
        let closed = RexEvent::BlockClosed {
            session: Some("session:0a".into()),
            block: "block:01".into(),
        };
        assert_eq!(RexEvent::parse(close), Some(closed));
        let other = br#"{"type":"session_event","payload":{"session_id":"session:0a","event":{"type":"block_event",
            "payload":{"block_id":"block:01","name":"title_changed","payload":{}}}}}"#;
        assert_eq!(RexEvent::parse(other), None);
    }

    #[test]
    fn a_flat_event_is_read_as_well() {
        let parse = |json: &str| RexEvent::parse(json.as_bytes());
        assert_eq!(
            parse(r#"{"event":"child-exited","block_id":"block:01","exit_code":0}"#),
            exited(None, 0)
        );
        assert_eq!(
            parse(r#"{"kind":"PROCESS_EXITED","data":{"block_id":"block:01","code":99999999999}}"#),
            exited(None, i32::MAX)
        );
        assert_eq!(
            parse(r#"{"type":"child_exited","session_id":"nope","block_id":"block:01"}"#),
            exited(None, -1)
        );
        for not_one in [
            "",
            "[]",
            r#"{"type":"child_exited","block_id":"../x"}"#,
            r#"{"type":"hello","block_id":"block:01"}"#,
        ] {
            assert_eq!(parse(not_one), None, "{not_one}");
        }
    }

    #[test]
    fn an_oversized_line_is_dropped() {
        let pad = "x".repeat(MAX_LINE_BYTES);
        let line = format!(r#"{{"type":"child_exited","block_id":"block:01","pad":"{pad}"}}"#);
        assert_eq!(RexEvent::parse(line.as_bytes()), None);
    }
}
