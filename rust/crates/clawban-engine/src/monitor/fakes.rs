//! Eyes that see what a test puts there, and a monitor behind them.

use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::sync::{Arc, Condvar, Mutex};

use clawban_domain::agent_runtime::{AgentSnapshot, RuntimeError, RuntimeKind};
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, CardId, ThreadId, TranscriptItemId};
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::pr::{PrDetails, PullRequestRef};
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::github::GhError;
use clawban_integrations::github::cache::{Changed, Refreshed};
use clawban_integrations::t3::db::messages::UserMessage;
use clawban_integrations::t3::db::runs::RunSignature;

use super::Monitor;
use super::agent::{FailureSeen, Sighting};
use super::eyes::{Eyes, Recent};
use crate::command::Visit;
use crate::notify::Tools;
use crate::outbound::fakes::FakeHands;
use crate::outbox::Mail;
use crate::ports::fakes::Bug;
use crate::testing::{Rig, T0, agent, pane};

/// Holds looks up until it's opened.
#[derive(Default)]
pub(crate) struct Gate {
    is_shut: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    pub(crate) fn shut(&self) {
        *self.is_shut.lock().unwrap() = true;
    }

    pub(crate) fn open(&self) {
        *self.is_shut.lock().unwrap() = false;
        self.opened.notify_all();
    }

    fn pass(&self) {
        let shut = self.is_shut.lock().unwrap();
        drop(self.opened.wait_while(shut, |shut| *shut).unwrap());
    }
}

#[derive(Default)]
struct Sights {
    agents: HashMap<ThreadId, AgentSnapshot>,
    failures: HashMap<ThreadId, FailureSeen>,
    exited: HashSet<ThreadId>,
    error: Option<RuntimeError>,
    unsettled: HashSet<ThreadId>,
    visits: Vec<Visit>,
    runs: HashMap<ThreadId, RunSignature>,
    said: HashMap<ThreadId, UserMessage>,
    titles: HashMap<ThreadId, String>,
    recent: HashMap<ThreadId, Vec<Recent>>,
    /// How the coordinators' runs stand. Those that aren't here never ran.
    coordinators: HashMap<ThreadId, Option<LatestRun>>,
    is_connected: bool,
    /// Every folder is one, or none.
    is_repo: bool,
    pulls: HashMap<String, PrDetails>,
    /// What GitHub says once it's asked.
    news: HashMap<String, PrDetails>,
    branches: HashMap<String, Vec<PullRequestRef>>,
    looks: Vec<ThreadId>,
    /// T3 writes nothing, for tests of that. Otherwise there is always news.
    is_t3_quiet: bool,
    /// What was asked of T3's database, but for looks.
    queries: Vec<&'static str>,
    asked_pulls: Vec<String>,
    searches: usize,
    github_pause: Option<GhError>,
    under_way: usize,
    most_at_once: usize,
}

pub(crate) struct FakeEyes {
    sights: Mutex<Sights>,
    pub gate: Gate,
    /// Strikes at "pulls", when GitHub is asked.
    pub bug: Bug,
}

impl Default for FakeEyes {
    fn default() -> Self {
        Self {
            sights: Mutex::new(Sights {
                is_connected: true,
                is_repo: true,
                ..Sights::default()
            }),
            gate: Gate::default(),
            bug: Bug::default(),
        }
    }
}

