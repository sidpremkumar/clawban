//! One token as `registry.json` has it: the fields of the Swift app's `ScopedTokenStore.Record`, which refuses the whole
//! list when one is missing or of another kind.

use clawban_domain::ids::{AgentId, BoardId, CardId, RexBlockId};
use clawban_domain::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::Role;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Record {
    token_hash: String,
    role: Role,
    #[serde(rename = "boardID")]
    board: BoardId,
    #[serde(rename = "cardID", default, skip_serializing_if = "Option::is_none")]
    card: Option<CardId>,
    #[serde(rename = "agentID")]
    agent: AgentId,
    #[serde(rename = "blockID", default, skip_serializing_if = "Option::is_none")]
    block: Option<RexBlockId>,
    /// Says the same as `block`, and is only written.
    #[serde(default, skip_deserializing)]
    status: Status,
    created_at: Date,
}

#[derive(Clone, Copy, Default, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    #[default]
    Pending,
    Active,
}

/// Swift counts seconds since the start of 2001. Dev builds of this app wrote text.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
enum Date {
    Since2001(f64),
    Text(Timestamp),
}

const START_OF_2001: f64 = 978_307_200.0;

impl From<Timestamp> for Date {
    fn from(time: Timestamp) -> Self {
        #[expect(
            clippy::cast_precision_loss,
            reason = "milliseconds of any real date fit"
        )]
        let since_1970 = time.unix_millis() as f64 / 1000.0;
        Self::Since2001(since_1970 - START_OF_2001)
    }
}

impl From<Date> for Timestamp {
    fn from(date: Date) -> Self {
        match date {
            #[expect(clippy::cast_possible_truncation, reason = "the cast stays in range")]
            Date::Since2001(seconds) => {
                Self::from_unix_millis(((seconds + START_OF_2001) * 1000.0).round() as i64)
            }
            Date::Text(time) => time,
        }
    }
}

impl From<super::Record> for Record {
    fn from(record: super::Record) -> Self {
        let status = match record.block {
            Some(_) => Status::Active,
            None => Status::Pending,
        };
        Self {
            token_hash: record.token_hash,
            role: record.role,
            board: record.board,
            card: record.card,
            agent: record.agent,
            block: record.block,
            status,
            created_at: record.created_at.into(),
        }
    }
}

impl From<Record> for super::Record {
    fn from(listed: Record) -> Self {
        Self {
            token_hash: listed.token_hash,
            role: listed.role,
            board: listed.board,
            card: listed.card,
            agent: listed.agent,
            block: listed.block,
            created_at: listed.created_at.into(),
        }
    }
}
