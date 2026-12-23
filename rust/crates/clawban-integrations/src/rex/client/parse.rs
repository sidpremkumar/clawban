//! What `rex` prints. Fields that are missing or of another type are left out, since they differ between versions.

use clawban_domain::ids::{RexBlockId, RexSessionId, RexWindowId};
use clawban_rex_protocol::id;
use serde_json::{Map, Value};

use super::{Block, Client, Created, Inspection, Program, RexError, Session, Window};

type Object = Map<String, Value>;

fn object(json: &[u8], otherwise: &'static str) -> Result<Object, RexError> {
    serde_json::from_slice(json).map_err(|_| RexError::BadAnswer(otherwise))
}

fn text(object: &Object, key: &str) -> Option<String> {
    Some(object.get(key)?.as_str()?.to_owned())
}

/// The objects in the list under `key`. `None` when there is no list.
fn objects<'a>(object: &'a Object, key: &str) -> Option<impl Iterator<Item = &'a Object>> {
    let list = object.get(key)?.as_array()?;
    Some(list.iter().filter_map(Value::as_object))
}

fn valid(object: &Object, key: &str, is_valid: fn(&str) -> bool) -> Option<String> {
    text(object, key).filter(|id| is_valid(id))
}

fn session(object: &Object) -> Option<Session> {
    let id = valid(object, "session_id", id::is_session)?;
    Some(Session {
        label: text(object, "label").unwrap_or_else(|| id.clone()),
        id: RexSessionId::new(id),
    })
}

pub(super) fn sessions(json: &[u8]) -> Result<Vec<Session>, RexError> {
    const MISSING: &str = "missing sessions array";
    let answer = object(json, MISSING)?;
    let sessions = objects(&answer, "sessions").ok_or(RexError::BadAnswer(MISSING))?;
    Ok(sessions.filter_map(session).collect())
}

/// What is in a session, for whoever takes a pane that isn't there for gone: an answer of which any part can't be read is an
/// error.
pub(super) fn whole_inspection(json: &[u8]) -> Result<Inspection, RexError> {
    const UNREADABLE: &str = "unreadable windows in session inspect";
    let answer = object(json, UNREADABLE)?;
    match all_are(&answer, "windows", is_whole_window) {
        true => inspection(json),
        false => Err(RexError::BadAnswer(UNREADABLE)),
    }
}

/// Whether there is a list under `key`, of nothing but objects that are `fine`.
fn all_are(object: &Object, key: &str, fine: fn(&Object) -> bool) -> bool {
    let list = object.get(key).and_then(Value::as_array);
    list.is_some_and(|list| list.iter().all(|item| item.as_object().is_some_and(fine)))
}

fn is_whole_window(window: &Object) -> bool {
    let has_blocks = |place: &Object| all_are(place, "blocks", |object| block(object).is_some());
    valid(window, "window_id", id::is_window).is_some()
        && match window.get("layers") {
            None | Some(Value::Null) => has_blocks(window),
            Some(_) => all_are(window, "layers", has_blocks),
        }
}

/// The windows and panes in a session that can be read.
pub(super) fn inspection(json: &[u8]) -> Result<Inspection, RexError> {
    const MISSING: &str = "missing session_id in session inspect";
    let answer = object(json, MISSING)?;
    let windows = objects(&answer, "windows").into_iter().flatten();
    Ok(Inspection {
        session: session(&answer).ok_or(RexError::BadAnswer(MISSING))?,
        active_window: valid(&answer, "active_window_id", id::is_window).map(RexWindowId::new),
        windows: windows.filter_map(window).collect(),
    })
}

fn window(object: &Object) -> Option<Window> {
    let id = valid(object, "window_id", id::is_window)?;
    Some(Window {
        label: text(object, "label").unwrap_or_else(|| id.clone()),
        id: RexWindowId::new(id),
        focused: valid(object, "focused_block_id", id::is_block).map(RexBlockId::new),
        blocks: blocks(object).into_iter().filter_map(block).collect(),
    })
}