impl FakeEyes {
    fn sights(&self) -> std::sync::MutexGuard<'_, Sights> {
        self.sights.lock().unwrap()
    }

    /// Changes what is seen of a thread. One that was never described is completed.
    pub(crate) fn show(&self, thread: &str, change: impl FnOnce(&mut AgentSnapshot)) {
        let kind = if thread.starts_with("rex:") {
            RuntimeKind::Rex
        } else {
            RuntimeKind::T3
        };
        let id = ThreadId::from(thread);
        let mut sights = self.sights();
        let new = || AgentSnapshot::new(id.clone(), kind, AgentStatus::Completed);
        change(sights.agents.entry(id.clone()).or_insert_with(new));
    }

    pub(crate) fn status(&self, thread: &str, status: AgentStatus) {
        self.show(thread, |seen| seen.status = status);
    }

    pub(crate) fn pulls(&self, thread: &str, pulls: &[PullRequestRef]) {
        self.show(thread, |seen| seen.pull_requests = Some(pulls.to_vec()));
    }

    pub(crate) fn settled(&self, thread: &str, settled: Option<bool>) {
        self.show(thread, |seen| seen.settled = settled);
    }

    pub(crate) fn fails(&self, thread: &str, text: &str, at: Option<Timestamp>) {
        self.status(thread, AgentStatus::Failed);
        let text = text.to_owned();
        let failure = FailureSeen { text, at };
        self.sights().failures.insert(thread.into(), failure);
    }

    pub(crate) fn exited(&self, thread: &str) {
        self.sights().exited.insert(thread.into());
    }

    pub(crate) fn break_down(&self, error: Option<RuntimeError>) {
        self.sights().error = error;
    }

    pub(crate) fn unsettled_in_t3(&self, thread: &str) {
        self.sights().unsettled.insert(thread.into());
    }

    pub(crate) fn finished(&self, thread: &str, at: Timestamp) {
        self.sights().visits = vec![Visit {
            thread: thread.into(),
            finished_at: Some(at),
            visited_at: None,
        }];
    }

    pub(crate) fn run(&self, thread: &str, ordinal: i64) {
        let status = "running".to_owned();
        let run = RunSignature { ordinal, status };
        self.sights().runs.insert(thread.into(), run);
    }

    /// The user typed this into a thread in T3.
    pub(crate) fn says(&self, thread: &str, id: &str, text: &str) {
        let message = UserMessage {
            id: TranscriptItemId::new(id),
            text: text.to_owned(),
        };
        self.sights().said.insert(thread.into(), message);
    }

    pub(crate) fn titled(&self, thread: &str, title: &str) {
        self.sights().titles.insert(thread.into(), title.to_owned());
    }

    /// The last items of a thread.
    pub(crate) fn shows(&self, thread: &str, recent: Vec<Recent>) {
        self.sights().recent.insert(thread.into(), recent);
    }

    /// How a coordinator's latest run stands; `None` for one that can't be read.
    pub(crate) fn runs(&self, coordinator: &str, run: Option<LatestRun>) {
        self.sights().coordinators.insert(coordinator.into(), run);
    }

    /// GitHub said this a while ago, so it is no news.
    pub(crate) fn knows(&self, details: PrDetails) {
        self.sights().pulls.insert(details.url.clone(), details);
    }

    pub(crate) fn connected(&self, on: bool) {
        self.sights().is_connected = on;
    }

    /// GitHub can't be asked, for this reason.
    pub(crate) fn github_pauses(&self, why: Option<GhError>) {
        self.sights().github_pause = why;
    }

    /// From now on T3 has written nothing since it was last asked, or always has.
    pub(crate) fn t3_is_quiet(&self, quiet: bool) {
        self.sights().is_t3_quiet = quiet;
    }

    /// What was asked of T3's database since the last call, but for looks.
    pub(crate) fn queries(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.sights().queries)
    }

    pub(crate) fn no_repos(&self) {
        self.sights().is_repo = false;
    }

    /// GitHub has something new about a pull request, for whoever asks next.
    pub(crate) fn news(&self, details: PrDetails) {
        self.sights().news.insert(details.url.clone(), details);
    }

    pub(crate) fn on_branch(&self, branch: &str, pulls: &[PullRequestRef]) {
        self.sights()
            .branches
            .insert(branch.to_owned(), pulls.to_vec());
    }

    /// How often anybody looked at a thread.
    pub(crate) fn looks(&self) -> usize {
        self.sights().looks.len()
    }

    pub(crate) fn most_at_once(&self) -> usize {
        self.sights().most_at_once
    }

    pub(crate) fn searches(&self) -> usize {
        self.sights().searches
    }

    pub(crate) fn asked_pulls(&self) -> Vec<String> {
        std::mem::take(&mut self.sights().asked_pulls)
    }
}

