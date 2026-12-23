//! Turning JSON into the domain's types: what a type doesn't know is found, and what doesn't fit is named or, for an
//! import, cut out so the rest survives.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use serde_path_to_error::Segment;

use crate::report::{Notes, Reason};

/// A decoded value, and the keys on the object itself that its type doesn't have.
#[derive(Debug)]
pub struct Decoded<T> {
    pub value: T,
    pub unknown: Map<String, Value>,
}

/// Which part didn't decode, as the names of the fields that lead to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misfit(pub String);

/// Decodes all of `object` or nothing.
pub fn strict<T: DeserializeOwned>(object: &Value) -> Result<Decoded<T>, Misfit> {
    decode(object, |_| {}).map_err(|path| Misfit(field_name(&path)))
}

/// Decodes `object`, cutting out what doesn't fit: the field if it can be absent, else the smallest thing around it
/// that can. `None` when nothing is left. `kind` names the object in `notes`.
pub fn salvage<T: DeserializeOwned>(
    mut object: Value,
    kind: &str,
    notes: &mut Notes,
) -> Option<Decoded<T>> {
    // Reported at the end: what was cut from inside something that then had to go as well went with it.
    let mut cuts: Vec<(Vec<Part>, Reason)> = Vec::new();
    let decoded = loop {
        let mut nested = Vec::new();
        match decode(&object, |path| nested.push(path)) {
            Ok(decoded) => {
                for path in nested {
                    notes.drop(format!("{kind}.{path}"), Reason::UnknownNested);
                }
                break Some(decoded);
            }
            Err(path) => {
                let before = cuts.len();
                cuts.retain(|(earlier, _)| !earlier.starts_with(&path));
                let reason = if cuts.len() < before {
                    Reason::Incomplete
                } else {
                    Reason::Unreadable
                };
                match remove(&mut object, &path) {
                    // A null stands for an absent field, so nothing was lost.
                    Some(Value::Null) => {}
                    Some(_) => cuts.push((path, reason)),
                    // It's the object itself that lacks something.
                    None => {
                        cuts = vec![(Vec::new(), Reason::Incomplete)];
                        break None;
                    }
                }
            }
        }
    };
    for (path, reason) in cuts {
        if path.is_empty() {
            notes.drop(kind, reason);
        } else {
            notes.drop(format!("{kind}.{}", field_name(&path)), reason);
        }
    }
    decoded
}

/// One step into a JSON value.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Key(String),
    Index(usize),
}

fn decode<T: DeserializeOwned>(
    object: &Value,
    mut nested: impl FnMut(String),
) -> Result<Decoded<T>, Vec<Part>> {
    let mut unknown = Map::new();
    let mut track = serde_path_to_error::Track::new();
    let tracked = serde_path_to_error::Deserializer::new(object, &mut track);
    let decoded = serde_ignored::deserialize(tracked, |path| {
        let mut names = Vec::new();
        ignored_keys(&path, &mut names);
        match names.as_slice() {
            [key] => {
                if let Some(value) = object.get(key.as_str()).filter(|v| !v.is_null()) {
                    unknown.insert(key.clone(), value.clone());
                }
            }
            [first, .., last] => nested(format!("{first}.{last}")),
            [] => {}
        }
    });
    match decoded {
        Ok(value) => Ok(Decoded { value, unknown }),
        Err(_) => Err(parts(&track.path())),
    }
}

/// The keys on the way to an ignored field, without array indices.
fn ignored_keys(path: &serde_ignored::Path<'_>, out: &mut Vec<String>) {
    use serde_ignored::Path;
    match path {
        Path::Root => {}
        Path::Map { parent, key } => {
            ignored_keys(parent, out);
            out.push(key.clone());
        }
        Path::Seq { parent, .. }
        | Path::Some { parent }
        | Path::NewtypeStruct { parent }
        | Path::NewtypeVariant { parent } => ignored_keys(parent, out),
    }
}

fn parts(path: &serde_path_to_error::Path) -> Vec<Part> {
    path.iter()
        .filter_map(|segment| match segment {
            Segment::Seq { index } => Some(Part::Index(*index)),
            Segment::Map { key } => Some(Part::Key(key.clone())),
            Segment::Enum { .. } | Segment::Unknown => None,
        })
        .collect()
}

/// The path as field names. A key of a map the user fills (a canvas's queries) is their text, so it stays out: after
/// the first name only plain field names follow, and none after `queries`.
fn field_name(path: &[Part]) -> String {
    let mut names = Vec::new();
    for part in path {
        if let Part::Key(key) = part {
            names.push(key.as_str());
            if key == "queries" {
                break;
            }
        }
    }
    if names.is_empty() {
        "(all of it)".to_owned()
    } else {
        names.join(".")
    }
}

/// Takes the value at `path` out of `from`. When the path leads past what is there, the deepest part that is there
/// goes.
fn remove(from: &mut Value, path: &[Part]) -> Option<Value> {
    let (last, above) = path.split_last()?;
    let mut parent = &mut *from;
    for part in above {
        parent = match part {
            Part::Key(key) => parent.get_mut(key.as_str())?,
            Part::Index(index) => parent.get_mut(index)?,
        };
    }
    match (parent, last) {
        (Value::Object(fields), Part::Key(key)) => fields.remove(key),
        (Value::Array(items), Part::Index(index)) if *index < items.len() => {
            Some(items.remove(*index))
        }
        _ => None,
    }
}

/// `value` as a JSON object. Clawban's own types always are one.
pub fn to_object<T: Serialize>(value: &T) -> Result<Map<String, Value>, serde_json::Error> {
    match serde_json::to_value(value)? {
        Value::Object(fields) => Ok(fields),
        _ => Err(serde::ser::Error::custom("not an object")),
    }
}