/// A window's blocks, which are in layers.
fn blocks(window: &Object) -> Vec<&Object> {
    match objects(window, "layers") {
        Some(layers) => layers
            .filter_map(|layer| objects(layer, "blocks"))
            .flatten()
            .collect(),
        None => objects(window, "blocks").into_iter().flatten().collect(),
    }
}

fn block(object: &Object) -> Option<Block> {
    Some(Block {
        id: RexBlockId::new(valid(object, "block_id", id::is_block)?),
        label: text(object, "label"),
        creator: text(object, "creator_name"),
        flavor: text(object, "flavor"),
    })
}

pub(super) fn clients(json: &[u8]) -> Result<Vec<Client>, RexError> {
    const MISSING: &str = "missing clients array";
    let answer = object(json, MISSING)?;
    let clients = objects(&answer, "clients").ok_or(RexError::BadAnswer(MISSING))?;
    Ok(clients
        .filter_map(|client| {
            let info = client.get("info").and_then(Value::as_object);
            Some(Client {
                id: valid(client, "client_id", id::is_client)?,
                is_app: info.and_then(|info| text(info, "kind")).as_deref() == Some("app"),
                is_connected: text(client, "connection_state").as_deref() == Some("connected"),
            })
        })
        .collect())
}

pub(super) fn program(json: &[u8]) -> Result<Program, RexError> {
    let answer = object(json, "block call process did not return JSON object")?;
    let exit_code = match answer.get("last_exit") {
        None | Some(Value::Null) => None,
        Some(exit) => {
            let code = exit.as_i64().or_else(|| exit.get("code")?.as_i64());
            Some(code.map_or(-1, |code| {
                i32::try_from(code).unwrap_or(if code < 0 { i32::MIN } else { i32::MAX })
            }))
        }
    };
    let of = |who: &str, key: &str| text(answer.get(who)?.as_object()?, key);
    // What the pane was opened with says nothing once another program is in front of it.
    let has_foreground = answer.get("foreground").is_some_and(|at| !at.is_null());
    let child = |key: &str| of("child", key).filter(|_| !has_foreground);
    Ok(Program {
        exit_code,
        name: of("foreground", "name"),
        argv0: of("foreground", "argv0"),
        path: of("foreground", "path"),
        cwd: of("foreground", "cwd"),
        child_name: child("name"),
        child_path: child("path"),
    })
}

/// The answer to `rex new` and `rex window new`. The ids are at the top, or in the first window it lists.
pub(super) fn created(json: &[u8], session: Option<&RexSessionId>) -> Result<Created, RexError> {
    let answer = object(json, "expected JSON object from rex new/window new")?;
    let session = text(&answer, "session_id")
        .or_else(|| Some(session?.to_string()))
        .filter(|id| id::is_session(id))
        .ok_or(RexError::BadAnswer("missing valid session_id"))?;

    let mut places = vec![&answer];
    places.extend(first(&answer, "initial_windows"));
    places.extend(answer.get("window").and_then(Value::as_object));
    places.extend(first(&answer, "windows"));

    let window = places
        .iter()
        .find_map(|place| text(place, "window_id"))
        .filter(|id| id::is_window(id))
        .ok_or(RexError::BadAnswer("missing valid window_id"))?;
    let block = named_block(&answer)
        .or_else(|| {
            let mut windows = places.iter().skip(1);
            windows.find_map(|place| named_block(place).or_else(|| first_block(place)))
        })
        .or_else(|| first_block(&answer))
        .filter(|id| id::is_block(id))
        .ok_or(RexError::BadAnswer("missing valid block_id"))?;
    Ok(Created {
        session: RexSessionId::new(session),
        window: RexWindowId::new(window),
        block: RexBlockId::new(block),
    })
}

fn first<'a>(object: &'a Object, key: &str) -> Option<&'a Object> {
    objects(object, key)?.next()
}

fn named_block(object: &Object) -> Option<String> {
    text(object, "block_id")
        .or_else(|| text(object, "focused_block_id"))
        .or_else(|| {
            let ids = object.get("block_ids")?.as_array()?;
            Some(ids.first()?.as_str()?.to_owned())
        })
}

fn first_block(window: &Object) -> Option<String> {
    blocks(window)
        .into_iter()
        .find_map(|block| text(block, "block_id"))
}
