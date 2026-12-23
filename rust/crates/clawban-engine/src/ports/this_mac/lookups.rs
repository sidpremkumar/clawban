use std::path::Path;
use std::sync::PoisonError;

use clawban_domain::agent_runtime::{RuntimeKind, ThreadMessage};
use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::board::workspace::T3Project;
use clawban_domain::ids::{ProjectId, RexBlockId, RexSessionId, ThreadId};
use clawban_domain::pr::labels::Label;
use clawban_integrations::git::Git;
use clawban_integrations::github::labels::{LabelError, LabelSource};
use clawban_integrations::grafana::{Datasource, GrafanaError, QueryResult};
use clawban_integrations::http::images::{self, Image};
use clawban_integrations::rex::RexError;
use clawban_integrations::rex::client::Inspection;
use clawban_integrations::rex::hooks::HookInstaller;
use clawban_integrations::rex::import::{self, Pane};
use clawban_integrations::rex::transcript::TranscriptSources;
use clawban_integrations::t3::cli::{CliError, ThreadListing};
use clawban_integrations::t3::db::DbError;
use clawban_integrations::t3::db::state::ThreadSnapshot;
use clawban_integrations::t3::db::threads::ThreadModelState;
use clawban_integrations::t3::models::{self, ModelSelection, Provider};
use clawban_integrations::t3::requests::PendingRequest;
use clawban_integrations::t3::skills::{self, Skill, SkillFolders};

use super::ThisMac;
use crate::ports::{Lookups, Outside, PictureError, T3Transcripts};
use crate::sync::LinearReader;

impl ThisMac {
    /// Whether the app may reach outside, which is the gate's to say.
    pub(super) fn is_live(&self) -> bool {
        let served = self.engine.lock().unwrap_or_else(PoisonError::into_inner);
        let services = served.upgrade().and_then(|engine| engine.services());
        services.is_some_and(|desk| desk.tools.out.is_live())
    }
}

impl Lookups for ThisMac {
    fn rex_hooks(&self, program: &Path) -> Option<HookInstaller> {
        Some(self.hooks(program))
    }

    fn t3_installed(&self) -> bool {
        let t3 = self.runtimes.registered(RuntimeKind::T3);
        t3.is_some_and(|t3| t3.is_installed())
    }

    fn t3_projects(&self) -> Result<Vec<T3Project>, DbError> {
        self.t3.database.projects()
    }

    fn t3_threads(&self, projects: &[T3Project]) -> ThreadListing {
        self.t3.cli.all_threads(projects)
    }

    fn t3_models(&self) -> Vec<Provider> {
        models::load(&self.t3.paths)
    }

    fn t3_default_model(&self, project: &ProjectId) -> Result<Option<ModelSelection>, DbError> {
        self.t3.database.project_default_model(project)
    }

    fn t3_thread_model(&self, thread: &ThreadId) -> Result<Option<ThreadModelState>, DbError> {
        self.t3.database.model_selection(thread)
    }

    fn requests(&self, thread: &ThreadId) -> Result<Vec<PendingRequest>, DbError> {
        let database = &self.t3.database;
        database.waiting_requests(thread, &self.parts.redactor)
    }

    fn skills(&self, runtime: RuntimeKind, workspace: Option<&Path>) -> Vec<Skill> {
        let home = self.parts.runner.home();
        let folders = SkillFolders {
            claude: &skills::config_dir(&self.t3.paths, None, home),
            home,
            workspace,
        };
        folders.discover(runtime)
    }

    fn rex_panes(&self) -> Result<Vec<Pane>, RexError> {
        import::panes(&self.rex_client)
    }

    fn rex_session(&self, session: &RexSessionId) -> Result<Inspection, RexError> {
        self.rex_client.inspect_readable(session)
    }

    fn linear(&self) -> Option<LinearReader> {
        Outside::linear(self)
    }

    fn labels(&self, source: &LabelSource, force: bool) -> Result<Vec<Label>, LabelError> {
        let mut lists = self.labels.lock().unwrap_or_else(PoisonError::into_inner);
        let labels = lists.get(&self.github, source, force)?;
        Ok(labels.to_vec())
    }

    fn default_branch(&self, folder: &str) -> Option<String> {
        let git = Git::new(&*self.parts.runner, folder);
        git.default_branch().ok().flatten()
    }

    fn repo_files(&self, folder: &str) -> Option<Vec<String>> {
        Git::new(&*self.parts.runner, folder).tracked_files().ok()
    }

    fn grafana_sources(&self) -> Result<Vec<Datasource>, GrafanaError> {
        self.grafana()?.datasources()
    }

    fn grafana_run(&self, query: &CanvasQuery, range: &str) -> Result<QueryResult, GrafanaError> {
        self.grafana()?.run(query, range)
    }

    fn picture(&self, address: &str) -> Result<Image, PictureError> {
        if !self.is_live() {
            return Err(PictureError::DryRun);
        }
        Ok(images::board_icon(&self.web, address)?)
    }

    fn t3_conversation(
        &self,
        thread: &ThreadId,
        limit: usize,
    ) -> Result<(ThreadSnapshot, Vec<ThreadMessage>), CliError> {
        self.t3
            .cli
            .conversation(thread, limit, &self.parts.redactor)
    }

    fn rex_text(&self, session: &RexSessionId, block: &RexBlockId) -> Result<String, RexError> {
        let text = self.rex_client.capture(session, block)?;
        Ok(self.parts.redactor.redact(&text))
    }

    fn t3_transcripts(&self) -> Option<T3Transcripts> {
        Some(T3Transcripts {
            database: self.t3.database.clone(),
            attachments: self.t3.paths.attachments(),
            redactor: self.parts.redactor.clone(),
        })
    }

    fn rex_transcripts(&self) -> Option<TranscriptSources> {
        Some(TranscriptSources {
            projects: self.parts.runner.home().join(".claude/projects"),
            client: self.rex_client.clone(),
            telemetry: self.telemetry.clone(),
            redactor: self.parts.redactor.clone(),
            clock: self.parts.clock.clone(),
        })
    }
}
