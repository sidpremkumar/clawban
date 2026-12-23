//! What a made-up user has in T3 Code, Rex, Linear and their repos.

use std::path::Path;
use std::sync::{Arc, Mutex};

use clawban_domain::agent_runtime::{RexCli, RuntimeKind, ThreadMessage};
use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::board::workspace::{T3Project, ThreadModel};
use clawban_domain::card::agent::{AgentStatus, RequestKind};
use clawban_domain::color::HexColor;
use clawban_domain::ids::{ProjectId, RexBlockId, RexSessionId, ThreadId};
use clawban_domain::pr::labels::Label;
use clawban_integrations::github::labels::{LabelError, LabelSource};
use clawban_integrations::grafana::{Datasource, GrafanaError, QueryResult};
use clawban_integrations::http::images::{Image, MAX_ICON_BYTES};
use clawban_integrations::rex::RexError;
use clawban_integrations::rex::client::{Block, Inspection, Session, Window};
use clawban_integrations::rex::hooks::HookInstaller;
use clawban_integrations::rex::import::Pane;
use clawban_integrations::rex::transcript::TranscriptSources;
use clawban_integrations::t3::cli::{CliError, ThreadListing, ThreadSummary};
use clawban_integrations::t3::command::RequestId;
use clawban_integrations::t3::db::DbError;
use clawban_integrations::t3::db::state::ThreadSnapshot;
use clawban_integrations::t3::db::threads::ThreadModelState;
use clawban_integrations::t3::models::{
    Choice, Model, ModelOption, ModelSelection, OptionKind, Provider,
};
use clawban_integrations::t3::requests::{
    Form, PendingRequest, Question, QuestionOption, Questions,
};
use clawban_integrations::t3::skills::{Skill, SkillKind, SkillSource};

use super::Bug;
use super::{SampleLinear, lock};
use crate::ports::{Lookups, PictureError, T3Transcripts};
use crate::sync::LinearReader;

/// A thread and its messages, oldest first.
pub type Conversation = (ThreadSnapshot, Vec<ThreadMessage>);

/// Answers from what is in it. [`Default`] has nothing in it.
#[derive(Clone, Debug, Default)]
pub struct FakeLookups {
    pub t3_installed: bool,
    pub projects: Vec<T3Project>,
    /// Each in the project it names.
    pub threads: Vec<ThreadSummary>,
    pub models: Vec<Provider>,
    /// What new threads in a project use.
    pub default_models: Vec<(ProjectId, ModelSelection)>,
    pub thread_models: Vec<(ThreadId, ThreadModelState)>,
    /// With the thread that waits for each.
    pub requests: Vec<(ThreadId, PendingRequest)>,
    /// Every runtime knows the same, everywhere.
    pub skills: Vec<Skill>,
    pub sessions: Vec<Inspection>,
    pub hooks: Option<HookInstaller>,
    /// `None` isn't connected.
    pub linear: Option<Arc<SampleLinear>>,
    /// Every repo has the same.
    pub labels: Vec<Label>,
    /// Of every folder.
    pub default_branch: Option<String>,
    /// Of every repo.
    pub repo_files: Option<Vec<String>>,
    /// `None` isn't set up.
    pub grafana: Option<FakeGrafana>,
    /// What is at every address.
    pub picture: Vec<u8>,
    /// As in a dry run.
    pub is_picture_refused: bool,
    /// Threads in T3 with what was said in them. Any other can't be read. More can come in while a test runs.
    pub conversations: Arc<Mutex<Vec<Conversation>>>,
    /// Happens while a thread's requests are looked up, once.
    pub meanwhile: Meanwhile,
    /// Strikes at "rex_panes".
    pub bug: Arc<Bug>,
    /// What stands in Rex panes.
    pub pane_texts: Vec<(RexBlockId, String)>,
}

/// Something that happens while a lookup takes its time, for what looks again afterwards.
#[derive(Clone, Default)]
pub struct Meanwhile(Arc<Mutex<Option<Happening>>>);

type Happening = Box<dyn FnOnce() + Send>;

impl Meanwhile {
    pub fn set(&self, happens: impl FnOnce() + Send + 'static) {
        *lock(&self.0) = Some(Box::new(happens));
    }

    fn happen(&self) {
        let happens = lock(&self.0).take();
        if let Some(happens) = happens {
            happens();
        }
    }
}

impl std::fmt::Debug for Meanwhile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Meanwhile")
    }
}

