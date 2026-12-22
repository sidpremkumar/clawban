//! The tools. Each has typed arguments and a typed answer, and reads and changes boards only through the engine.

mod agents;
mod args;
mod boards;
mod canvases;
mod cards;
mod config;
mod crew;
mod due_today;
mod grafana;
mod handoff;
mod icon;
mod import;
mod inbox;
mod lookup;
mod messages;
mod missions;
mod notify;
mod outside;
mod page;
mod picture;
mod refusal;
mod show;
mod sketch;
mod status;
mod talk;
mod watch;
mod window;
mod words;

use std::sync::Arc;

use clawban_domain::chat::fence::Fence;
use clawban_domain::ids::ThreadId;
use clawban_engine::command::CommandError;
use clawban_engine::engine::Engine;
use clawban_engine::query::View;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::auth::{self, NoRandomness};
use crate::authz::{Denied, Guard};
use crate::fencing;
use crate::profile::Kind;
use crate::wiring::Wiring;
use lookup::LookupError;
use refusal::Refusal;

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
    /// The agent gets this one as data too, to tell it from a failure.
    #[error("{why}\n\n{{\n  \"error\": \"unsupported_on_rex\",\n  \"hint\": \"{hint}\"\n}}")]
    NotInRex {
        why: &'static str,
        hint: &'static str,
    },
    #[error("Pass `board` or `card`.")]
    NothingToOpen,
    #[error(transparent)]
    Denied(#[from] Denied),
    #[error(transparent)]
    Lookup(#[from] LookupError),
    #[error(transparent)]
    Refused(#[from] Refusal),
    #[error(transparent)]
    Command(#[from] CommandError),
    #[error(transparent)]
    NoRandomness(#[from] NoRandomness),
    #[error("Couldn't write the answer: {0}")]
    Answer(serde_json::Error),
}

/// One call, as a tool sees it.
pub(crate) struct Ask<'a> {
    pub engine: &'a Engine,
    pub wiring: &'a Wiring,
    pub build: Kind,
    /// The boards when the call came in.
    pub view: Arc<View>,
    pub guard: Guard<'a>,
    /// The T3 thread the call says it is from.
    pub thread: Option<&'a ThreadId>,
    /// Marks what others wrote in the answer.
    pub fence: &'a Fence,
}

impl Ask<'_> {
    /// `text`, which somebody else wrote, for a sentence of the answer or of a refusal. In the data the fields are marked
    /// by their names, see [`fencing`].
    fn quote(&self, text: &str) -> String {
        self.fence.inline(text)
    }

    /// Marks what others wrote in a message to somebody else, who mustn't know the answer's own fence.
    fn message_fence() -> Result<Fence, ToolError> {
        Ok(Fence::random_from(auth::random()?))
    }
}

/// An argument that has to be there and say something.
fn needed<'a>(text: Option<&'a str>, name: &'static str) -> Result<&'a str, Refusal> {
    lookup::given(text).ok_or(Refusal::Missing(name))
}

/// Says that nothing went out, and what would have happened.
fn dry_run(would: &str) -> String {
    format!("This is a dry run: {would}, and nothing was.")
}

/// Why something went wrong, to go into a sentence. What asks whether T3 runs does so itself.
fn reason(why: &impl ToString) -> String {
    let why = why.to_string();
    let why = why.strip_suffix(" Is T3 Code running?").unwrap_or(&why);
    why.trim_end_matches('.').to_owned()
}

/// What a tool says.
pub(crate) enum Answer<T> {
    /// Only words. What isn't Clawban's own in them is fenced already.
    Said(String),
    /// Words, and data in which prose from outside gets fenced.
    Fenced(String, T),
    /// The same for data whose prose depends on what it is: an item of the `inbox`, or a `pull` request.
    Under(&'static str, String, T),
}

impl<T: Serialize> Answer<T> {
    fn text(self, fence: &Fence) -> Result<String, ToolError> {
        let (root, summary, data) = match self {
            Self::Said(text) => return Ok(text),
            Self::Fenced(summary, data) => (None, summary, data),
            Self::Under(root, summary, data) => (Some(root), summary, data),
        };
        let data = serde_json::to_value(data).map_err(ToolError::Answer)?;
        Ok(fencing::text(&summary, data, root, fence))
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
    T::run(args, ask)?.text(ask.fence)
}

macro_rules! tools {
    ($($name:literal => $tool:ty,)+) => {
        /// Every tool, in the order the Swift app lists them.
        pub(crate) const ALL: &[Entry] = &[$(Entry {
            name: concat!("clawban_", $name),
            schema: include_str!(concat!("../../schemas/", $name, ".json")),
            run: run::<$tool>,
        }),+];
    };
}

tools! {
    "list_boards" => boards::ListBoards,
    "get_board" => boards::GetBoard,
    "list_linear_teams" => outside::ListLinearTeams,
    "list_linear_projects" => outside::ListLinearProjects,
    "list_t3_projects" => outside::ListT3Projects,
    "list_repos" => boards::ListRepos,
    "create_board" => config::CreateBoard,
    "update_board" => config::UpdateBoard,
    "start_mate" => crew::StartMate,
    "add_cards" => cards::AddCards,
    "import_linear_issue" => import::ImportLinearIssue,
    "import_t3_thread" => import::ImportT3Thread,
    "import_rex_session" => import::ImportRexSession,
    "update_card" => cards::UpdateCard,
    "start_agent" => agents::StartAgent,
    "board_status" => status::BoardStatus,
    "show_board" => page::ShowBoard,
    "set_mate" => crew::SetMate,
    "open" => window::Open,
    "create_due_today_board" => due_today::CreateDueToday,
    "notify_user" => notify::NotifyUser,
    "tell_mate" => inbox::TellMate,
    "inbox" => inbox::ReadInbox,
    "inbox_resolve" => inbox::ResolveItem,
    "tell_minion" => talk::TellMinion,
    "post_to_board" => talk::PostToBoard,
    "ask_board_mate" => talk::AskBoardMate,
    "tell_mission_mate" => talk::TellMissionMate,
    "watch_pr" => watch::WatchPr,
    "start_mission" => missions::StartMission,
    "mission_ask" => missions::AskUser,
    "update_mission" => missions::UpdateMission,
    "submit_plan" => missions::SubmitPlan,
    "stage_proof" => missions::RecordProof,
    "review_plan" => missions::ReviewPlan,
    "check_result" => missions::ReportCheck,
    "delete_board" => config::DeleteBoard,
    "set_board_icon" => icon::SetBoardIcon,
    "set_pr_labels" => config::SetPrLabels,
    "canvas_publish" => canvases::PublishCanvas,
    "sketch" => canvases::DrawSketch,
    "canvas_get" => canvases::GetCanvas,
    "canvas_list" => canvases::ListCanvases,
    "canvas_png" => picture::DrawCanvas,
    "canvas_delete" => canvases::DeleteCanvas,
    "grafana_datasources" => grafana::ListDatasources,
    "grafana_query" => grafana::RunQuery,
    "get_canvases" => canvases::LinkedCanvases,
    "link_canvas" => canvases::LinkCanvas,
    "unlink_canvas" => canvases::UnlinkCanvas,
    "send_to_agent" => messages::SendToAgent,
    "read_agent" => messages::ReadAgent,
    "answer_agent" => messages::AnswerAgent,
    "detach_agent" => agents::DetachAgent,
    "settle_thread" => agents::SettleThread,
}

#[cfg(test)]
mod tests;
