//! What is in T3 Code, Rex, Linear and the user's repos, to show or to choose from.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clawban_domain::agent_runtime::{RuntimeKind, ThreadMessage};
use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::board::workspace::T3Project;
use clawban_domain::ids::{ProjectId, RexBlockId, RexSessionId, ThreadId};
use clawban_domain::pr::labels::Label;
use clawban_integrations::github::labels::{LabelError, LabelSource};
use clawban_integrations::grafana::{Datasource, GrafanaError, QueryResult};
use clawban_integrations::http::images::{Image, ImageError};
use clawban_integrations::rex::RexError;
use clawban_integrations::rex::client::Inspection;
use clawban_integrations::rex::hooks::HookInstaller;
use clawban_integrations::rex::import::Pane;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::transcript::TranscriptSources;
use clawban_integrations::t3::cli::{CliError, ThreadListing};
use clawban_integrations::t3::db::state::ThreadSnapshot;
use clawban_integrations::t3::db::threads::ThreadModelState;
use clawban_integrations::t3::db::{Database, DbError};
use clawban_integrations::t3::models::{ModelSelection, Provider};
use clawban_integrations::t3::requests::PendingRequest;
use clawban_integrations::t3::skills::Skill;

use crate::sync::LinearReader;

/// Why there is no picture.
#[derive(Debug, thiserror::Error)]
pub enum PictureError {
    #[error(
        "This is a dry run, so the picture wasn't downloaded. Start Clawban with --live to download it."
    )]
    DryRun,
    #[error(transparent)]
    Image(#[from] ImageError),
}

/// Looks things up and changes nothing. Each call may take seconds, so make it off the UI thread.
pub trait Lookups: Send + Sync {
    /// Whether T3 Code is on this Mac. Without it there are no projects either.
    fn t3_installed(&self) -> bool;
    /// Most recently changed first.
    fn t3_projects(&self) -> Result<Vec<T3Project>, DbError>;
    /// The threads of all of `projects`, last active first, and which of them couldn't be listed.
    fn t3_threads(&self, projects: &[T3Project]) -> ThreadListing;
    /// The models T3 can start threads with.
    fn t3_models(&self) -> Vec<Provider>;
    /// The model `project` starts threads with, if the user set one in T3.
    fn t3_default_model(&self, project: &ProjectId) -> Result<Option<ModelSelection>, DbError>;
    /// The model `thread` uses. `None` when the thread is gone or T3 recorded none.
    fn t3_thread_model(&self, thread: &ThreadId) -> Result<Option<ThreadModelState>, DbError>;
    /// What `thread` waits on the user for, oldest first.
    fn requests(&self, thread: &ThreadId) -> Result<Vec<PendingRequest>, DbError>;
    /// The skills and slash commands an agent of `runtime` knows in `workspace`.
    fn skills(&self, runtime: RuntimeKind, workspace: Option<&Path>) -> Vec<Skill>;

    /// Every pane in Rex.
    fn rex_panes(&self) -> Result<Vec<Pane>, RexError>;
    /// What can be read of a session, without the windows and panes that can't.
    fn rex_session(&self, session: &RexSessionId) -> Result<Inspection, RexError>;

    /// Clawban's hook `program` in the CLIs' settings, to look at. Changing them is the gate's:
    /// [`Outbound::set_rex_hook`](crate::outbound::Outbound::set_rex_hook). `None` where there are no CLIs.
    fn rex_hooks(&self, program: &Path) -> Option<HookInstaller>;

    /// The user's Linear, to read: the same as [`Desk::linear`](crate::services::Desk::linear), also where no services
    /// run. `None` while it isn't connected.
    fn linear(&self) -> Option<LinearReader>;

    /// The labels of a repo, by name. They are kept once read; `force` reads them again.
    fn labels(&self, source: &LabelSource, force: bool) -> Result<Vec<Label>, LabelError>;
    /// The branch new work in `folder` starts from. `None` when it isn't in a repo or git can't tell.
    fn default_branch(&self, folder: &str) -> Option<String>;

    /// Every file tracked in the repo `folder` is in, relative to the repo's root. `None` when it isn't in one or git can't
    /// tell.
    fn repo_files(&self, folder: &str) -> Option<Vec<String>>;

    /// The data sources of the user's Grafana, also those a canvas may not read.
    fn grafana_sources(&self) -> Result<Vec<Datasource>, GrafanaError>;
    /// Asks the user's Grafana `query` over the last `range`, such as `6h`.
    fn grafana_run(&self, query: &CanvasQuery, range: &str) -> Result<QueryResult, GrafanaError>;

    /// The picture for a board's icon at `address`, which an agent may have chosen: only a public one is asked, and only
    /// by a live app.
    fn picture(&self, address: &str) -> Result<Image, PictureError>;

    /// How `thread` in T3 is doing, and its latest `limit` messages, oldest first, without the user's secrets. A thread
    /// that is gone is [`Missing`](clawban_domain::card::agent::AgentStatus::Missing) and has none.
    fn t3_conversation(
        &self,
        thread: &ThreadId,
        limit: usize,
    ) -> Result<(ThreadSnapshot, Vec<ThreadMessage>), CliError>;
    /// The text on a Rex pane's screen and in its scrollback, without the user's secrets.
    fn rex_text(&self, session: &RexSessionId, block: &RexBlockId) -> Result<String, RexError>;

    /// What a [`TranscriptReader`](clawban_integrations::t3::transcript::TranscriptReader) of a T3 thread reads. `None`
    /// where there are no transcripts.
    fn t3_transcripts(&self) -> Option<T3Transcripts>;
    /// What the transcript of an agent in Rex is made from. Its redactor knows the user's keys. `None` where there are no
    /// transcripts.
    fn rex_transcripts(&self) -> Option<TranscriptSources>;
}

/// Where T3 Code keeps what was said.
#[derive(Clone)]
pub struct T3Transcripts {
    pub database: Arc<Database>,
    /// The folder of the pictures and files in messages.
    pub attachments: PathBuf,
    /// Knows the user's keys, to keep them out of what is shown.
    pub redactor: Arc<Redactor>,
}
