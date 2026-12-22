//! From the Swift app's `store.json` to the first schema of this port: the retired names become the current ones,
//! missions leave their boards, every date is ISO 8601, and what Swift made up while reading is written down.

use clawban_domain::ids::{InboxItemId, MissionId};
use clawban_domain::mission::proof::ProofSource;
use clawban_domain::time::Timestamp;
use serde_json::{Map, Value};

use super::Context;
use crate::report::Reason;

type Object = Map<String, Value>;

/// Seconds from 1970 to 2001, where Apple's dates start.
const APPLE_EPOCH: f64 = 978_307_200.0;

/// Every key a v1 file keeps a date under.
const DATES: &[&str] = &[
    "addedAt",
    "answeredAt",
    "approvedAt",
    "askedAt",
    "at",
    "autoResentAt",
    "checkRequestedAt",
    "checkpointAt",
    "completedAt",
    "continuedAt",
    "createdAt",
    "digestedAt",
    "discussedAt",
    "dueDate",
    "failedAt",
    "finishAckedAt",
    "firstFailedAt",
    "frozenAt",
    "lastAt",
    "lastFinishedAt",
    "lastSyncedAt",
    "lastVisitedAt",
    "mergedAt",
    "mergedNoteAt",
    "notifiedAt",
    "pausedAt",
    "presentedAt",
    "proposedAt",
    "provedAt",
    "recordedAt",
    "remoteUpdatedAt",
    "resolvedAt",
    "reviewRequestedAt",
    "retiredAt",
    "reviewedAt",
    "since",
    "startedAt",
    "updatedAt",
    "userSpokeAt",
    "verifiedAt",
    "withdrawnUnheardAt",
    "writtenAt",
];

/// The fields of a board and of a card with dates somewhere inside. The rest is left alone: an unknown field is kept
/// exactly as it was.
const BOARD_PARTS: &[&str] = &[
    "canvases",
    "captain",
    "crewMessages",
    "handoffDigest",
    "inbox",
    "linear",
    "localCanvases",
    "minion",
    "minionHandoffDigest",
    "watchedPRs",
];
const CARD_PARTS: &[&str] = &["agent", "importedFrom", "lastMove", "linear"];
const MISSION_PARTS: &[&str] = &[
    "acceptance",
    "amendments",
    "checks",
    "decisions",
    "escapes",
    "handoffDigest",
    "linear",
    "mate",
    "questions",
    "review",
    "stages",
];

/// Dates the new types can't be without, by where they are.
const BOARD_NEEDS: &[(&str, &str)] = &[
    ("", "createdAt"),
    ("captain", "startedAt"),
    ("minion", "startedAt"),
    ("inbox", "createdAt"),
    ("crewMessages", "createdAt"),
    ("canvases", "addedAt"),
    ("localCanvases", "updatedAt"),
    ("watchedPRs", "since"),
    ("handoffDigest", "writtenAt"),
    ("minionHandoffDigest", "writtenAt"),
];
const CARD_NEEDS: &[(&str, &str)] = &[
    ("", "createdAt"),
    ("", "updatedAt"),
    ("agent", "startedAt"),
    ("lastMove", "at"),
];
const MISSION_NEEDS: &[(&str, &str)] = &[
    ("", "createdAt"),
    ("", "updatedAt"),
    ("decisions", "answeredAt"),
    ("questions", "askedAt"),
    ("review", "at"),
    ("amendments", "proposedAt"),
    ("escapes", "recordedAt"),
    ("mate", "startedAt"),
    ("handoffDigest", "writtenAt"),
];

pub fn run(file: &mut Object, context: &mut Context) {
    file.remove("version");
    let mut missions = Object::new();
    for board in objects(file.get_mut("boards")) {
        board_to_v2(board, context);
        let mut list = match board.remove("missions") {
            Some(Value::Array(list)) => list,
            None | Some(Value::Null) => continue,
            Some(_) => {
                context.notes.drop("board.missions", Reason::Unreadable);
                continue;
            }
        };
        for mission in list.iter_mut().filter_map(Value::as_object_mut) {
            mission_to_v2(mission, context);
        }
        if let Some(id) = board.get("id").and_then(Value::as_str)
            && !list.is_empty()
        {
            missions.insert(id.to_owned(), Value::Array(list));
        }
    }
    for card in objects(file.get_mut("cards")) {
        rename(card, "masterHandsOff", "handsOff");
        rename_rex_roles(card);
        dates(card, CARD_PARTS);
        fill_dates(card, "card", CARD_NEEDS, context);
    }
    file.insert("missions".into(), Value::Object(missions));
}

fn board_to_v2(board: &mut Object, context: &mut Context) {
    rename(board, "master", "captain");
    rename(board, "notifyMaster", "notifyCaptain");
    rename(board, "masterInstructions", "captainInstructions");
    rename(board, "mateMessages", "crewMessages");
    for models in objects(board.get_mut("models")) {
        rename(models, "mate", "captain");
    }
    rename_rex_roles(board);
    // Swift writes an enum case with an unnamed value as {"emoji": {"_0": "🦞"}}.
    if let Some(emoji) = board.get_mut("icon").and_then(|i| i.get_mut("emoji"))
        && let Some(text) = emoji.get_mut("_0").map(Value::take)
    {
        *emoji = text;
    }
    dates(board, BOARD_PARTS);
    fill_dates(board, "board", BOARD_NEEDS, context);
    for item in objects(board.get_mut("inbox")) {
        fill(item, "id", "board.inbox.id", context, |bytes| {
            let [a, b, c, ..] = bytes;
            InboxItemId::random_from([a, b, c]).to_string()
        });
    }
    for message in objects(board.get_mut("crewMessages")) {
        fill(message, "id", "board.crewMessages.id", context, uuid);
    }
}

