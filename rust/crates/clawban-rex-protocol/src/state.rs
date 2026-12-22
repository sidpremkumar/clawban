//! The state file the hook writes for one agent in one block, and what the app reads back from it.

use serde::{Deserialize, Serialize};

use crate::Provider;
use crate::payload::Payload;
use crate::text::first_characters;

/// The largest state file the app reads.
pub const MAX_STATE_FILE_BYTES: u64 = 256 * 1024;

const MESSAGE_CHARACTERS: usize = 400;
const TOOL_CHARACTERS: usize = 120;

/// How an agent was doing at its last event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookState {
    Running,
    /// It asked the user something.
    Waiting,
    Completed,
    Failed,
}

impl HookState {
    /// The state a file names, in any case.
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "running" => Some(Self::Running),
            "waiting" => Some(Self::Waiting),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// `<agent>.<block>.json`. Each block has a file of its own, so a pane split off an agent's never writes over it.
pub fn file_name(agent: &str, block: &str) -> String {
    let block: String = block
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() => c,
            '-' => c,
            _ => '_',
        })
        .collect();
    format!("{agent}.{block}.json")
}

/// A state file as the hook writes it. The fields are in the order of the file's keys, which is alphabetical.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Record<'a> {
    agent_id: &'a str,
    block_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    cwd: Option<&'a str>,
    event: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
    provider: Provider,
    state: HookState,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transcript_path: Option<&'a str>,
    updated_at: String,
    updated_at_epoch: Epoch,
}

impl<'a> Record<'a> {
    /// `payload` put the agent in `state`, `seconds` after 1970.
    pub fn new(
        agent: &'a str,
        block: &'a str,
        provider: Provider,
        payload: &'a Payload,
        state: HookState,
        seconds: f64,
    ) -> Self {
        let cut = |text: &'a Option<String>, most| {
            text.as_deref().map(|text| first_characters(text, most))
        };
        Self {
            agent_id: agent,
            block_id: block,
            cwd: payload.cwd.as_deref(),
            event: &payload.event,
            message: cut(&payload.message, MESSAGE_CHARACTERS),
            provider,
            state,
            tool_name: cut(&payload.tool_name, TOOL_CHARACTERS),
            transcript_path: payload.transcript_path.as_deref(),
            updated_at: iso_8601(seconds),
            updated_at_epoch: Epoch(seconds),
        }
    }

    /// The file's contents: one line, with no newline at its end.
    pub fn to_json(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(self)
    }
}

/// Written as a whole number when it is one.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Epoch(f64);

impl Serialize for Epoch {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.fract() == 0.0 && self.0.abs() < 1e15 {
            serializer.serialize_i64(self.0 as i64)
        } else {
            serializer.serialize_f64(self.0)
        }
    }
}

/// `2026-12-15T12:00:00Z`, without the fraction.
fn iso_8601(seconds: f64) -> String {
    let seconds = seconds.floor() as i64;
    let (days, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Howard Hinnant's `civil_from_days`: years start in March, so a leap day comes last.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = (month_from_march + 2) % 12 + 1;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// A state file as the app reads it. Only what the app can't do without is required.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StateFile {
    pub agent_id: String,
    pub block_id: String,
    /// See [`HookState::parse`].
    pub state: String,
    #[serde(default, deserialize_with = "lenient")]
    pub provider: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub event: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub updated_at: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub updated_at_epoch: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub transcript_path: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub message: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub tool_name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub cwd: Option<String>,
}

/// `None` for a value of another type, so an unexpected one doesn't cost the whole file.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: &str = "cb_0123456789abcdef0123456789abcdef";
    const BLOCK: &str = "block:01ab-02";

    #[test]
    fn a_record_is_sorted_compact_json() {
        let payload = Payload::parse(
            br#"{"event":"PermissionRequest","message":"a/b \u0001\u001f\n\"q\" \u2028","toolName":"Bash","cwd":"/w",
                "transcript_path":"/t"}"#,
        );
        let record = |seconds| {
            let record = Record::new(
                AGENT,
                BLOCK,
                Provider::Claude,
                &payload,
                HookState::Waiting,
                seconds,
            );
            String::from_utf8(record.to_json().unwrap()).unwrap()
        };
        assert_eq!(
            record(1_797_336_000.25),
            "{\"agent_id\":\"cb_0123456789abcdef0123456789abcdef\",\"block_id\":\"block:01ab-02\",\"cwd\":\"/w\",\
             \"event\":\"PermissionRequest\",\"message\":\"a/b \\u0001\\u001f\\n\\\"q\\\" \u{2028}\",\
             \"provider\":\"claude\",\"state\":\"waiting\",\"tool_name\":\"Bash\",\"transcript_path\":\"/t\",\
             \"updated_at\":\"2026-12-15T12:00:00Z\",\"updated_at_epoch\":1797336000.25}"
        );
        assert!(record(1_797_336_000.0).ends_with("\"updated_at_epoch\":1797336000}"));
    }

    #[test]
    fn long_text_is_cut() {
        let json = format!(
            r#"{{"event":"Stop","message":"{}","tool_name":"{}"}}"#,
            "é".repeat(500),
            "x".repeat(130)
        );
        let payload = Payload::parse(json.as_bytes());
        let record = Record::new(
            AGENT,
            BLOCK,
            Provider::Codex,
            &payload,
            HookState::Completed,
            0.5,
        );
        assert_eq!(record.message.unwrap().chars().count(), 400);
        assert_eq!(record.tool_name.unwrap().len(), 120);
    }

    #[test]
    fn what_the_hook_writes_the_app_reads() {
        let payload = Payload::parse(br#"{"event":"Stop"}"#);
        let record = Record::new(
            AGENT,
            BLOCK,
            Provider::Agy,
            &payload,
            HookState::Completed,
            1.5,
        );
        let read: StateFile = serde_json::from_slice(&record.to_json().unwrap()).unwrap();
        assert_eq!(
            (read.agent_id.as_str(), read.block_id.as_str()),
            (AGENT, BLOCK)
        );
        assert_eq!(HookState::parse(&read.state), Some(HookState::Completed));
        assert_eq!(read.updated_at_epoch, Some(1.5));
        assert_eq!(read.message, None);
        let odd = r#"{"agent_id":"a","block_id":"b","state":"Waiting","message":5,"updated_at_epoch":"x"}"#;
        let odd: StateFile = serde_json::from_str(odd).unwrap();
        assert_eq!((odd.message, odd.updated_at_epoch), (None, None));
        assert_eq!(HookState::parse(&odd.state), Some(HookState::Waiting));
    }

    #[test]
    fn times_are_utc() {
        for (seconds, text) in [
            (0.0, "1970-01-01T00:00:00Z"),
            (951_782_399.9, "2000-02-28T23:59:59Z"),
            (951_782_400.0, "2000-02-29T00:00:00Z"),
            (1_709_251_199.0, "2024-02-29T23:59:59Z"),
            (1_798_761_599.0, "2026-12-31T23:59:59Z"),
        ] {
            assert_eq!(iso_8601(seconds), text);
        }
    }

    #[test]
    fn a_file_name_keeps_sibling_blocks_apart() {
        assert_eq!(file_name("cb_1", "block:01-a"), "cb_1.block_01-a.json");
        assert_ne!(file_name("cb_1", "block:01"), file_name("cb_1", "block:02"));
    }
}
