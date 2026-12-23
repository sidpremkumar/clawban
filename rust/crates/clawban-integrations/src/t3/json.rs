//! Reading T3's JSON one field at a time. A field that is missing or of another type is `None`, so one odd field never
//! loses the rest. Nothing outside `t3` sees this.

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::pr::{PrState, PullRequestRef};
use clawban_domain::time::Timestamp;
use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::Error as ValueError;
use serde_json::{Map, Value};

use crate::rex::redact::Redactor;

/// A JSON object that was read from text.
#[derive(Clone, Debug, Default)]
pub(super) struct Document(Map<String, Value>);

impl Document {
    /// The object in `text`, if that is what it holds.
    pub(super) fn parse(text: &str) -> Option<Self> {
        match serde_json::from_str(text).ok()? {
            Value::Object(map) => Some(Self(map)),
            _ => None,
        }
    }

    pub(super) fn root(&self) -> Object<'_> {
        Object(&self.0)
    }
}

/// The JSON `text` with every text in it masked. Done before anything is cut short, or half a secret could stay.
/// Unreadable JSON comes back as it is, and is read as nothing.
pub(super) fn masked(text: &str, redactor: &Redactor) -> String {
    fn mask(value: &mut Value, redactor: &Redactor) {
        match value {
            Value::String(text) => *text = redactor.redact(text),
            Value::Array(items) => items.iter_mut().for_each(|item| mask(item, redactor)),
            Value::Object(map) => map.values_mut().for_each(|value| mask(value, redactor)),
            _ => {}
        }
    }
    let Ok(mut value) = serde_json::from_str(text) else {
        return text.to_owned();
    };
    mask(&mut value, redactor);
    value.to_string()
}

/// The objects of a JSON array in `text`. `None` when it holds something else.
pub(super) fn parse_list(text: &str) -> Option<Vec<Document>> {
    let Value::Array(items) = serde_json::from_str(text).ok()? else {
        return None;
    };
    let objects = items.into_iter().filter_map(|item| match item {
        Value::Object(map) => Some(Document(map)),
        _ => None,
    });
    Some(objects.collect())
}

/// An object inside a [`Document`].
#[derive(Clone, Copy, Debug)]
pub(super) struct Object<'a>(&'a Map<String, Value>);

impl<'a> Object<'a> {
    pub(super) fn value(self, key: &str) -> Option<&'a Value> {
        self.0.get(key).filter(|value| !value.is_null())
    }

    pub(super) fn text(self, key: &str) -> Option<&'a str> {
        self.value(key)?.as_str()
    }

    /// Its text, unless that is blank.
    pub(super) fn filled(self, key: &str) -> Option<&'a str> {
        self.text(key).filter(|text| !text.trim().is_empty())
    }

    /// Its text without the space around it, unless that is blank.
    pub(super) fn trimmed(self, key: &str) -> Option<&'a str> {
        self.filled(key).map(str::trim)
    }

    pub(super) fn owned(self, key: &str) -> Option<String> {
        self.text(key).map(str::to_owned)
    }

    pub(super) fn flag(self, key: &str) -> Option<bool> {
        self.value(key)?.as_bool()
    }

    pub(super) fn count(self, key: &str) -> Option<u64> {
        self.value(key)?.as_u64()
    }

    pub(super) fn time(self, key: &str) -> Option<Timestamp> {
        self.text(key)?.parse().ok()
    }

    pub(super) fn object(self, key: &str) -> Option<Self> {
        object(self.value(key)?)
    }

    /// The objects in a list; anything else in it is left out.
    pub(super) fn objects(self, key: &str) -> impl Iterator<Item = Self> + use<'a> {
        let items = self.value(key).and_then(Value::as_array);
        items.into_iter().flatten().filter_map(object)
    }

    /// The texts in a list. `None` when it isn't a list.
    pub(super) fn texts(self, key: &str) -> Option<Vec<&'a str>> {
        let items = self.value(key)?.as_array()?;
        Some(items.iter().filter_map(Value::as_str).collect())
    }

    pub(super) fn entries(self) -> impl Iterator<Item = (&'a str, &'a Value)> {
        self.0.iter().map(|(key, value)| (key.as_str(), value))
    }
}

/// `value` as an object.
pub(super) fn object(value: &Value) -> Option<Object<'_>> {
    value.as_object().map(Object)
}

/// The status T3 calls `word`.
pub(super) fn status(word: &str) -> AgentStatus {
    let word: serde::de::value::StrDeserializer<'_, ValueError> = word.into_deserializer();
    AgentStatus::deserialize(word).unwrap_or(AgentStatus::Unknown)
}

fn pr_state(word: &str) -> Option<PrState> {
    let word = word.to_ascii_lowercase();
    [PrState::Open, PrState::Merged, PrState::Closed]
        .into_iter()
        .find(|state| state.as_str() == word)
}

/// A pull request T3 lists on a thread. `state` is where its state is written: on it, or on its `snapshot`.
pub(super) fn pull_request(pr: Object<'_>, state: Option<&str>) -> Option<PullRequestRef> {
    Some(PullRequestRef {
        number: pr.count("number")?,
        url: pr.owned("url")?,
        state: state.and_then(pr_state),
        repository: pr.owned("repository"),
    })
}

/// The first text called `key` anywhere in the JSON `text`, outermost first.
pub(super) fn find_text(text: &str, key: &str) -> Option<String> {
    let root: Value = serde_json::from_str(text).ok()?;
    let mut level = vec![&root];
    while !level.is_empty() {
        let mut found = level.iter().filter_map(|value| value.as_object()?.get(key));
        if let Some(text) = found.find_map(Value::as_str) {
            return Some(text.to_owned());
        }
        level = level.into_iter().flat_map(children).collect();
    }
    None
}

fn children(value: &Value) -> Vec<&Value> {
    match value {
        Value::Object(map) => map.values().collect(),
        Value::Array(items) => items.iter().collect(),
        _ => Vec::new(),
    }
}
