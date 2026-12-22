//! The tools. Each has typed arguments and a typed answer, and reads and changes boards only through the engine.

mod boards;
mod lookup;
mod show;
mod window;

use std::sync::Arc;

use clawban_domain::chat::fence::Fence;
use clawban_engine::engine::Engine;
use clawban_engine::query::View;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::auth::{self, NoRandomness};
use crate::authz::{Denied, Guard};
use crate::fencing;
use crate::wiring::Wiring;
use lookup::LookupError;

/// Why a tool did nothing. The agent reads it, so it says what to do instead.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ToolError {
    #[error("Unknown tool \"{0}\". Call tools/list to see the clawban_* tools.")]
    Unknown(String),
    #[error("{tool}: {why}. See the tool's schema for what it takes.")]
    Arguments {
        tool: &'static str,
        why: serde_json::Error,
    },
    #[error("{0} is not available yet in this build of Clawban. Nothing was changed.")]
    NotYet(&'static str),
    #[error("Pass `board` or `card`.")]
    NothingToOpen,
    #[error(transparent)]
    Denied(#[from] Denied),
    #[error(transparent)]
    Lookup(#[from] LookupError),
    #[error(transparent)]
    NoRandomness(#[from] NoRandomness),
    #[error("Couldn't write the answer: {0}")]
    Answer(serde_json::Error),
}

/// One call, as a tool sees it.
pub(crate) struct Ask<'a> {
    pub engine: &'a Engine,
    pub wiring: &'a Wiring,
    /// The boards when the call came in.
    pub view: Arc<View>,
    pub guard: Guard<'a>,
}

/// What a tool says.
pub(crate) enum Answer<T> {
    /// Only words, all Clawban's own.
    Said(String),
    /// Words, and data without anybody's prose in it.
    Plain(String, T),
    /// Words, and data in which prose from outside gets fenced.
    Fenced(String, T),
}

impl<T: Serialize> Answer<T> {
    fn text(self) -> Result<String, ToolError> {
        let value = |data: T| serde_json::to_value(data).map_err(ToolError::Answer);
        Ok(match self {
            Self::Said(text) => text,
            Self::Plain(summary, data) => format!("{summary}\n\n{:#}", value(data)?),
            Self::Fenced(summary, data) => {
                let fence = Fence::random_from(auth::random()?);
                fencing::text(&summary, value(data)?, None, &fence)
            }
        })
    }
}

/// One tool.
pub(crate) trait Tool {
    /// As its schema says. A field that must be there is optional here, so its absence gets words an agent can act on.
    type Args: DeserializeOwned;
    type Output: Serialize;

    fn run(args: Self::Args, ask: &Ask<'_>) -> Result<Answer<Self::Output>, ToolError>;
}

type Run = fn(&'static str, Map<String, Value>, &Ask<'_>) -> Result<String, ToolError>;

/// A tool as the registry keeps it.
pub(crate) struct Entry {
    pub name: &'static str,
    /// Its definition, as `tools/list` gives it.
    pub schema: &'static str,
    run: Run,
}

impl Entry {
    pub(crate) fn run(&self, args: Map<String, Value>, ask: &Ask<'_>) -> Result<String, ToolError> {
        (self.run)(self.name, args, ask)
    }
}

fn run<T: Tool>(
    tool: &'static str,
    args: Map<String, Value>,
    ask: &Ask<'_>,
) -> Result<String, ToolError> {
    let args = serde_json::from_value(Value::Object(args));
    let args = args.map_err(|why| ToolError::Arguments { tool, why })?;
    T::run(args, ask)?.text()
}

fn not_yet(tool: &'static str, _: Map<String, Value>, _: &Ask<'_>) -> Result<String, ToolError> {
    Err(ToolError::NotYet(tool))
}

macro_rules! tools {
    ($($name:literal $(=> $tool:ty)?,)+) => {
        /// Every tool, in the order the Swift app lists them.
        pub(crate) const ALL: &[Entry] = &[$(Entry {
            name: concat!("clawban_", $name),
            schema: include_str!(concat!("../../schemas/", $name, ".json")),
            run: tools!(@run $($tool)?),
        }),+];
    };
    (@run $tool:ty) => { run::<$tool> };
    (@run) => { not_yet };
}

// One without a type isn't written yet.
tools! {
    "list_boards" => boards::ListBoards,
    "get_board" => boards::GetBoard,
    "list_linear_teams",
    "list_linear_projects",
    "list_t3_projects",
    "list_repos" => boards::ListRepos,
    "create_board",
    "update_board",
    "start_mate",
    "add_cards",
    "import_linear_issue",
    "import_t3_thread",
    "import_rex_session",
    "update_card",
    "start_agent",
    "board_status",
    "show_board",
    "set_mate",
    "open" => window::Open,
    "create_due_today_board",
    "notify_user",
    "tell_mate",
    "inbox",
    "inbox_resolve",
    "tell_minion",
    "post_to_board",
    "ask_board_mate",
    "tell_mission_mate",
    "watch_pr",
    "start_mission",
    "mission_ask",
    "update_mission",
    "submit_plan",
    "stage_proof",
    "review_plan",
    "check_result",
    "delete_board",
    "set_board_icon",
    "set_pr_labels",
    "canvas_publish",
    "sketch",
    "canvas_get",
    "canvas_list",
    "canvas_png",
    "canvas_delete",
    "grafana_datasources",
    "grafana_query",
    "get_canvases",
    "link_canvas",
    "unlink_canvas",
    "send_to_agent",
    "read_agent",
    "answer_agent",
    "detach_agent",
    "settle_thread",
}

#[cfg(test)]
mod tests;