impl Eyes for FakeEyes {
    fn look(&self, agent: &CardAgent) -> Result<Sighting, RuntimeError> {
        {
            let mut sights = self.sights();
            sights.looks.push(agent.thread_id.clone());
            sights.under_way += 1;
            sights.most_at_once = sights.most_at_once.max(sights.under_way);
        }
        // What is seen is from before the wait, as with a real answer that is slow to come.
        let (seen, failure, has_exited, error) = {
            let sights = self.sights();
            let thread = &agent.thread_id;
            (
                sights.agents.get(thread).cloned(),
                sights.failures.get(thread).cloned(),
                sights.exited.contains(thread),
                sights.error.clone(),
            )
        };
        self.gate.pass();
        self.sights().under_way -= 1;
        if let Some(error) = error {
            return Err(error);
        }
        let new = || {
            let (thread, kind) = (agent.thread_id.clone(), agent.effective_runtime());
            AgentSnapshot::new(thread, kind, AgentStatus::Completed)
        };
        let snapshot = seen.unwrap_or_else(new);
        Ok(Sighting {
            failure: failure.filter(|_| snapshot.status == AgentStatus::Failed),
            snapshot,
            has_exited,
        })
    }

    fn has_t3_news(&self) -> bool {
        let mut sights = self.sights();
        sights.queries.push("news");
        !sights.is_t3_quiet
    }

    fn latest_runs(&self, _: &[ThreadId]) -> HashMap<ThreadId, RunSignature> {
        self.sights().queries.push("runs");
        self.sights().runs.clone()
    }

    fn unsettled(&self, threads: &[ThreadId]) -> HashSet<ThreadId> {
        self.sights().queries.push("unsettled");
        let unsettled = self.sights().unsettled.clone();
        unsettled
            .into_iter()
            .filter(|t| threads.contains(t))
            .collect()
    }

    fn visits(&self) -> Vec<Visit> {
        self.sights().queries.push("visits");
        self.sights().visits.clone()
    }

    fn user_messages(&self, threads: &[ThreadId]) -> HashMap<ThreadId, UserMessage> {
        self.sights().queries.push("messages");
        let mut said = self.sights().said.clone();
        said.retain(|thread, _| threads.contains(thread));
        said
    }

    fn latest_run(&self, coordinator: &CoordinatorThread) -> Option<LatestRun> {
        self.sights().queries.push("run");
        let never = LatestRun::Ended {
            at: None,
            cleanly: false,
        };
        let sights = self.sights();
        let run = sights.coordinators.get(&coordinator.thread_id);
        run.copied().unwrap_or(Some(never))
    }

    fn hook_spoke_at(&self, _: &CoordinatorThread) -> Option<Timestamp> {
        None
    }

    fn titles(&self, threads: &[ThreadId]) -> HashMap<ThreadId, String> {
        self.sights().queries.push("titles");
        let mut titles = self.sights().titles.clone();
        titles.retain(|thread, _| threads.contains(thread));
        titles
    }

    fn recent(&self, thread: &ThreadId) -> Vec<Recent> {
        let recent = self.sights().recent.get(thread).cloned();
        recent.unwrap_or_default()
    }

    fn is_connected_to_t3(&self) -> bool {
        self.sights().is_connected
    }

    fn is_repo(&self, _: &str) -> bool {
        self.sights().is_repo
    }

