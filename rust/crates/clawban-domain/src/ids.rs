//! Typed identifiers for boards, cards, missions, agents and threads.
//!
//! Making a new random id needs a source of randomness, which is I/O: the store does it and passes the bytes in
//! ([`BoardId::random_from`] and its siblings).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// The text wasn't a hyphenated UUID.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a UUID")]
pub struct InvalidId(String);

fn parse_uuid(text: &str) -> Option<[u8; 16]> {
    let raw = text.as_bytes();
    if raw.len() != 36 {
        return None;
    }
    let mut digits = Vec::with_capacity(32);
    for (i, byte) in raw.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if *byte != b'-' {
                return None;
            }
        } else {
            digits.push(char::from(*byte).to_digit(16)?);
        }
    }
    let mut out = [0; 16];
    for (slot, [high, low]) in out.iter_mut().zip(digits.as_chunks::<2>().0) {
        *slot = u8::try_from(high * 16 + low).ok()?;
    }
    Some(out)
}

fn write_uuid(bytes: &[u8; 16], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (i, byte) in bytes.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            f.write_str("-")?;
        }
        write!(f, "{byte:02X}")?;
    }
    Ok(())
}

macro_rules! uuid_id {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name([u8; 16]);

        impl $name {
            /// An id with exactly these bytes.
            pub const fn from_bytes(bytes: [u8; 16]) -> Self {
                Self(bytes)
            }

            /// A version 4 id from 16 random bytes.
            pub const fn random_from(mut bytes: [u8; 16]) -> Self {
                bytes[6] = (bytes[6] & 0x0F) | 0x40;
                bytes[8] = (bytes[8] & 0x3F) | 0x80;
                Self(bytes)
            }

            /// The id's bytes.
            pub const fn as_bytes(&self) -> &[u8; 16] {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write_uuid(&self.0, f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!(stringify!($name), "({})"), self)
            }
        }

        impl FromStr for $name {
            type Err = InvalidId;
            fn from_str(text: &str) -> Result<Self, InvalidId> {
                parse_uuid(text).map(Self).ok_or_else(|| InvalidId(text.to_owned()))
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                String::deserialize(deserializer)?.parse().map_err(de::Error::custom)
            }
        }
    )+};
}

uuid_id! {
    /// A board.
    BoardId,
    /// A card.
    CardId,
    /// A column of a board.
    ColumnId,
    /// A mission.
    MissionId,
    /// A decision a mission mate waits on.
    QuestionId,
    /// A stage of a mission's plan. Its own id, so dependencies survive a stage being moved.
    StageId,
    /// Something a mission's planning missed.
    EscapeId,
    /// A sidebar section.
    SectionId,
    /// A review buddy.
    BuddyId,
    /// A note on a board's message board.
    MessageId,
    /// A batch of events waiting to reach a coordinator.
    BatchId,
}

macro_rules! text_id {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// Wraps the id as its owner wrote it.
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            /// The id as its owner wrote it.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<&str> for $name {
            fn from(id: &str) -> Self {
                Self(id.to_owned())
            }
        }
    )+};
}

text_id! {
    /// An agent's thread: a T3 thread id, or the pane id Rex gave it.
    ThreadId,
    /// An agent running in Rex.
    AgentId,
    /// A Rex session.
    RexSessionId,
    /// A Rex window.
    RexWindowId,
    /// A Rex block (pane).
    RexBlockId,
    /// A T3 project.
    ProjectId,
    /// An inbox item: `ib-` and six hex digits.
    InboxItemId,
    /// A canvas, drawn by a coordinator or linked from Studio.
    CanvasId,
    /// An item in a chat transcript.
    TranscriptItemId,
    /// A Linear issue.
    LinearIssueId,
    /// A Linear team.
    LinearTeamId,
    /// A Linear project.
    LinearProjectId,
    /// A Linear project milestone.
    LinearMilestoneId,
    /// A Linear workflow state.
    LinearStateId,
}

impl InboxItemId {
    /// `ib-1a2b3c` from three random bytes.
    pub fn random_from(bytes: [u8; 3]) -> Self {
        let [a, b, c] = bytes;
        Self(format!("ib-{a:02x}{b:02x}{c:02x}"))
    }
}

impl CanvasId {
    /// Ten hex digits from five random bytes.
    pub fn random_from(bytes: [u8; 5]) -> Self {
        Self(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// Whether `text` can name a canvas: letters, digits and dashes, 40 characters at most.
    pub fn is_valid(text: &str) -> bool {
        !text.is_empty()
            && text.chars().count() <= 40
            && text.chars().all(|c| c.is_alphanumeric() || c == '-')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_ids_round_trip_in_either_case_and_print_uppercase() {
        let id: BoardId = "1f0a2b3c-4d5e-4f60-8a7b-9c0d1e2f3a4b".parse().unwrap();
        assert_eq!(id.to_string(), "1F0A2B3C-4D5E-4F60-8A7B-9C0D1E2F3A4B");
        assert_eq!(id.to_string().parse::<BoardId>().unwrap(), id);
        for bad in [
            "",
            "1f0a2b3c4d5e4f608a7b9c0d1e2f3a4b",
            "1f0a2b3c-4d5e-4f60-8a7b-9c0d1e2f3a4g",
        ] {
            assert!(bad.parse::<BoardId>().is_err(), "{bad}");
        }
    }

    #[test]
    fn random_ids_are_version_four() {
        assert_eq!(
            CardId::random_from([0xFF; 16]).to_string(),
            "FFFFFFFF-FFFF-4FFF-BFFF-FFFFFFFFFFFF"
        );
        assert_eq!(InboxItemId::random_from([1, 0xAB, 9]).as_str(), "ib-01ab09");
        assert!(CanvasId::is_valid(CanvasId::random_from([7; 5]).as_str()));
    }
}
