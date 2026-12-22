//! How one agent goes from one state to the next. Pure: it takes the agent as stored and what happened, and says what
//! the agent is now.
//!
//! The stored [`CardAgent`] is a set of fields the Swift app wrote too. [`AgentState`] is the one state they stand for,
//! and [`step`] never leaves fields behind that contradict it.

use clawban_domain::agent_runtime::{AgentSnapshot, RuntimeKind};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::title;
use clawban_domain::ids::RexBlockId;
use clawban_domain::pr::{PrDetails, PullRequestRef};
use clawban_domain::time::{Span, Timestamp};

/// How far a thread's update time may move with nothing else changing before it is stored.
pub const UPDATE_TIME_SLACK: Span = Span::seconds(60);

const REX_FAILED: &str = "Rex agent failed.";

/// Where an agent stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AgentState {
    /// A run was asked for and hasn't begun.
    Queued,
    Running,
    /// It asked something, or its run is held up.
    WaitingOnUser,
    /// Its run ended, and its runtime still waits on something for it, such as a pull request's checks.
    Background,
    Failed,
    /// Its runtime said something Clawban doesn't know.
    Unknown,
    /// Its thread or pane is gone.
    Missing,
    /// Filed away as done.
    Settled,
    /// It finished and handed the work back without a pull request.
    YourTurn,
    /// Nothing is going on: it was stopped, or its pull requests are what matters now.
    Idle,
}

impl AgentState {
    pub fn of(agent: &CardAgent) -> Self {
        match agent.status {
            _ if agent.settled && agent.effective_runtime() == RuntimeKind::Rex => Self::Settled,
            AgentStatus::Running => Self::Running,
            status if status.is_active() => Self::Queued,
            _ if agent.needs_input() => Self::WaitingOnUser,
            _ if agent.is_background_working() => Self::Background,
            _ if agent.has_failed() => Self::Failed,
            AgentStatus::Unknown => Self::Unknown,
            AgentStatus::Missing => Self::Missing,
            _ if agent.settled => Self::Settled,
            _ if agent.finished_awaiting_user() => Self::YourTurn,
            _ => Self::Idle,
        }
    }

    /// Something can change at any moment, so it is looked at all the time.
    pub const fn is_live(self) -> bool {
        match self {
            Self::Queued
            | Self::Running
            | Self::WaitingOnUser
            | Self::Background
            | Self::Failed
            | Self::Unknown => true,
            Self::Missing | Self::Settled | Self::YourTurn | Self::Idle => false,
        }
    }
}

/// Why a run failed, as the runtime recorded it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FailureSeen {
    pub text: String,
    pub at: Option<Timestamp>,
}

/// What a look at an agent found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sighting {
    pub snapshot: AgentSnapshot,
    /// For a failed T3 run. Rex says it in the snapshot.
    pub failure: Option<FailureSeen>,
    /// The end of the pane's program is on record.
    pub has_exited: bool,
}

/// Something that happened to an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Seen(Box<Sighting>),
    /// The program in a Rex pane ended.
    Exited {
        block: RexBlockId,
        code: i32,
    },
    /// A Rex pane was closed.
    PaneClosed(RexBlockId),
    /// The user wrote to it from Clawban.
    UserWrote,
    /// Its thread was settled or unsettled from Clawban.
    Settled(bool),
    /// Clawban settled the thread because its card is in Done, or found that it was settled already.
    SettledForDone,
    /// Its card left Done.
    LeftDone,
    /// Its thread has the board's mark now, in this title. `None`: it won't get one.
    TitleMarked(Option<String>),
    /// Pull requests were found on its branch.
    PullsFound(Vec<PullRequestRef>),
    /// How a pull request stands on GitHub.
    PullSays(Box<PrDetails>),
}

impl Event {
    /// It says how the agent is doing, rather than what somebody did to it.
    pub const fn is_a_look(&self) -> bool {
        match self {
            Self::Seen(_)
            | Self::Exited { .. }
            | Self::PaneClosed(_)
            | Self::PullsFound(_)
            | Self::PullSays(_) => true,
            Self::UserWrote
            | Self::Settled(_)
            | Self::SettledForDone
            | Self::LeftDone
            | Self::TitleMarked(_) => false,
        }
    }
}

/// What an event did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing worth storing.
    Same,
    /// The thread was deleted, and the card has no agent any more.
    Gone,
    Changed(Box<CardAgent>),
}