/// A Grafana that knows the answers in it.
#[derive(Clone, Debug, Default)]
pub struct FakeGrafana {
    pub sources: Vec<Datasource>,
    /// By the query's `expr` or `sql`. Any other returns no results.
    pub answers: Vec<(String, Result<QueryResult, GrafanaError>)>,
}

impl FakeLookups {
    /// Fits the demo's boards.
    pub fn sample() -> Self {
        let project = |id: &str, title: &str| T3Project {
            id: ProjectId::new(id),
            title: title.to_owned(),
            workspace_root: format!("~/code/{title}"),
        };
        let thread = |id: &str, title: &str, status| ThreadSummary {
            id: ThreadId::new(id),
            title: title.to_owned(),
            status,
            link: None,
            project: Some(ProjectId::new("demo")),
            pull_requests: vec![],
            settled: Some(false),
            created_at: None,
            updated_at: None,
            parent: None,
        };
        let model = |slug: &str, name: &str, efforts: &[&str], default: &str| Model {
            slug: slug.to_owned(),
            name: name.to_owned(),
            aliases: vec![],
            hidden: false,
            options: vec![effort(efforts, default)],
        };
        let block = |id: &str, label: &str, creator: &str| Block {
            id: id.into(),
            label: Some(label.to_owned()),
            creator: Some(creator.to_owned()),
            flavor: Some("process".to_owned()),
        };
        let picked = |model: &str| ModelSelection {
            model: ThreadModel {
                provider: "claudeAgent".to_owned(),
                model: model.to_owned(),
            },
            options: vec![],
        };
        let running = ThreadModelState {
            selection: picked("claude-opus-5-5"),
            reported: None,
        };
        let skill = |name: &str, description: &str, kind| Skill {
            name: name.to_owned(),
            description: description.to_owned(),
            kind,
            source: SkillSource::Project,
        };
        let label = |name: &str, color: &str, description: &str| Label {
            name: name.to_owned(),
            color: HexColor::parse(color),
            description: description.to_owned(),
        };
        Self {
            t3_installed: true,
            default_models: vec![("demo".into(), picked("claude-sonnet-5-5"))],
            thread_models: vec![("demo-elevation".into(), running)],
            requests: vec![("demo-icons".into(), icon_question())],
            skills: vec![
                skill("map-tiles", "Rebuild the map tiles", SkillKind::Skill),
                skill("changelog", "Write the changelog", SkillKind::Command),
            ],
            labels: vec![
                label("bug", "d73a4a", "Something is broken"),
                label("maps", "0e8a16", "Map tiles and trails"),
            ],
            default_branch: Some("main".to_owned()),
            projects: vec![project("demo", "trailhead"), project("demo-site", "site")],
            threads: vec![
                thread(
                    "demo-elevation",
                    "Draw the elevation chart",
                    AgentStatus::Running,
                ),
                thread("demo-icons", "New trail icons", AgentStatus::Idle),
            ],
            models: vec![Provider {
                id: "claudeAgent".to_owned(),
                name: "Claude".to_owned(),
                models: vec![
                    model(
                        "claude-opus-5-5",
                        "Claude Opus 5.5",
                        &["Low", "Medium", "High", "Max"],
                        "Medium",
                    ),
                    model(
                        "claude-sonnet-5-5",
                        "Claude Sonnet 5.5",
                        &["Low", "Medium", "High"],
                        "High",
                    ),
                ],
            }],
            hooks: None,
            sessions: vec![Inspection {
                session: Session {
                    id: "session:de30".into(),
                    label: "trailhead".to_owned(),
                },
                active_window: Some("window:de30".into()),
                windows: vec![Window {
                    id: "window:de30".into(),
                    label: "Map tiles".to_owned(),
                    focused: Some("block:de30".into()),
                    blocks: vec![
                        block("block:de30", "Cache map tiles", "claude"),
                        block("block:de31", "zsh", "zsh"),
                    ],
                }],
            }],
            linear: Some(Arc::new(SampleLinear::sample())),
            is_picture_refused: false,
            repo_files: None,
            grafana: None,
            conversations: Arc::default(),
            meanwhile: Meanwhile::default(),
            bug: Arc::default(),
            pane_texts: vec![],
            picture: b"\x89PNG\r\n\x1a\nsample".to_vec(),
        }
    }
}

/// How hard a model thinks, with the levels it knows.
fn effort(levels: &[&str], default: &str) -> ModelOption {
    let levels = levels.iter().map(|level| Choice {
        id: level.to_lowercase(),
        label: (*level).to_owned(),
        description: None,
        is_default: *level == default,
    });
    ModelOption {
        id: "effort".to_owned(),
        label: "Reasoning".to_owned(),
        role: None,
        kind: OptionKind::Select(levels.collect()),
        current: None,
        prompt_only: vec![],
    }
}

