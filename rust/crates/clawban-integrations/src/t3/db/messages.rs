//! What the user typed into T3 themselves. Messages from Clawban, a coordinator or another thread don't count.

use std::collections::HashMap;

use clawban_domain::ids::{ThreadId, TranscriptItemId};

use super::{Database, DbError, text};

const LATEST: &str = include_str!("sql/latest_user_message.sql");

/// A message the user typed in T3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserMessage {
    /// A new id is a new message.
    pub id: TranscriptItemId,
    pub text: String,
}

impl Database {
    /// The latest message the user typed into each of `threads` that has one.
    pub fn latest_user_messages(
        &self,
        threads: &[ThreadId],
    ) -> Result<HashMap<ThreadId, UserMessage>, DbError> {
        if threads.is_empty() {
            return Ok(HashMap::new());
        }
        self.read(|reader| {
            let mut found = HashMap::new();
            for id in threads {
                let latest = reader.first(LATEST, [id.as_str()], |row| {
                    Some(UserMessage {
                        id: TranscriptItemId::new(text(row, 0)?),
                        text: text(row, 1).unwrap_or_default(),
                    })
                })?;
                found.extend(latest.map(|message| (id.clone(), message)));
            }
            Ok(found)
        })
    }
}

/// The messages that are news: those whose id changed since the last look, which `seen` keeps. The first look at a
/// thread only records it, and a blank message is never news.
pub fn new_messages(
    latest: HashMap<ThreadId, UserMessage>,
    seen: &mut HashMap<ThreadId, TranscriptItemId>,
) -> HashMap<ThreadId, UserMessage> {
    let mut news = latest;
    news.retain(|thread, message| {
        let before = seen.insert(thread.clone(), message.id.clone());
        before.is_some_and(|id| id != message.id) && !message.text.trim().is_empty()
    });
    news
}
