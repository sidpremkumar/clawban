//! From a request's bytes to a tool with typed arguments, and back to the text the agent reads. JSON whose shape isn't
//! known stays in this file and in [`crate::fencing`].

use std::sync::OnceLock;

use clawban_domain::chat::fence::Fence;
use clawban_engine::engine::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::auth::{self, Bearer, PaneKeys};
use crate::authz::{Caller, Context, Guard};
use crate::fencing;
use crate::profile::Kind;
use crate::server::http::{Response, Status};
use crate::tools::{self, Ask, ToolError};
use crate::wiring::{Secrets, Wiring};

/// What `GET /tools` answers.
pub fn definitions() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| {
        let schemas: Vec<&str> = tools::ALL.iter().map(|t| t.schema.trim_end()).collect();
        format!("{{\"tools\":[{}]}}", schemas.join(","))
    })
}

/// The request's body isn't a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Body must be JSON {{name, arguments, context}}.")]
pub struct NotACall;

/// A tool, what it is asked and who asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    name: String,
    arguments: Map<String, Value>,
    context: Context,
    bearer: Bearer,
}

/// Captains were called masters once. Threads from then still use the old names, which end here.
mod old_names {
    pub(super) const TOOLS: &[(&str, &str)] = &[
        ("clawban_set_master", "clawban_set_mate"),
        ("clawban_tell_master", "clawban_tell_mate"),
    ];
    pub(super) const KEYS: &[(&str, &str)] = &[
        ("make_me_master", "make_me_mate"),
        ("master_thread_id", "mate_thread_id"),
        ("start_master", "start_mate"),
    ];
    /// What `by` says about a captain.
    pub(super) const BY: &[&str] = &["master", "captain"];
}

fn with_new_names(name: String, arguments: &mut Map<String, Value>) -> String {
    for (old, new) in old_names::KEYS {
        if !arguments.contains_key(*new)
            && let Some(value) = arguments.remove(*old)
        {
            arguments.insert((*new).to_owned(), value);
        }
    }
    if let Some(Value::String(by)) = arguments.get_mut("by")
        && old_names::BY.contains(&by.as_str())
    {
        "mate".clone_into(by);
    }
    let renamed = old_names::TOOLS.iter().find(|(old, _)| *old == name);
    renamed.map_or(name, |(_, new)| (*new).to_owned())
}

impl Call {
    /// Reads the body of `POST /call`.
    pub fn parse(body: &[u8], bearer: Bearer) -> Result<Self, NotACall> {
        #[derive(Default, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        struct Where {
            t3_thread_id: String,
            rex_block_id: String,
        }
        #[derive(Deserialize)]
        struct Body {
            name: String,
            #[serde(default)]
            arguments: Value,
            #[serde(default)]
            context: Option<Where>,
        }
        let body: Body = serde_json::from_slice(body).map_err(|_| NotACall)?;
        let mut arguments = match body.arguments {
            Value::Object(arguments) => arguments,
            _ => Map::new(),
        };
        let context = body.context.unwrap_or_default();
        let given = |id: String| Some(id).filter(|id| !id.is_empty());
        Ok(Self {
            name: with_new_names(body.name, &mut arguments),
            arguments,
            context: Context {
                thread: given(context.t3_thread_id).map(|id| id.as_str().into()),
                block: given(context.rex_block_id).map(|id| id.as_str().into()),
            },
            bearer,
        })
    }
}

/// What a tool answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub text: String,
    pub is_error: bool,
}

impl From<Reply> for Response {
    fn from(reply: Reply) -> Self {
        #[derive(Serialize)]
        struct Text {
            r#type: &'static str,
            text: String,
        }
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Body {
            content: [Text; 1],
            is_error: bool,
        }
        let body = Body {
            content: [Text {
                r#type: "text",
                text: reply.text,
            }],
            is_error: reply.is_error,
        };
        match serde_json::to_vec(&body) {
            Ok(body) => Self {
                status: Status::Ok,
                body: body.into(),
            },
            Err(_) => broke(),
        }
    }
}

/// The answer when a tool panicked.
pub fn broke() -> Response {
    Response {
        status: Status::Ok,
        body: br#"{"content":[{"type":"text","text":"Something went wrong inside Clawban. Tell the user, and check the result before trying again."}],"isError":true}"#
            .as_slice()
            .into(),
    }
}

/// Finds the tool, checks the caller and runs it.
pub struct Router {
    engine: Engine,
    wiring: Wiring,
    build: Kind,
}

impl Router {
    pub const fn new(engine: Engine, wiring: Wiring, build: Kind) -> Self {
        Self {
            engine,
            wiring,
            build,
        }
    }

    pub fn panes(&self) -> &dyn PaneKeys {
        &*self.wiring.panes
    }

    pub fn secrets(&self) -> &dyn Secrets {
        &*self.wiring.secrets
    }

    fn run(&self, call: &Call, fence: &Fence) -> Result<String, ToolError> {
        let view = self.engine.view();
        let caller = Caller::of(&call.bearer, &call.context, &view);
        let guard = Guard {
            caller: &caller,
            tool: &call.name,
            audit: &*self.wiring.audit,
        };
        guard.tool(&call.bearer, &call.context)?;
        let tool = tools::ALL.iter().find(|t| t.name == call.name);
        let tool = tool.ok_or_else(|| ToolError::Unknown(call.name.clone()))?;
        let ask = Ask {
            engine: &self.engine,
            wiring: &self.wiring,
            build: self.build,
            view,
            guard,
            thread: call.context.thread.as_ref(),
            fence,
        };
        tool.run(call.arguments.clone(), &ask)
    }

    pub fn call(&self, call: &Call) -> Reply {
        let fence = auth::random().map(Fence::random_from);
        let result = match &fence {
            Ok(fence) => self.run(call, fence),
            Err(why) => Err((*why).into()),
        };
        let is_error = result.is_err();
        let text = match &fence {
            Ok(fence) => {
                let said = result.unwrap_or_else(|why| why.said(fence));
                fencing::explained(said, fence)
            }
            Err(_) => result.unwrap_or_else(|why| why.to_string()),
        };
        Reply { text, is_error }
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