/// What the thread about trail icons asks the user.
fn icon_question() -> PendingRequest {
    let option = |label: &str| QuestionOption {
        label: label.to_owned(),
        detail: None,
    };
    let question = Question {
        id: "style".to_owned(),
        text: "Which style should the icons have?".to_owned(),
        options: vec![option("Outlined"), option("Filled")],
        multi_select: false,
    };
    PendingRequest {
        id: "item-icons".into(),
        kind: RequestKind::Question,
        title: question.text.clone(),
        form: Form::Questions(Questions {
            request: RequestId::new("request-icons"),
            questions: vec![question],
        }),
    }
}

/// The first value that is `key`'s.
fn of<K: PartialEq, V: Clone>(all: &[(K, V)], key: &K) -> Option<V> {
    let found = all.iter().find(|(k, _)| k == key);
    found.map(|(_, value)| value.clone())
}

impl Lookups for FakeLookups {
    fn rex_hooks(&self, _: &Path) -> Option<HookInstaller> {
        self.hooks.clone()
    }

    fn t3_installed(&self) -> bool {
        self.t3_installed
    }

    fn t3_projects(&self) -> Result<Vec<T3Project>, DbError> {
        Ok(self.projects.clone())
    }

    fn t3_threads(&self, projects: &[T3Project]) -> ThreadListing {
        let is_in = |t: &&ThreadSummary| projects.iter().any(|p| Some(&p.id) == t.project.as_ref());
        ThreadListing {
            threads: self.threads.iter().filter(is_in).cloned().collect(),
            errors: vec![],
        }
    }

    fn t3_models(&self) -> Vec<Provider> {
        self.models.clone()
    }

    fn t3_default_model(&self, project: &ProjectId) -> Result<Option<ModelSelection>, DbError> {
        Ok(of(&self.default_models, project))
    }

    fn t3_thread_model(&self, thread: &ThreadId) -> Result<Option<ThreadModelState>, DbError> {
        Ok(of(&self.thread_models, thread))
    }

    fn requests(&self, thread: &ThreadId) -> Result<Vec<PendingRequest>, DbError> {
        self.meanwhile.happen();
        let own = self.requests.iter().filter(|(of, _)| of == thread);
        Ok(own.map(|(_, request)| request.clone()).collect())
    }

    fn skills(&self, _: RuntimeKind, _: Option<&Path>) -> Vec<Skill> {
        self.skills.clone()
    }

    fn rex_panes(&self) -> Result<Vec<Pane>, RexError> {
        self.bug.strike("rex_panes");
        let panes = self.sessions.iter().flat_map(|found| {
            let windows = found.windows.iter();
            let blocks = windows.flat_map(|w| w.blocks.iter().map(move |block| (w, block)));
            blocks.map(|(window, block)| Pane {
                session: found.session.id.clone(),
                session_label: found.session.label.clone(),
                window: window.id.clone(),
                window_label: window.label.clone(),
                block: block.id.clone(),
                block_label: block.label.clone(),
                creator: block.creator.clone(),
                cli: RexCli::Claude,
                cwd: None,
            })
        });
        Ok(panes.collect())
    }

    fn rex_session(&self, session: &RexSessionId) -> Result<Inspection, RexError> {
        let mut sessions = self.sessions.iter();
        let found = sessions.find(|found| found.session.id == *session);
        found
            .cloned()
            .ok_or_else(|| RexError::Failed("no such session".to_owned()))
    }

    fn linear(&self) -> Option<LinearReader> {
        let linear = self.linear.clone()?;
        Some(LinearReader::new(linear))
    }

    /// As `gh` does, it finds no repo at a path whose `~` nobody has spelled out.
    fn labels(&self, source: &LabelSource, _: bool) -> Result<Vec<Label>, LabelError> {
        if let LabelSource::Folder(folder) = source
            && folder.starts_with("~")
        {
            return Err(LabelError::NoFolder(folder.clone()));
        }
        Ok(self.labels.clone())
    }

    fn default_branch(&self, _: &str) -> Option<String> {
        self.default_branch.clone()
    }

    fn repo_files(&self, _: &str) -> Option<Vec<String>> {
        self.repo_files.clone()
    }

