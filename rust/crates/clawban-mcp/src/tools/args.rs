//! Arguments that agents write in more than one way.

use clawban_domain::card::Priority;
use clawban_domain::pr::labels;
use clawban_domain::time::Timestamp;
use clawban_engine::for_mcp::Day;
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};

use super::Ask;
use super::lookup::plain;
use super::refusal::Refusal;

/// A priority by name, or by Linear's number for it.
#[derive(Clone, Debug, Deserialize)]
#[serde(
    untagged,
    expecting = "priority must be urgent, high, medium, low or none."
)]
pub(super) enum PriorityArg {
    Number(u8),
    Name(String),
}

impl PriorityArg {
    pub(super) fn read(&self) -> Result<Priority, Refusal> {
        Ok(match self {
            Self::Number(0) => Priority::None,
            Self::Number(1) => Priority::Urgent,
            Self::Number(2) => Priority::High,
            Self::Number(3) => Priority::Medium,
            Self::Number(4) => Priority::Low,
            Self::Number(other) => return Err(Refusal::Priority(other.to_string())),
            Self::Name(name) => match plain(name).as_str() {
                "urgent" => Priority::Urgent,
                "high" => Priority::High,
                "medium" | "normal" => Priority::Medium,
                "low" => Priority::Low,
                "none" | "nopriority" | "" => Priority::None,
                _ => return Err(Refusal::Priority(name.clone())),
            },
        })
    }
}

/// The noon of the day `text` names. Nothing in it means no day.
pub(super) fn due(text: &str, ask: &Ask<'_>) -> Result<Option<Timestamp>, Refusal> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let day: Day = text
        .parse()
        .map_err(|_| Refusal::DueDate(text.to_owned()))?;
    Ok(Some(day.noon(&*ask.engine.ports().zone)))
}

/// Label names: a list, or one text with commas.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged, expecting = "Labels must be an array of strings.")]
pub(super) enum Labels {
    List(Vec<String>),
    Text(String),
}

impl Labels {
    pub(super) fn names(&self) -> Vec<String> {
        match self {
            Self::List(names) => labels::normalize(names),
            Self::Text(text) => labels::normalize([text]),
        }
    }
}

/// Yes or no, which some agents write as text.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged, expecting = "expected true or false")]
pub(super) enum Flag {
    Is(bool),
    Said(String),
}

impl Flag {
    pub(super) fn read(self) -> Result<bool, Refusal> {
        match self {
            Self::Is(is) => Ok(is),
            Self::Said(text) => match text.trim().to_lowercase().as_str() {
                "true" => Ok(true),
                "false" => Ok(false),
                _ => Err(Refusal::NeitherTrueNorFalse(text)),
            },
        }
    }
}

/// Tells a `null` from an argument that isn't there.
pub(super) fn given_null<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

/// What fits, and `None` for anything else, for arguments whose slips are passed over rather than refused.
pub(super) fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either<T> {
        Fits(T),
        Not(IgnoredAny),
    }
    Ok(match Either::deserialize(deserializer)? {
        Either::Fits(value) => Some(value),
        Either::Not(_) => None,
    })
}
