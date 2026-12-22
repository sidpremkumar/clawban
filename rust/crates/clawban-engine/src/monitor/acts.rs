//! What is done to agents and their threads: by the user from a card or a board, and by Clawban when a card is in Done.

use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind, SendRequest};
use clawban_domain::board::completion::{CompletionPlan, mission_mate_threads};
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::automation::AutomationAction;
use clawban_domain::card::session::Workspace as WorksIn;
use clawban_domain::card::threads::{ThreadSummary, key};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, CardId, ThreadId};
use clawban_integrations::rex::runtime::RemoveWorktree;
use clawban_integrations::worktree::Policy;

use super::agent::Event;
use super::{Monitor, Plan, Progress};
use crate::automation::moves;
use crate::automation::settle::{Attempts, Verdict, verdict};
use crate::command::{BoardCommand, CardCommand, CommandError, SessionCommand};
use crate::events::Errand;
use crate::outbound::{Answer, OutboundError, Settle};
use crate::query::{Seen, View};

/// Why something couldn't be done to an agent.
#[derive(Debug, thiserror::Error)]
pub enum ActError {
    #[error("This card has no agent thread.")]
    NoAgent,
    #[error("Rex panes cannot be unsettled; start or re-attach a pane instead.")]
    RexStaysSettled,
    #[error(transparent)]
    Outbound(#[from] OutboundError<RuntimeError>),
    #[error(transparent)]
    Command(#[from] CommandError),
}

/// Some of a board's threads couldn't be settled, or unsettled.
#[derive(Debug, thiserror::Error)]
#[error("Couldn't {what} {count} thread(s): {first}")]
pub struct BoardThreadsError {
    what: &'static str,
    count: usize,
    first: ActError,
}

/// What to do with the worktree of an agent in Rex when its pane goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Worktree {
    #[default]
    Keep,
    Remove {
        /// Keep the Clove clones made from it.
        keep_forks: bool,
    },
}

/// Who files a thread away, or takes it back out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    User,
    /// An agent, through a tool. It can't have Clawban connect to T3, which is the user's to decide.
    Tool,
}

impl Asker {
    /// Why the card of a thread that was taken back out moves.
    const fn why(self) -> &'static str {
        match self {
            Self::User => "you unsettled its thread",
            Self::Tool => "a clawban_settle_thread tool call unsettled its thread",
        }
    }
}

/// What came of something the user did: whether it happened, and what followed.
pub type Did = (Answer<()>, Vec<Progress>);

fn t3_threads<'a>(threads: impl IntoIterator<Item = &'a CoordinatorThread>) -> Vec<ThreadId> {
    let threads = threads.into_iter();
    let in_t3 = threads.filter(|t| t.effective_runtime() == RuntimeKind::T3);
    in_t3.map(|t| t.thread_id.clone()).collect()
}

/// A board's captain and minion in T3.
fn coordinators(board: &clawban_domain::board::Board) -> Vec<ThreadId> {
    let captain = board.captain.as_ref().map(|c| &c.thread);
    t3_threads(
        captain
            .into_iter()
            .chain(board.minion.as_ref().map(|m| &m.thread)),
    )
}

impl Monitor {
    fn agent_of(&self, card: CardId) -> Result<CardAgent, ActError> {
        let view = self.engine.view();
        let agent = view.card(card).and_then(|card| card.agent.clone());
        agent.ok_or(ActError::NoAgent)
    }

    /// Sends the agent what the user wrote in Clawban.
    pub fn send(&self, card: CardId, message: &str) -> Result<Did, ActError> {
        let agent = self.agent_of(card)?;
        self.flights.interrupt(card);
        let request = SendRequest {
            message: message.to_owned(),
            automated: false,
        };
        let answer = self.out.send(&agent, &request)?;
        let progress = match answer {
            Answer::Done(()) => {
                let progress = self.user_wrote(card);
                self.herald.user_wrote(card, message, "Clawban");
                progress
            }
            Answer::DryRun => vec![],
        };
        Ok((answer, progress))
    }