    fn grafana_sources(&self) -> Result<Vec<Datasource>, GrafanaError> {
        let grafana = self.grafana.as_ref().ok_or(GrafanaError::NotSetUp)?;
        Ok(grafana.sources.clone())
    }

    fn grafana_run(&self, query: &CanvasQuery, _: &str) -> Result<QueryResult, GrafanaError> {
        let grafana = self.grafana.as_ref().ok_or(GrafanaError::NotSetUp)?;
        let asked = query.expr.as_ref().or(query.sql.as_ref());
        let found = asked.and_then(|asked| of(&grafana.answers, asked));
        found.unwrap_or(Err(GrafanaError::NoResults))
    }

    fn picture(&self, _: &str) -> Result<Image, PictureError> {
        if self.is_picture_refused {
            return Err(PictureError::DryRun);
        }
        Ok(Image::check(self.picture.clone(), MAX_ICON_BYTES)?)
    }

    fn t3_conversation(
        &self,
        thread: &ThreadId,
        limit: usize,
    ) -> Result<(ThreadSnapshot, Vec<ThreadMessage>), CliError> {
        let not_running = || CliError::NotRunning("T3 Code isn't running.".to_owned());
        let conversations = lock(&self.conversations);
        let found = conversations.iter().find(|(s, _)| s.thread == *thread);
        let (state, messages) = found.ok_or_else(not_running)?;
        let start = messages.len().saturating_sub(limit);
        Ok((state.clone(), messages[start..].to_vec()))
    }

    fn rex_text(&self, _: &RexSessionId, block: &RexBlockId) -> Result<String, RexError> {
        let gone = || RexError::NotReady("no such pane".to_owned());
        of(&self.pane_texts, block).ok_or_else(gone)
    }

    fn t3_transcripts(&self) -> Option<T3Transcripts> {
        None
    }

    fn rex_transcripts(&self) -> Option<TranscriptSources> {
        None
    }
}

#[cfg(test)]
mod tests {
    use clawban_integrations::linear::LinearError;

    use super::*;

    #[test]
    fn the_samples_fit_each_other() {
        let mac = FakeLookups::sample();
        let projects = mac.t3_projects().unwrap();
        let threads = mac.t3_threads(&projects).threads;
        assert_eq!(threads.len(), mac.threads.len());
        let has = |id: &ThreadId| threads.iter().any(|thread| thread.id == *id);
        assert!(mac.thread_models.iter().all(|(id, _)| has(id)));
        assert!(mac.requests.iter().all(|(id, _)| has(id)));
        assert_eq!(mac.requests(&"demo-icons".into()).unwrap().len(), 1);

        let models: Vec<Model> = mac.t3_models().into_iter().flat_map(|p| p.models).collect();
        let default = mac.t3_default_model(&projects[0].id).unwrap().unwrap();
        let running = mac.t3_thread_model(&"demo-elevation".into());
        for picked in [default, running.unwrap().unwrap().selection] {
            assert!(models.iter().any(|model| model.slug == picked.model.model));
        }
    }

    #[test]
    fn an_empty_one_has_nothing() {
        let mac = FakeLookups::default();
        let thread = ThreadId::new("demo-icons");
        assert!(!mac.t3_installed());
        assert_eq!(mac.t3_projects(), Ok(vec![]));
        assert_eq!(mac.t3_thread_model(&thread), Ok(None));
        assert_eq!(mac.requests(&thread), Ok(vec![]));
        assert_eq!(mac.default_branch("~/code/trailhead"), None);
        assert!(mac.linear().is_none(), "not connected");
    }

    #[test]
    fn linear_answers_from_the_sample_or_with_its_error() {
        let linear = FakeLookups::sample().linear().unwrap();
        let team = linear.teams().unwrap().remove(0);
        let projects = linear.projects(&team.id).unwrap();
        let listed = linear.issues(&team.id, Some(&projects[0].id)).unwrap();
        assert_eq!(listed.items.len(), 2);
        assert_eq!(linear.issue("trl-41", false).unwrap().identifier, "TRL-41");
        assert_eq!(linear.search_issues("age", 5).unwrap().len(), 1);
        let none = linear.issue("TRL-9", false);
        assert_eq!(none, Err(LinearError::NoIssue("TRL-9".to_owned())));

        let slow = LinearError::RateLimited { until: None };
        let down = SampleLinear {
            error: Some(slow.clone()),
            ..SampleLinear::sample()
        };
        let mac = FakeLookups {
            linear: Some(Arc::new(down)),
            ..FakeLookups::default()
        };
        assert_eq!(mac.linear().unwrap().teams(), Err(slow));
    }
}
