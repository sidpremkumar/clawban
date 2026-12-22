//! Starting an agent on a card.

pub mod branch;
pub mod prompt;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind, StartIn, StartRequest, Started};
use clawban_domain::board::Board;
use clawban_domain::board::workspace::{OptionSelection, RexCliChoice, ThreadModel};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::session::{Workspace as WorksIn, uses_worktree};
use clawban_domain::card::{Card, title};
use clawban_domain::ids::CardId;
use clawban_domain::mission::dispatch::check_start;
use clawban_domain::mission::model::Mission;
use clawban_domain::mission::strings::refusals::StartRefusal;
use clawban_domain::pr::PrDetails;
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::t3::models::ThreadRole;

use super::acts::Did;
use super::agent::Event;
use super::{Monitor, pull_urls};
use crate::automation::moves;
use crate::command::{CardCommand, CommandError};
use crate::crew::chosen_model;
use crate::events::{Change, Errand};
use crate::outbound::{Acted, Answer, Attempt, OutboundError};
use crate::query::{Seen, View, site};

/// How long a thread may go without the title T3 makes up for it before it keeps the one it has.
const TITLE_TIMEOUT: Span = Span::seconds(240);
/// The same once its run is over.
const TITLE_TIMEOUT_AFTER_RUN: Span = Span::seconds(20);
const RENAME_RETRY: Span = Span::seconds(60);

/// What may differ from the usual for one start.
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    /// Goes at the end of the prompt.
    pub extra: String,
    /// `None` leaves it to the card and board.
    pub worktree: Option<bool>,
    /// Takes the place of the prompt made from the card.
    pub prompt: Option<String>,
    pub model: Option<ThreadModel>,
    /// Set on the model of a thread in T3, such as how hard it thinks.
    pub options: Vec<OptionSelection>,
    pub rex: Option<RexCliChoice>,
    /// Start even though the card's agent is still at work.
    pub replaces_running: bool,
}

/// Why no agent was started.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("This card's agent is already starting; open it in {} once it's up.", app(*.0))]
    AlreadyStarting(RuntimeKind),
    #[error("This card's agent is already running; open it in {}.", app(*.0))]
    AlreadyRunning(RuntimeKind),
    #[error(transparent)]
    Refused(#[from] StartRefusal),
    #[error("Link the board to a project or repo in Board Settings first.")]
    NowhereToWork,
    #[error(transparent)]
    Outbound(#[from] OutboundError<RuntimeError>),
    #[error(transparent)]
    Command(#[from] CommandError),
}

const fn app(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::T3 => "T3",
        RuntimeKind::Rex => "Rex",
    }
}

/// The cards whose agents are being started.
#[derive(Default)]
pub(super) struct Starts(Mutex<HashSet<CardId>>);

impl Starts {
    fn cards(&self) -> MutexGuard<'_, HashSet<CardId>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// While it lives, a card's agent is being started.
struct Starting<'a> {
    monitor: &'a Monitor,
    card: CardId,
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        self.monitor.starts.cards().remove(&self.card);
        self.monitor.starting_changed(self.card);
    }
}

/// The mission a card is part of.
fn mission_of<'v>(view: &'v View, card: &Card) -> Option<&'v Mission> {
    let missions = view.missions_on(card.board_id);
    let is_stage = |m: &&Mission| m.stages.iter().any(|s| s.card_id == Some(card.id));
    let own = card.mission_id;
    let own = own.and_then(|id| missions.iter().find(|m| m.id == id));
    own.or_else(|| missions.iter().find(is_stage))
}

/// The title to give a thread that waits for the one T3 makes up. `None` waits on.
fn pending_title(agent: &CardAgent, board: &Board, now: Timestamp) -> Option<String> {
    let current = title::stripped(agent.thread_title.as_deref()?);
    let baseline = agent.title_baseline.as_deref();
    let is_made_up = baseline.is_some_and(|first| first != current);
    let since_start = now.since(agent.started_at);
    let gives_up = since_start >= TITLE_TIMEOUT
        || (!agent.status.is_active() && since_start >= TITLE_TIMEOUT_AFTER_RUN);
    let is_ready = !current.is_empty() && (is_made_up || gives_up);
    is_ready.then(|| title::prefixed(current, &board.name))
}

impl Monitor {
    /// The cards whose agents are being started right now.
    pub fn starting(&self) -> Vec<CardId> {
        self.starts.cards().iter().copied().collect()
    }

    /// What GitHub last said about the pull requests of a board's cards.
    pub(crate) fn known_pulls(&self, cards: &[Card]) -> Vec<PrDetails> {
        let pulls = pull_urls(cards);
        pulls.filter_map(|url| self.eyes.pull(url)).collect()
    }

    /// Whether the card's mission lets it start now.
    fn check_gate(
        &self,
        view: &View,
        card: &Card,
        worktree: Option<bool>,
        starting: &[CardId],
    ) -> Result<(), StartError> {
        let Some((board, mission)) = view.board(card.board_id).zip(mission_of(view, card)) else {
            return Ok(());
        };
        let pulls = self.known_pulls(view.all_cards().on(board.id));
        let now = self.engine.now();
        let seen = Seen {
            now,
            pulls: &pulls,
            starting,
        };
        let mut site = site(view.workspace(), board, seen);
        site.max_parallel = self.engine.settings().missions.max_parallel();
        Ok(check_start(card.id, worktree, mission, &site)?)
    }