    /// The user wrote to the agent from Clawban: it is at work again.
    pub fn user_wrote(&self, card: CardId) -> Vec<Progress> {
        let mut progress = self.happened_quietly(card, &Event::UserWrote, true);
        let agent = self.agent_of(card);
        if agent.is_ok_and(|agent| agent.effective_runtime() == RuntimeKind::T3) {
            progress.extend(self.refresh(card));
        }
        progress
    }

    /// Files the card's thread away as done, or takes it back out.
    pub fn set_settled(
        &self,
        card: CardId,
        settled: bool,
        worktree: Worktree,
        by: Asker,
    ) -> Result<Did, ActError> {
        let agent = self.agent_of(card)?;
        let is_t3 = agent.effective_runtime() == RuntimeKind::T3;
        if !settled && !is_t3 {
            return Err(ActError::RexStaysSettled);
        }
        if is_t3 && by == Asker::User {
            self.connect_to_t3()?;
        }
        self.settle(card, &agent, settled, Policy::LocalOnly, worktree, by)
    }

    fn connect_to_t3(&self) -> Result<(), ActError> {
        if !self.eyes.is_connected_to_t3() {
            self.out.connect_to_t3()?;
        }
        Ok(())
    }

    fn settle(
        &self,
        card: CardId,
        agent: &CardAgent,
        settled: bool,
        policy: Policy,
        worktree: Worktree,
        by: Asker,
    ) -> Result<Did, ActError> {
        self.flights.interrupt(card);
        let unsettling = (!settled).then(|| self.flights.unsettle(card));
        let how = Settle {
            settled,
            worktree: self.removal(card, agent, policy, worktree),
        };
        let answer = self.out.settle(agent, &how)?;
        let mut progress = vec![];
        if answer == Answer::Done(()) && self.has_thread(card, &agent.thread_id) {
            // A finished thread is looked at rarely, and a merged one never, so it is noted here.
            progress = self.happened_quietly(card, &Event::Settled(settled), true);
            if !settled && agent.settled {
                self.reopen(card, by.why());
            }
        }
        drop(unsettling);
        Ok((answer, progress))
    }

    pub(super) fn has_thread(&self, card: CardId, thread: &ThreadId) -> bool {
        self.agent_of(card).is_ok_and(|a| a.thread_id == *thread)
    }

    fn reopen(&self, card: CardId, why: &str) {
        self.carry_out(|work, _, _| {
            let card = work.cards.get(card);
            let moves = card.and_then(|card| {
                let board = work.boards.get(card.board_id)?;
                let moves = moves::reopened(card, board, why);
                Some(Plan {
                    log: moves.suppressed.clone(),
                    commands: moves.commands(card.id).collect(),
                    progress: None,
                })
            });
            moves.into_iter().collect()
        });
    }

    fn removal(
        &self,
        card: CardId,
        agent: &CardAgent,
        policy: Policy,
        worktree: Worktree,
    ) -> Option<RemoveWorktree> {
        let Worktree::Remove { keep_forks } = worktree else {
            return None;
        };
        let view = self.engine.view();
        let card = view.card(card)?;
        let rex = WorksIn::of(card, view.board(card.board_id)).rex;
        let pulls = agent.pull_requests.iter();
        Some(RemoveWorktree {
            policy,
            keep_forks,
            approve_clove_steps: rex.is_some_and(|rex| rex.approve_clove_steps),
            known_prs: pulls.filter_map(|pr| self.eyes.pull(&pr.url)).collect(),
        })
    }

    /// Takes the agent off the card. Its thread or pane goes on. A dry run says whether a pane would have been let go of;
    /// a thread in T3 isn't touched.
    pub fn detach(&self, card: CardId) -> Result<Answer<()>, ActError> {
        let agent = self.agent_of(card)?;
        self.flights.forget(card);
        self.herald.forget(card);
        let answer = match agent.effective_runtime() {
            RuntimeKind::Rex => self.out.let_go(&agent)?,
            RuntimeKind::T3 => Answer::Done(()),
        };
        self.engine.apply(CardCommand::SetAgent(card, None))?;
        Ok(answer)
    }