    fn refresh_pulls(&self, urls: &[String], _: &HashSet<String>, _: bool) -> Refreshed {
        self.bug.strike("pulls");
        let mut sights = self.sights();
        sights.asked_pulls.extend(urls.iter().cloned());
        let mut refreshed = Refreshed::default();
        for url in urls {
            if let Some(new) = sights.news.remove(url) {
                let old = sights.pulls.insert(url.clone(), new.clone());
                refreshed.changed.push(Changed { old, new });
            }
        }
        refreshed
    }

    fn github_pause(&self) -> Option<GhError> {
        self.sights().github_pause.clone()
    }

    fn pull(&self, url: &str) -> Option<PrDetails> {
        self.sights().pulls.get(url).cloned()
    }

    fn find_pulls(&self, _: &str, branches: &[String]) -> HashMap<String, Vec<PullRequestRef>> {
        let mut sights = self.sights();
        sights.searches += 1;
        let found = branches
            .iter()
            .filter_map(|b| Some((b.clone(), sights.branches.get(b)?.clone())));
        found.collect()
    }
}

/// A monitor over an engine in a temporary folder.
pub(crate) struct Watch {
    pub rig: Rig,
    pub hands: Arc<FakeHands>,
    pub eyes: Arc<FakeEyes>,
    pub tools: Tools,
    pub monitor: Arc<Monitor>,
}

impl Deref for Watch {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.rig
    }
}

impl Watch {
    pub(crate) fn new() -> Self {
        Self::over(Rig::new())
    }

    pub(crate) fn over(rig: Rig) -> Self {
        let hands = FakeHands::shared();
        let eyes = Arc::<FakeEyes>::default();
        let out = hands.live(rig.engine.ports().clock.clone());
        let engine = rig.engine.clone();
        let mail = Arc::new(Mail::new(T0));
        let tools = Tools::new(engine, out, mail, eyes.clone());
        let monitor = Arc::new(Monitor::new(tools.clone()));
        Self {
            rig,
            hands,
            eyes,
            tools,
            monitor,
        }
    }

    /// Quits and starts again on the same files.
    pub(crate) fn reopened(self) -> Self {
        let Self {
            rig,
            monitor,
            tools,
            ..
        } = self;
        drop((monitor, tools));
        Self::over(rig.reopened())
    }

    /// A project board whose agents work in T3.
    pub(crate) fn t3_board(&self) -> BoardId {
        let board = self.project("Work");
        self.use_t3(board);
        board
    }

    /// A card with agent "t-1" on a board that uses T3.
    pub(crate) fn with_card(&self, column: ColumnRole, agent: CardAgent) -> CardId {
        self.add_agent(self.t3_board(), column, agent)
    }

    /// A card with a Rex agent in pane "block:1", in progress.
    pub(crate) fn with_pane(&self, change: impl FnOnce(&mut CardAgent)) -> CardId {
        let board = self.project("Rex");
        self.use_rex(board);
        let mut agent = agent(PANE, AgentStatus::Running);
        agent.runtime = Some(RuntimeKind::Rex);
        agent.rex = Some(pane("block:1"));
        agent.branch = Some("clawban/rex-card".to_owned());
        change(&mut agent);
        self.add_agent(board, ColumnRole::InProgress, agent)
    }

    #[track_caller]
    pub(crate) fn agent(&self, card: CardId) -> CardAgent {
        self.card(card).agent.expect("the card has an agent")
    }

    pub(crate) fn wait(&self, by: Span) {
        self.fakes.clock.advance(by);
    }
}

/// The thread of [`Watch::with_pane`].
pub(crate) const PANE: &str = "rex:block:1";

pub(crate) fn completed(thread: &str) -> CardAgent {
    agent(thread, AgentStatus::Completed)
}

pub(crate) fn with_pulls(thread: &str, status: AgentStatus, pulls: &[PullRequestRef]) -> CardAgent {
    CardAgent {
        pull_requests: pulls.to_vec(),
        ..CardAgent::new(thread, status, T0)
    }
}