pub fn step(agent: &CardAgent, event: &Event, now: Timestamp) -> Step {
    let is_rex = agent.effective_runtime() == RuntimeKind::Rex;
    let mut new = agent.clone();
    match event {
        Event::Seen(seen) if is_rex => see_rex(&mut new, seen, now),
        Event::Seen(seen) if seen.snapshot.status == AgentStatus::Missing => return Step::Gone,
        Event::Seen(seen) => see_t3(&mut new, seen, now),
        Event::Exited { block, code } if takes_pane_event(agent, block) => {
            stop_waiting(&mut new);
            if *code == 0 {
                finish(&mut new, now);
            } else {
                new.status = AgentStatus::Failed;
                new.failure = Some(format!("Rex agent exited with status {code}."));
                new.failed_at = Some(now);
            }
        }
        Event::PaneClosed(block) if takes_pane_event(agent, block) => {
            // One that ended keeps how it ended: Rex closes the pane of a program that is done.
            if agent.status.is_active() || agent.status == AgentStatus::Waiting {
                new.status = AgentStatus::Missing;
                stop_waiting(&mut new);
            }
        }
        Event::Exited { .. } | Event::PaneClosed(_) => {}
        // T3 says so itself in a moment.
        Event::UserWrote if !is_rex => {}
        Event::UserWrote => {
            new.status = AgentStatus::Running;
            stop_waiting(&mut new);
            new.failure = None;
            new.failed_at = None;
            new.turn_dismissed = false;
            new.updated_at = Some(now);
        }
        Event::Settled(settled) => new.settled = *settled,
        Event::SettledForDone => {
            new.settled = true;
            new.done_settle_handled = true;
        }
        Event::LeftDone => new.done_settle_handled = false,
        Event::TitleMarked(title) => {
            new.title_prefixed = Some(true);
            if title.is_some() {
                new.thread_title.clone_from(title);
            }
        }
        Event::PullsFound(found) => {
            for pull in found {
                if new.pull_requests.iter().all(|known| known.url != pull.url) {
                    new.pull_requests.push(pull.clone());
                }
            }
        }
        // T3 looks after the pull requests of its own threads.
        Event::PullSays(_) if !is_rex => {}
        Event::PullSays(said) => {
            for pull in new.pull_requests.iter_mut().filter(|p| p.url == said.url) {
                pull.state = Some(said.state);
            }
        }
    }
    if new == *agent || only_time_moved(agent, &new) {
        Step::Same
    } else {
        Step::Changed(Box::new(new))
    }
}

/// Only the update time moved, and not far. A running thread's does with every look, which isn't worth a write.
fn only_time_moved(old: &CardAgent, new: &CardAgent) -> bool {
    let (Some(before), Some(after)) = (old.updated_at, new.updated_at) else {
        return false;
    };
    let moved = if after > before {
        after.since(before)
    } else {
        before.since(after)
    };
    let mut same = new.clone();
    same.updated_at = old.updated_at;
    moved < UPDATE_TIME_SLACK && same == *old
}

/// The event is about the pane the agent is in, which Clawban hasn't let go of.
fn takes_pane_event(agent: &CardAgent, block: &RexBlockId) -> bool {
    agent.effective_runtime() == RuntimeKind::Rex
        && !agent.settled
        && agent.rex.as_ref().is_none_or(|rex| rex.block_id == *block)
}

/// Whether an event about this pane would be taken. A stale one must not disturb a look at the pane that came after.
pub fn is_about(agent: &CardAgent, event: &Event) -> bool {
    match event {
        Event::Exited { block, .. } | Event::PaneClosed(block) => takes_pane_event(agent, block),
        _ => true,
    }
}

fn stop_waiting(agent: &mut CardAgent) {
    agent.pending_request_count = 0;
    agent.waiting_request = None;
    agent.waiting_kind = None;
    agent.background_work = None;
}

fn finish(agent: &mut CardAgent, at: Timestamp) {
    if agent.status != AgentStatus::Completed {
        agent.last_finished_at = Some(at);
    }
    agent.status = AgentStatus::Completed;
    agent.failure = None;
    agent.failed_at = None;
}

/// Takes over what both runtimes say alike.
fn take_details(agent: &mut CardAgent, seen: &AgentSnapshot) {
    let keep = |new: &Option<String>, old: &mut Option<String>| {
        if new.is_some() {
            old.clone_from(new);
        }
    };
    keep(&seen.link, &mut agent.link);
    keep(&seen.branch, &mut agent.branch);
    keep(&seen.worktree_path, &mut agent.worktree_path);
    keep(&seen.last_message, &mut agent.last_message);
    if let Some(pulls) = &seen.pull_requests {
        agent.pull_requests.clone_from(pulls);
    }
    if let Some(settled) = seen.settled {
        agent.settled = settled;
    }
    if agent.is_working() || agent.needs_input() {
        agent.turn_dismissed = false;
    }
}

/// Takes over the status and what the agent waits on.
fn take_status(agent: &mut CardAgent, seen: &AgentSnapshot) {
    agent.status = seen.status;
    agent.pending_request_count = seen.pending_request_count;
    agent.waiting_request.clone_from(&seen.waiting_request);
    agent.waiting_kind = seen.waiting_kind.filter(|_| seen.waiting_request.is_some());
    let work = seen.background_work.clone();
    // A thread is only held for background work once its run ended.
    agent.background_work = work.filter(|_| !seen.status.is_active());
}