    /// Points the card at another of its threads.
    pub fn switch_thread(
        &self,
        card: CardId,
        thread: &ThreadSummary,
    ) -> Result<Vec<Progress>, ActError> {
        let now = self.agent_of(card).ok();
        if now.is_some_and(|agent| key(&agent.thread_id) == key(&thread.id)) {
            return Ok(vec![]);
        }
        let thread = Box::new(thread.clone());
        let switch = SessionCommand::SwitchThread { card, thread };
        self.engine.apply(switch)?;
        self.flights.forget(card);
        Ok(self.refresh(card))
    }

    // Boards.

    /// Completes a board: its coordinators hear nothing more, and their threads and the finished agents' are settled.
    /// The board stays completed when some couldn't be.
    pub fn complete_board(&self, board: BoardId) -> Result<(), BoardThreadsError> {
        const WHAT: &str = "settle";
        let view = self.engine.view();
        let Some(on) = view.board(board) else {
            return Err(failed(WHAT, 0, CommandError::BoardGone.into()));
        };
        let facts = view.facts(on, Seen::at(self.engine.now()));
        let plan = CompletionPlan::new(on.with(&facts), view.all_cards().on(board));
        let completed = self.engine.apply(BoardCommand::SetCompleted(board, true));
        completed.map_err(|why| failed(WHAT, 0, why.into()))?;
        let threads = [&plan.coordinator_threads[..], &plan.mission_mate_threads].concat();
        {
            let mut mail = self.mail.lock();
            for thread in &threads {
                mail.drop_thread(thread);
            }
        }
        let agents = plan.cards.iter();
        let agents = agents.filter_map(|card| Some((*card, self.agent_of(*card).ok()?)));
        let agents: Vec<_> = agents.collect();
        let is_t3 = |(_, a): &(_, CardAgent)| a.effective_runtime() == RuntimeKind::T3;
        if !threads.is_empty() || agents.iter().any(is_t3) {
            let connected = self.connect_to_t3();
            connected.map_err(|why| failed(WHAT, plan.settle_count(), why))?;
        }
        let mut failures = self.settle_threads(&threads, true);
        for (card, agent) in agents {
            let settled = self.settle(
                card,
                &agent,
                true,
                Policy::Merged,
                Worktree::Keep,
                Asker::User,
            );
            failures.extend(settled.err());
        }
        outcome(WHAT, failures)
    }

    /// Reopens a board and takes its coordinators' threads back out. The cards' stay settled, and so do those of missions
    /// that are over.
    pub fn reopen_board(&self, board: BoardId) -> Result<(), BoardThreadsError> {
        const WHAT: &str = "unsettle";
        let reopened = self.engine.apply(BoardCommand::SetCompleted(board, false));
        reopened.map_err(|why| failed(WHAT, 0, why.into()))?;
        let view = self.engine.view();
        let Some(on) = view.board(board) else {
            return Ok(());
        };
        let facts = view.facts(on, Seen::at(self.engine.now()));
        let mut threads = coordinators(on);
        threads.extend(mission_mate_threads(on.with(&facts)));
        if threads.is_empty() {
            return Ok(());
        }
        let connected = self.connect_to_t3();
        connected.map_err(|why| failed(WHAT, threads.len(), why))?;
        outcome(WHAT, self.settle_threads(&threads, false))
    }

    fn settle_threads(&self, threads: &[ThreadId], settled: bool) -> Vec<ActError> {
        let settle = |thread: &ThreadId| {
            let thread = CardAgent::new(thread.clone(), AgentStatus::Unknown, self.engine.now());
            let settled = self.out.settle(&thread, &Settle::to(settled));
            settled.err().map(ActError::from)
        };
        threads.iter().filter_map(settle).collect()
    }

    // Done.

