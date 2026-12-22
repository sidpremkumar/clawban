//! The JSON a coding agent CLI gives its hook on stdin, and which state it means. CLIs spell their keys both ways
//! (`tool_name`, `toolName`), and add new ones without notice.

use std::collections::HashMap;
use std::fmt;

use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::Provider;
use crate::state::HookState;

/// The most of a payload that is read. A longer one is cut there, so it is no longer JSON and counts as empty.
pub const MAX_PAYLOAD_BYTES: usize = 256 * 1024;

const EVENT: &[&str] = &["hook_event_name", "hookEventName", "event", "hook_event"];
const TRANSCRIPT: &[&str] = &["transcript_path", "transcriptPath"];
const NOTIFICATION: &[&str] = &["notification_type", "notificationType"];
const MESSAGE: &[&str] = &[
    "message",
    "last_assistant_message",
    "lastAssistantMessage",
    "reason",
    "title",
];
const TOOL: &[&str] = &["tool_name", "toolName"];
const FOLDER: &[&str] = &["cwd", "working_directory", "workingDirectory"];
const INVOCATION: &[&str] = &["invocationNum", "invocation_num"];

/// What a CLI told its hook. A field it left out, left empty or gave another type is `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Payload {
    /// The event's name, empty when it has none.
    pub event: String,
    pub transcript_path: Option<String>,
    pub notification_type: Option<String>,
    pub message: Option<String>,
    pub tool_name: Option<String>,
    pub cwd: Option<String>,
    /// How many times the agent was already called this turn (Antigravity).
    invocation: Option<f64>,
}

impl Payload {
    /// Reads a payload. Anything but a JSON object is an empty one, because a hook must never fail its agent.
    pub fn parse(bytes: &[u8]) -> Self {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let fields = std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| serde_json::from_str::<Fields>(text).ok())
            .unwrap_or_default();
        Self {
            event: fields.text(EVENT).unwrap_or_default(),
            transcript_path: fields.text(TRANSCRIPT),
            notification_type: fields.text(NOTIFICATION),
            message: fields.text(MESSAGE),
            tool_name: fields.text(TOOL),
            cwd: fields.text(FOLDER),
            invocation: fields.number(INVOCATION),
        }
    }

    /// The state this event puts the agent in. `None` for one that says nothing about it.
    pub fn state(&self, provider: Provider) -> Option<HookState> {
        match (provider, self.event.as_str()) {
            (Provider::Claude, "UserPromptSubmit")
            | (Provider::Codex, "UserPromptSubmit" | "user_prompt_submit") => {
                Some(HookState::Running)
            }
            (Provider::Claude, "PermissionRequest")
            | (Provider::Codex, "PermissionRequest" | "permission_request") => {
                Some(HookState::Waiting)
            }
            (Provider::Claude, "Notification") => {
                self.asks_the_user().then_some(HookState::Waiting)
            }
            // Antigravity calls this before every step of a turn; only the first starts one.
            (Provider::Agy, "PreInvocation" | "pre_invocation") => {
                let is_first = self.invocation.is_none_or(|n| n.trunc() == 0.0);
                is_first.then_some(HookState::Running)
            }
            (Provider::Claude, "Stop") | (Provider::Codex | Provider::Agy, "Stop" | "stop") => {
                Some(HookState::Completed)
            }
            _ => None,
        }
    }

    /// Whether a notification waits for the user, rather than only telling them something.
    fn asks_the_user(&self) -> bool {
        self.notification_type.as_deref().is_none_or(|kind| {
            ["permission_prompt", "elicitation_dialog", "idle_prompt"]
                .contains(&kind.to_lowercase().as_str())
        })
    }
}

/// The payload's own fields that could matter. The first of two with one name counts.
#[derive(Default)]
struct Fields(HashMap<String, Scalar>);

enum Scalar {
    Text(String),
    Number(f64),
    Other,
}

impl Fields {
    /// The first of these keys that has text.
    fn text(&self, keys: &[&str]) -> Option<String> {
        keys.iter().find_map(|key| match self.0.get(*key) {
            Some(Scalar::Text(text)) if !text.is_empty() => Some(text.clone()),
            _ => None,
        })
    }

    fn number(&self, keys: &[&str]) -> Option<f64> {
        keys.iter().find_map(|key| match self.0.get(*key) {
            Some(Scalar::Number(number)) => Some(*number),
            _ => None,
        })
    }
}

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = Fields;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
                let mut fields = HashMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    let value = map.next_value::<Scalar>()?;
                    fields.entry(key).or_insert(value);
                }
                Ok(Fields(fields))
            }
        }
        deserializer.deserialize_map(Object)
    }
}

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Any;
        impl<'de> Visitor<'de> for Any {
            type Value = Scalar;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a value")
            }

            fn visit_str<E>(self, text: &str) -> Result<Scalar, E> {
                Ok(Scalar::Text(text.to_owned()))
            }

            fn visit_bool<E>(self, is_true: bool) -> Result<Scalar, E> {
                Ok(Scalar::Number(f64::from(u8::from(is_true))))
            }

            fn visit_i64<E>(self, number: i64) -> Result<Scalar, E> {
                Ok(Scalar::Number(number as f64))
            }

            fn visit_u64<E>(self, number: u64) -> Result<Scalar, E> {
                Ok(Scalar::Number(number as f64))
            }

            fn visit_f64<E>(self, number: f64) -> Result<Scalar, E> {
                Ok(Scalar::Number(number))
            }

            fn visit_unit<E>(self) -> Result<Scalar, E> {
                Ok(Scalar::Other)
            }

            // Nested values are skipped, not built, so their depth doesn't matter.
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Scalar, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Scalar::Other)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Scalar, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Scalar::Other)
            }
        }
        deserializer.deserialize_any(Any)
    }
}

#[cfg(test)]
mod tests;