fn see_t3(agent: &mut CardAgent, sighting: &Sighting, now: Timestamp) {
    let seen = &sighting.snapshot;
    take_status(agent, seen);
    agent.updated_at = seen.updated_at;
    if let Some(thread_title) = &seen.title {
        agent.thread_title = Some(thread_title.clone());
        if agent.title_prefixed == Some(false) {
            let first = || title::stripped(thread_title).to_owned();
            agent.title_baseline.get_or_insert_with(first);
            // Somebody marked it by hand: nothing is left to do.
            if title::is_prefixed(thread_title) {
                agent.title_prefixed = Some(true);
            }
        }
    }
    if seen.status == AgentStatus::Failed {
        let why = sighting.failure.clone().unwrap_or_else(|| FailureSeen {
            text: clawban_domain::card::needs_you::GENERIC_FAILURE.to_owned(),
            at: None,
        });
        let at = why.at.or(agent.failed_at).or(seen.updated_at);
        agent.failure = Some(why.text);
        agent.failed_at = Some(at.unwrap_or(now));
    } else {
        agent.failure = None;
        agent.failed_at = None;
    }
    take_details(agent, seen);
}

/// How an agent in Rex ended stays as it is until a new turn begins: the hook's file can be older than the end, and
/// the pane closes after it.
fn keeps_its_end(agent: &CardAgent, sighting: &Sighting) -> bool {
    let seen = &sighting.snapshot;
    let block = |rex: &Option<clawban_domain::agent_runtime::RexAgentRef>| {
        rex.as_ref().map(|rex| rex.block_id.clone())
    };
    let is_same_pane = block(&seen.rex).is_none_or(|id| Some(id) == block(&agent.rex));
    if !is_same_pane {
        return false;
    }
    let goes_on = matches!(seen.status, AgentStatus::Running | AgentStatus::Waiting);
    let is_after =
        |a: Option<Timestamp>, b: Option<Timestamp>| matches!((a, b), (Some(a), Some(b)) if a > b);
    match agent.status {
        AgentStatus::Failed => seen.status != AgentStatus::Failed,
        AgentStatus::Completed => {
            let is_next_turn = !sighting.has_exited
                && goes_on
                && is_after(seen.updated_at, agent.last_finished_at);
            !is_next_turn && !matches!(seen.status, AgentStatus::Completed | AgentStatus::Failed)
        }
        // The user wrote just now, and the hook still speaks of the turn before.
        AgentStatus::Running => {
            !sighting.has_exited
                && seen.status == AgentStatus::Completed
                && seen.updated_at.is_some()
                && agent.updated_at.is_some()
                && !is_after(seen.updated_at, agent.updated_at)
        }
        _ => false,
    }
}

fn see_rex(agent: &mut CardAgent, sighting: &Sighting, now: Timestamp) {
    if agent.settled {
        return;
    }
    let seen = &sighting.snapshot;
    if keeps_its_end(agent, sighting) {
        // Only the details are news.
    } else if seen.status == AgentStatus::Missing {
        // The branch, the worktree and the pull requests outlive the pane.
        agent.status = AgentStatus::Missing;
        stop_waiting(agent);
    } else {
        if seen.status == AgentStatus::Completed {
            finish(agent, seen.last_finished_at.unwrap_or(now));
        }
        take_status(agent, seen);
        if seen.status == AgentStatus::Failed {
            let why = seen.failure.clone().or_else(|| agent.failure.take());
            let at = seen.failed_at.or(agent.failed_at).or(seen.updated_at);
            agent.failure = Some(why.unwrap_or_else(|| REX_FAILED.to_owned()));
            agent.failed_at = Some(at.unwrap_or(now));
        } else {
            agent.failure = None;
            agent.failed_at = None;
        }
    }
    take_details(agent, seen);
    agent.updated_at = seen.updated_at.or(agent.updated_at);
    if let Some(rex) = &seen.rex {
        agent.rex = Some(rex.clone());
    }
}

/// `new` failed, and nobody has been told of that failure. One stored without its reason, by an old version, is not
/// news.
pub fn is_new_failure(old: &CardAgent, new: &CardAgent) -> bool {
    let is_old_record = old.status == AgentStatus::Failed && old.failure.is_none();
    new.status == AgentStatus::Failed
        && !is_old_record
        && (old.failure.is_none() || new.failed_at != old.failed_at)
}

/// The links of pull requests `new` has and `old` hadn't, or had in another state.
pub fn new_pulls(old: &CardAgent, new: &CardAgent) -> Vec<String> {
    let is_new = |pull: &&PullRequestRef| !old.pull_requests.contains(pull);
    let pulls = new.pull_requests.iter().filter(is_new);
    pulls.map(|pull| pull.url.clone()).collect()
}