    /// Why no agent can be started on the card now.
    pub fn check_start(&self, card: CardId, options: &StartOptions) -> Result<(), StartError> {
        let starting = self.starts.cards();
        self.check(&starting, card, options)
    }

    fn check(
        &self,
        starting: &HashSet<CardId>,
        id: CardId,
        options: &StartOptions,
    ) -> Result<(), StartError> {
        let view = self.engine.view();
        let card = view.card(id).ok_or(CommandError::CardGone)?;
        let board = view.board(card.board_id).map(Board::effective_runtime);
        let runtime = card.effective_runtime().or(board).unwrap_or_default();
        if starting.contains(&id) {
            return Err(StartError::AlreadyStarting(runtime));
        }
        let is_live = card.agent.as_ref().is_some_and(CardAgent::is_live);
        if is_live && !options.replaces_running {
            return Err(StartError::AlreadyRunning(runtime));
        }
        let starting: Vec<_> = starting.iter().copied().collect();
        self.check_gate(&view, card, options.worktree, &starting)
    }

    /// Takes the right to start the card's agent, which one caller at a time has. Two stages that may not run side by
    /// side can't both get it either.
    fn begin(&self, card: CardId, options: &StartOptions) -> Result<Starting<'_>, StartError> {
        let mut starting = self.starts.cards();
        self.check(&starting, card, options)?;
        starting.insert(card);
        drop(starting);
        self.starting_changed(card);
        Ok(Starting {
            monitor: self,
            card,
        })
    }

    fn starting_changed(&self, card: CardId) {
        if let Some(card) = self.engine.view().card(card) {
            let change = Change::StartingChanged(card.board_id);
            self.engine.announce(change);
        }
    }

    /// Starts an agent on the card. Its thread gets the board's mark in front of the card's title. A card that takes
    /// its title from the thread waits for the one T3 makes up, and the mark follows then.
    pub fn start_agent(&self, id: CardId, options: &StartOptions) -> Result<Did, StartError> {
        let _starting = self.begin(id, options)?;
        self.flights.interrupt(id);
        let view = self.engine.view();
        let card = view.card(id).ok_or(CommandError::CardGone)?;
        let board = view.board(card.board_id).ok_or(CommandError::BoardGone)?;
        // T3 can make a title up only when Clawban may ask it to.
        let can_ask = !self.out.is_live() || self.eyes.is_connected_to_t3();
        let (mut request, waits_for_title) = self.request(&view, card, board, options, can_ask)?;
        if !request.use_worktree {
            self.check_gate(&view, card, Some(false), &self.starting())?;
        }
        let started = match self.start_on_free_branch(&mut request)? {
            Answer::Done(started) => started,
            Answer::DryRun => return Ok((Answer::DryRun, vec![])),
        };
        let old = card.agent.as_ref();
        self.seat(id, &started, waits_for_title)?;
        if let Some(old) = old.filter(|old| old.rex.is_some()) {
            // The new agent runs, whatever became of the old one's leftovers.
            let _ = self.out.let_go(old);
        }
        // The first look finds the title T3 took from the prompt, which the made up one is told apart from.
        let progress = self.refresh(id);
        if waits_for_title {
            // Without it the thread keeps its first title.
            let _ = self.out.regenerate_title(&started.thread);
        }
        Ok((Answer::Done(()), progress))
    }

    fn request(
        &self,
        view: &View,
        card: &Card,
        board: &Board,
        options: &StartOptions,
        can_ask: bool,
    ) -> Result<(StartRequest, bool), StartError> {
        let works_in = WorksIn::of(card, Some(board));
        let runtime = card
            .effective_runtime()
            .unwrap_or_else(|| board.effective_runtime());
        let (start_in, folder, stays_in_folder, base) = match (runtime, works_in.rex, works_in.t3) {
            (RuntimeKind::Rex, Some(rex), _) => {
                let usual = rex.models.as_ref().and_then(|models| models.agent.clone());
                let choice = options.rex.clone().or(usual);
                let default_cli = self.engine.settings().rex.default_cli.card;
                let start_in = StartIn::Rex {
                    workspace: rex.clone(),
                    cli: choice.as_ref().map_or(default_cli, |choice| choice.cli),
                    model: choice.and_then(|choice| choice.model),
                };
                (
                    start_in,
                    &rex.repo_path,
                    rex.project_folder,
                    &rex.base_branch,
                )
            }
            (_, _, Some(t3)) => {
                let settings = self.engine.settings();
                let usual = || chosen_model(Some(board), &settings, ThreadRole::Agent);
                let start_in = StartIn::T3 {
                    project: t3.project_id.clone(),
                    model: options.model.clone().or_else(usual),
                    options: options.options.clone(),
                };
                (
                    start_in,
                    &t3.workspace_root,
                    t3.project_folder,
                    &t3.base_branch,
                )
            }
            _ => return Err(StartError::NowhereToWork),
        };
        let is_t3 = matches!(start_in, StartIn::T3 { .. });
        let waits_for_title = is_t3 && card.title_follows_thread && can_ask;
        let title = match card.linear_issue() {
            _ if !is_t3 => card.title.clone(),
            Some(issue) if !card.title_follows_thread => {
                title::prefixed(&format!("{} {}", issue.identifier, card.title), &board.name)
            }
            _ => title::prefixed(&card.title, &board.name),
        };
        let in_worktree =
            uses_worktree(options.worktree, stays_in_folder, self.eyes.is_repo(folder));
        let facts = view.facts(board, Seen::at(self.engine.now()));
        let base = board.with(&facts).mission_base_branch(card).unwrap_or(base);
        let prompt = options
            .prompt
            .clone()
            .unwrap_or_else(|| prompt::for_card(card, board, &options.extra, &self.herald.fence()));
        let request = StartRequest {
            card: Some(card.id),
            board: board.id,
            board_name: board.name.clone(),
            title: (!waits_for_title).then_some(title),
            prompt,
            base_branch: in_worktree.then(|| base.to_owned()),
            branch: in_worktree.then(|| branch::name_for(card)),
            use_worktree: in_worktree,
            start_in,
            allow_slash_passthrough: card.allow_slash_passthrough,
        };
        Ok((request, waits_for_title))
    }

    /// Starts it. A branch that is there already, from an earlier agent whose thread is gone, stays as it is, and the
    /// new agent gets the next free name.
    fn start_on_free_branch(&self, request: &mut StartRequest) -> Acted<Started> {
        let Some(own) = request.branch.clone() else {
            return self.out.start(request);
        };
        let mut attempt = 1;
        loop {
            request.branch = Some(branch::attempt(&own, attempt));
            match self.out.start(request) {
                Err(OutboundError::BranchTaken(_)) if attempt < branch::MAX_ATTEMPTS => {
                    attempt += 1;
                }
                other => return other,
            }
        }
    }

    /// Puts the new agent on its card, and moves the card along.
    fn seat(
        &self,
        id: CardId,
        started: &Started,
        waits_for_title: bool,
    ) -> Result<(), CommandError> {
        let is_t3 = started.runtime == RuntimeKind::T3;
        let mut agent = CardAgent::new(
            started.thread.clone(),
            AgentStatus::Starting,
            self.engine.now(),
        );
        agent.link.clone_from(&started.link);
        agent.branch.clone_from(&started.branch);
        agent.worktree_path.clone_from(&started.worktree_path);
        agent.rex.clone_from(&started.rex);
        if is_t3 {
            agent.title_prefixed = Some(!waits_for_title);
            agent.launched_by_clawban = Some(true);
        } else {
            agent.runtime = Some(started.runtime);
        }
        self.flights.forget(id);
        let log = self.engine.decide(|work, _| {
            let card = work.cards.get(id);
            if let Some(old) = card.and_then(|card| card.agent.as_ref())
                && !is_t3
            {
                agent.pull_requests.clone_from(&old.pull_requests);
            }
            // From within the change, so no look at the agent comes first.
            self.herald.began(id, &agent);
            let mut commands =
                vec![CardCommand::SetAgent(id, Some(Box::new(agent.clone()))).into()];
            let board = card.and_then(|card| work.boards.get(card.board_id));
            let mut log = vec![];
            if let Some((card, board)) = card.zip(board) {
                let mut card = card.clone();
                card.agent = Some(agent);
                let moves = moves::started(&card, board);
                log.clone_from(&moves.suppressed);
                commands.extend(moves.commands(id));
            }
            (commands, log)
        })?;
        for line in log {
            self.engine.tell(Errand::LogMove(line));
        }
        Ok(())
    }

    /// Puts the board's mark on the card's thread, once the title it waits for is there.
    pub(super) fn retitle_if_due(&self, id: CardId) {
        let (now, view) = (self.engine.now(), self.engine.view());
        let due = view.card(id).and_then(|card| {
            let agent = card.agent.as_ref()?;
            let board = view.board(card.board_id)?;
            let waits = agent.title_prefixed == Some(false);
            let title = waits.then(|| pending_title(agent, board, now))??;
            Some((agent.thread_id.clone(), title))
        });
        let Some((thread, title)) = due else { return };
        let last = self.desk().renamed.get(&id).copied();
        if last.is_some_and(|last| last.holds(now, RENAME_RETRY)) {
            return;
        }
        if self.out.is_live() && !self.eyes.is_connected_to_t3() {
            // Nothing can rename it any more.
            self.happened(id, &Event::TitleMarked(None));
            return;
        }
        let renamed = self.out.rename(&thread, &title);
        self.desk().renamed.insert(id, Attempt::of(&renamed, now));
        let is_same = self.has_thread(id, &thread);
        if matches!(renamed, Ok(Answer::Done(()))) && is_same {
            self.happened(id, &Event::TitleMarked(Some(title)));
            self.desk().renamed.remove(&id);
        }
    }
}
