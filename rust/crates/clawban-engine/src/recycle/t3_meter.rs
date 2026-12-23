//! Estimates the context of a T3 thread from the text in it since it was last compacted.

use std::collections::HashMap;

use clawban_domain::ids::{ThreadId, TranscriptItemId};
use clawban_integrations::t3::db::turn_items::{TurnItem, TurnItemReader};
use clawban_integrations::t3::db::{Database, DbError};
use serde_json::{Map, Value};

use super::pressure::{ContextHealth, limit_of};

/// Where an item's text can be.
const TEXT_KEYS: [&str; 8] = [
    "text", "input", "output", "diffStr", "prompt", "result", "summary", "message",
];

/// What counts of an item.
#[derive(Clone, Copy, Debug)]
struct Counted {
    ordinal: i64,
    bytes: u64,
    /// The context started over here.
    is_reset: bool,
}

/// Follows one thread. It keeps only the size of each item, and reads an item again only when it changed.
#[derive(Clone, Debug)]
pub struct T3Meter {
    thread: ThreadId,
    reader: TurnItemReader,
    items: HashMap<TranscriptItemId, Counted>,
}

impl T3Meter {
    pub fn new(thread: ThreadId) -> Self {
        Self {
            // All of it: the last compaction can be any number of items back.
            reader: TurnItemReader::new(thread.clone(), u32::MAX),
            thread,
            items: HashMap::new(),
        }
    }

    /// The thread's context now. `model` is the one the board starts its coordinators with; without it, the thread's
    /// own. `None` for a thread nothing happened in.
    pub fn measure(
        &mut self,
        database: &Database,
        model: Option<(&str, Option<&str>)>,
    ) -> Result<Option<ContextHealth>, DbError> {
        for item in self.reader.read(database)? {
            let counted = count(&item);
            self.items.insert(item.id, counted);
        }
        if self.items.is_empty() {
            return Ok(None);
        }
        let limit = match model {
            Some((model, provider)) => limit_of(Some(model), provider),
            None => {
                let state = database.model_selection(&self.thread)?;
                let chosen = state.map(|state| state.selection.model);
                limit_of(
                    chosen.as_ref().map(|s| s.model.as_str()),
                    chosen.as_ref().map(|s| s.provider.as_str()),
                )
            }
        };
        Ok(Some(ContextHealth::estimate(self.bytes(), limit)))
    }

    fn bytes(&self) -> u64 {
        let resets = self.items.values().filter(|item| item.is_reset);
        let start = resets.map(|item| item.ordinal).max();
        let live = self.items.values().filter(|i| Some(i.ordinal) >= start);
        live.map(|item| item.bytes).sum()
    }
}

fn count(item: &TurnItem) -> Counted {
    let kind = item.kind.to_lowercase();
    let is_compaction = matches!(
        kind.as_str(),
        "compaction" | "context_reset" | "session_reset"
    );
    let payload = serde_json::from_str::<Map<String, Value>>(&item.payload).ok();
    let is_reset = is_compaction && succeeded(&item.status, payload.as_ref());
    let is_left_out = matches!(kind.as_str(), "checkpoint" | "run_interrupt_request")
        || (is_compaction && !is_reset);
    let text = payload.as_ref().map_or(0, |payload| {
        let values = TEXT_KEYS.iter().filter_map(|key| payload.get(*key));
        values.map(text_size).sum()
    });
    let bytes = match (is_left_out, text) {
        (true, _) => 0,
        // A shape we don't know: all of it.
        (false, 0) => size(item.payload.len()),
        (false, text) => text,
    };
    Counted {
        ordinal: item.ordinal,
        bytes,
        is_reset,
    }
}

/// A compaction can say that it completed and still carry an error.
fn succeeded(status: &str, payload: Option<&Map<String, Value>>) -> bool {
    let status = status.trim().to_lowercase();
    if !matches!(status.as_str(), "completed" | "succeeded" | "done") {
        return false;
    }
    let Some(payload) = payload else { return true };
    let is = |key: &str, value: bool| payload.get(key) == Some(&Value::Bool(value));
    let outcome = payload.get("outcome").and_then(Value::as_str);
    let outcome = outcome.map(str::to_lowercase);
    !(is("failed", true)
        || is("ok", false)
        || is("succeeded", false)
        || payload.contains_key("failure")
        || payload.contains_key("error")
        || matches!(outcome.as_deref(), Some("failed" | "error" | "cancelled")))
}

fn text_size(value: &Value) -> u64 {
    match value {
        Value::String(text) => size(text.len()),
        Value::Array(values) => values.iter().map(text_size).sum(),
        Value::Object(fields) => match (fields.get("text"), fields.get("content")) {
            (Some(Value::String(text)), _) => size(text.len()),
            (_, Some(content)) => text_size(content),
            _ => size(value.to_string().len()),
        },
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
    }
}

fn size(bytes: usize) -> u64 {
    u64::try_from(bytes).unwrap_or(u64::MAX)
}