fn mission_to_v2(mission: &mut Object, context: &mut Context) {
    dates(mission, MISSION_PARTS);
    fill_dates(mission, "mission", MISSION_NEEDS, context);
    fill(mission, "id", "mission.id", context, uuid);
    for part in ["questions", "stages", "escapes"] {
        for item in objects(mission.get_mut(part)) {
            fill(item, "id", &format!("mission.{part}.id"), context, uuid);
        }
    }
    for stage in objects(mission.get_mut("stages")) {
        // One part of a proof that doesn't read would cost the stage all of it, without an error.
        let checks: [(&str, Reads); 5] = [
            ("proof", Value::is_string),
            ("proofSource", is_source),
            ("provedAt", is_date),
            ("proofHeadSHA", Value::is_string),
            ("proofPRURL", Value::is_string),
        ];
        for (part, reads) in checks {
            let Some(value) = stage.get(part) else {
                continue;
            };
            let null = value.is_null();
            if !reads(value) {
                stage.remove(part);
                if !null {
                    let field = format!("mission.stages.{part}");
                    context.notes.drop(field, Reason::Unreadable);
                }
            }
        }
        if !stage.contains_key("proof") {
            for part in ["provedAt", "proofSource", "proofHeadSHA", "proofPRURL"] {
                if stage.remove(part).is_some() {
                    let field = format!("mission.stages.{part}");
                    context.notes.drop(field, Reason::Incomplete);
                }
            }
        }
    }
}

/// Whether a value is what its field takes.
type Reads = fn(&Value) -> bool;

fn is_source(value: &Value) -> bool {
    value.as_str().and_then(ProofSource::parse).is_some()
}

fn is_date(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| text.parse::<Timestamp>().is_ok())
}

fn uuid(bytes: [u8; 16]) -> String {
    MissionId::random_from(bytes).to_string()
}

fn rename_rex_roles(holder: &mut Object) {
    let models = holder.get_mut("rex").and_then(|r| r.get_mut("models"));
    for models in objects(models) {
        rename(models, "mate", "captain");
    }
}

/// Moves `old` to `new`. When both are there the current name wins.
fn rename(object: &mut Object, old: &str, new: &str) {
    if let Some(value) = object.remove(old)
        && object.get(new).is_none_or(Value::is_null)
    {
        object.insert(new.to_owned(), value);
    }
}

/// The objects in `value`: itself, or its elements.
pub(super) fn objects(value: Option<&mut Value>) -> Vec<&mut Object> {
    match value {
        Some(Value::Object(one)) => vec![one],
        Some(Value::Array(many)) => many.iter_mut().filter_map(Value::as_object_mut).collect(),
        _ => Vec::new(),
    }
}

/// Writes the dates of `object`, and those anywhere in `parts`, as ISO 8601.
fn dates(object: &mut Object, parts: &[&str]) {
    own_dates(object);
    for part in parts {
        if let Some(value) = object.get_mut(*part) {
            dates_in(value);
        }
    }
}

pub(super) fn dates_in(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            own_dates(fields);
            fields.values_mut().for_each(dates_in);
        }
        Value::Array(items) => items.iter_mut().for_each(dates_in),
        _ => {}
    }
}

fn own_dates(object: &mut Object) {
    for key in DATES {
        if let Some(value) = object.get_mut(*key) {
            date(value);
        }
    }
}

/// Writes a date of Apple's as ISO 8601.
pub(super) fn date(value: &mut Value) {
    if let Some(seconds) = value.as_f64() {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "saturates far from any date"
        )]
        let millis = ((seconds + APPLE_EPOCH) * 1000.0).round() as i64;
        *value = Timestamp::from_unix_millis(millis).to_string().into();
    }
}

/// Puts the time of the import where a date the new types need is missing or isn't one.
pub(super) fn fill_dates(
    object: &mut Object,
    kind: &str,
    needs: &[(&str, &str)],
    context: &mut Context,
) {
    let now = context.now;
    for (part, key) in needs {
        let (holders, field) = if part.is_empty() {
            (vec![&mut *object], format!("{kind}.{key}"))
        } else {
            (
                objects(object.get_mut(*part)),
                format!("{kind}.{part}.{key}"),
            )
        };
        for holder in holders {
            if !holder.get(*key).is_some_and(is_date) {
                holder.insert((*key).to_owned(), now.to_string().into());
                context.notes.fill(&field);
            }
        }
    }
}

fn fill(
    object: &mut Object,
    key: &str,
    field: &str,
    context: &mut Context,
    make: impl FnOnce([u8; 16]) -> String,
) {
    if object.get(key).is_none_or(Value::is_null) {
        object.insert(key.to_owned(), make(context.seed.bytes()).into());
        context.notes.fill(field);
    }
}