    /// Settles the threads of cards in Done, once for each stay there, however they got there. Leaving Done doesn't
    /// unsettle one.
    pub(super) fn settle_done(&self) {
        let view = self.engine.view();
        for card in view.cards_with_agents() {
            match self.verdict(&view, card) {
                Verdict::Leave => {}
                Verdict::NotInDone => {
                    {
                        let mut desk = self.desk();
                        desk.settling.remove(&card.id);
                        desk.left_alone.remove(&card.id);
                    }
                    let agent = card.agent.as_ref();
                    if agent.is_some_and(|agent| agent.done_settle_handled) {
                        self.happened(card.id, &Event::LeftDone);
                    }
                }
                Verdict::HandsOff => self.leave_alone(&view, card),
                Verdict::IsSettled => {
                    self.happened(card.id, &Event::SettledForDone);
                }
                Verdict::Settle => self.settle_for_done(card.id),
            }
        }
    }

    fn verdict(&self, view: &View, card: &Card) -> Verdict {
        let Some((board, agent)) = view.board(card.board_id).zip(card.agent.as_ref()) else {
            return Verdict::Leave;
        };
        let mut boards = view.workspace().boards.iter();
        let is_coordinator = boards.any(|board| {
            let captain = board.captain.as_ref().map(|c| &c.thread.thread_id);
            let minion = board.minion.as_ref().map(|m| &m.thread.thread_id);
            [captain, minion].contains(&Some(&agent.thread_id))
        });
        verdict(card, board, is_coordinator)
    }

    fn leave_alone(&self, view: &View, card: &Card) {
        let is_new = self.desk().left_alone.insert(card.id);
        if let Some(board) = view.board(card.board_id).filter(|_| is_new) {
            let line = AutomationAction::AutoSettle.suppressed_line(card, &board.name, None);
            self.engine.tell(Errand::LogMove(line));
        }
    }

    fn settle_for_done(&self, id: CardId) {
        let attempts = |id| self.desk().settling.get(&id).copied().unwrap_or_default();
        if !attempts(id).may_try(self.engine.now()) {
            return;
        }
        // Settling the ones before took a while, and the user may have taken this one since.
        let view = self.engine.view();
        let card = view.card(id);
        let Some(card) = card.filter(|card| self.verdict(&view, card) == Verdict::Settle) else {
            return;
        };
        let Some(agent) = &card.agent else { return };
        let is_t3 = agent.effective_runtime() == RuntimeKind::T3;
        if is_t3 && self.out.is_live() && !self.eyes.is_connected_to_t3() {
            return;
        }
        let rex = WorksIn::of(card, view.board(card.board_id)).rex;
        let removes = !is_t3 && rex.is_some_and(|rex| rex.auto_remove_clean_worktree);
        let worktree = if removes {
            Worktree::Remove { keep_forks: false }
        } else {
            Worktree::Keep
        };
        let how = Settle {
            settled: true,
            worktree: self.removal(id, agent, Policy::Merged, worktree),
        };
        match self.out.settle(agent, &how) {
            Ok(Answer::Done(())) => {
                self.desk().settling.remove(&id);
                if self.has_thread(id, &agent.thread_id) {
                    self.happened_quietly(id, &Event::SettledForDone, true);
                }
            }
            // It's on the list of what would have been done, once.
            Ok(Answer::DryRun) => {
                self.desk().settling.insert(id, Attempts::GaveUp);
            }
            Err(_) => {
                let failed = attempts(id).failed(self.engine.now());
                self.desk().settling.insert(id, failed);
            }
        }
    }
}

const fn failed(what: &'static str, count: usize, first: ActError) -> BoardThreadsError {
    BoardThreadsError { what, count, first }
}

fn outcome(what: &'static str, failures: Vec<ActError>) -> Result<(), BoardThreadsError> {
    let count = failures.len();
    match failures.into_iter().next() {
        Some(first) => Err(failed(what, count, first)),
        None => Ok(()),
    }
}
