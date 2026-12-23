//! What coordinators and the user hear about the cards' agents: which changes are news, who is told, and the words.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::agent_runtime::RuntimeKind;
use crate::board::link::DeepLink;
use crate::board::{Board, BoardContext};
use crate::card::Card;
use crate::card::agent::{AgentStatus, CardAgent, RequestKind};
use crate::chat::fence::Fence;
use crate::chat::text::one_line;
use crate::ids::{CardId, ThreadId};
use crate::pr::watch::PrWatchSnapshot;
use crate::pr::{PrChecks, PrDetails, PrMergeable, PrReview, PrState, PullRequestRef};
use crate::time::Timestamp;

/// A change on a card that its coordinator should hear about.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CardEvent {
    NeedsInput {
        last_message: Option<String>,
    },
    /// The user answered the agent's question in its runtime, with their reply when it could be read.
    Answered(Option<String>),
    PrOpened(PullRequestRef),
    PrMerged(PullRequestRef),
    Completed {
        last_message: Option<String>,
    },
    Stopped(AgentStatus),
    /// The run failed: the runtime's error and what to do about it.
    Failed {
        message: String,
        fix: String,
    },
    /// A pull request's checks went green and it's ready for someone to review.
    PrReady {
        pr: PullRequestRef,
        title: Option<String>,
    },
    PrChecksFailing {
        pr: PullRequestRef,
        title: Option<String>,
    },
    /// GitHub reports a change on a pull request its agent isn't watching.
    PrChanged {
        pr: PullRequestRef,
        title: Option<String>,
        change: PrChange,
    },
    /// The user messaged the agent themselves. `via` is where: "T3", "Clawban".
    UserMessaged {
        text: String,
        via: String,
    },
}

/// A change on a pull request that only its agent's own watch would otherwise see.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrChange {
    Approved,
    ChangesRequested,
    Queued,
    Closed,
    /// Approved, checks passing, no conflicts: someone can merge it now.
    ReadyToMerge,
}

/// What changed between two looks at a pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrChangeSet {
    pub merged: bool,
    pub changes: Vec<PrChange>,
}

impl PrChange {
    /// What changed between two looks. Nothing on the first: state that already existed isn't news.
    pub fn between(old: Option<&PrDetails>, new: &PrDetails) -> PrChangeSet {
        let Some(old) = old else {
            return PrChangeSet::default();
        };
        match new.state {
            PrState::Merged => PrChangeSet {
                merged: old.state != PrState::Merged,
                changes: Vec::new(),
            },
            PrState::Closed if old.state == PrState::Open => PrChangeSet {
                merged: false,
                changes: vec![Self::Closed],
            },
            PrState::Closed => PrChangeSet::default(),
            PrState::Open => PrChangeSet {
                merged: false,
                changes: Self::while_open(old, new),
            },
        }
    }

    fn while_open(old: &PrDetails, new: &PrDetails) -> Vec<Self> {
        let became = |review| new.review == review && old.review != review;
        // A mergeability GitHub hasn't worked out yet waits for the next look.
        let is_ready = |d: &PrDetails| {
            d.review == PrReview::Approved
                && d.mergeable == PrMergeable::Mergeable
                && PrWatchSnapshot::from(d).is_ready_to_merge()
        };
        let became_ready = is_ready(new) && !is_ready(old);
        [
            // "Ready to merge" covers the approval.
            (became(PrReview::Approved) && !became_ready, Self::Approved),
            (became(PrReview::ChangesRequested), Self::ChangesRequested),
            (new.in_merge_queue && !old.in_merge_queue, Self::Queued),
            (became_ready, Self::ReadyToMerge),
        ]
        .into_iter()
        .filter_map(|(is, change)| is.then_some(change))
        .collect()
    }
}

/// Whether the agent's own thread is watching pull request `number`, as in "Watching PR #12".
pub fn is_watched(number: u64, by: &CardAgent) -> bool {
    let needle = format!("#{number}");
    by.background_work
        .as_ref()
        .filter(|label| label.starts_with("Watching PR"))
        .is_some_and(|label| {
            label.match_indices(&needle).any(|(at, _)| {
                !label[at + needle.len()..].starts_with(|c: char| c.is_ascii_digit())
            })
        })
}

/// What a change in a pull request means for the card's agent and its coordinator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrTransition {
    Ready,
    ChecksFailing,
}

impl PrTransition {
    /// Open, not a draft, checks passing, and still waiting for a review.
    pub fn is_ready(d: &PrDetails) -> bool {
        d.state == PrState::Open
            && !d.is_draft
            && d.checks == PrChecks::Passing
            && matches!(d.review, PrReview::ReviewRequired | PrReview::None)
    }

    /// `old` is `None` the first time it's fetched. With `baseline` that look only records state; without it, the pull
    /// request is new and counts as a change from nothing.
    pub fn between(old: Option<&PrDetails>, new: &PrDetails, baseline: bool) -> Option<Self> {
        if old.is_none() && baseline {
            return None;
        }
        if Self::is_ready(new) && !old.is_some_and(Self::is_ready) {
            return Some(Self::Ready);
        }
        let is_failing = |d: &PrDetails| d.checks == PrChecks::Failing;
        let began_failing =
            new.state == PrState::Open && is_failing(new) && !old.is_some_and(is_failing);
        began_failing.then_some(Self::ChecksFailing)
    }
}

/// What makes a report the same news as an earlier one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Told {
    Input {
        message: String,
        request: Option<String>,
        at: Option<Timestamp>,
    },
    Answered {
        question: Option<String>,
    },
    Merged(u64),
    Opened(u64),
    Stopped(AgentStatus, String),
    Completed(String),
}

/// Decides which agent changes are news.
///
/// - The first sight of a card or of a new thread on it only sets a baseline.
/// - "Finished" is news when the run ends, even if the runtime then holds the thread for background work; that work
///   ending isn't. "PR opened" waits for it to end.
/// - Each change is reported once per thread, so a second question is news and a repeat of the first isn't.
#[derive(Clone, Debug, Default)]
pub struct AgentWatch {
    last_seen: HashMap<CardId, CardAgent>,
    told: HashMap<CardId, HashSet<(ThreadId, Told)>>,
    /// Pull requests opened while the agent was held for background work, by number.
    held_opened: HashMap<CardId, BTreeSet<u64>>,
}

impl AgentWatch {
    /// Records a starting point without reporting anything, such as an agent Clawban just started.
    pub fn set_baseline(&mut self, card: CardId, agent: CardAgent) {
        self.last_seen.insert(card, agent);
    }

    /// The agent as last seen.
    pub fn last_seen(&self, card: CardId) -> Option<&CardAgent> {
        self.last_seen.get(&card)
    }

    /// Claims reporting that a pull request merged, shared with [`Self::observe`] so a merge the runtime and GitHub
    /// both report is told once. False when it was already told.
    pub fn claim_merged(&mut self, card: CardId, thread: &ThreadId, number: u64) -> bool {
        self.told
            .entry(card)
            .or_default()
            .insert((thread.clone(), Told::Merged(number)))
    }

    /// The cards something is known of.
    pub fn cards(&self) -> impl Iterator<Item = CardId> {
        self.last_seen.keys().chain(self.told.keys()).copied()
    }

    /// Forgets the card.
    pub fn forget(&mut self, card: CardId) {
        self.last_seen.remove(&card);
        self.held_opened.remove(&card);
        self.told.remove(&card);
    }

    /// Takes the card's latest agent state and returns what to report, often nothing.
    pub fn observe(&mut self, card: CardId, new: &CardAgent) -> Vec<CardEvent> {
        let old = self
            .last_seen
            .insert(card, new.clone())
            .filter(|old| old.thread_id == new.thread_id);
        let Some(old) = old else {
            self.held_opened.remove(&card);
            return Vec::new();
        };
        let mut candidates: Vec<_> = request_change(&old, new).into_iter().collect();
        candidates.extend(self.pr_changes(card, &old, new));
        candidates.extend(run_end(&old, new));
        let told = self.told.entry(card).or_default();
        let mut news = |key| told.insert((new.thread_id.clone(), key));
        candidates
            .into_iter()
            .filter_map(|(event, key)| news(key).then_some(event))
            .collect()
    }

    fn pr_changes(
        &mut self,
        card: CardId,
        old: &CardAgent,
        new: &CardAgent,
    ) -> Vec<(CardEvent, Told)> {
        let is_holding = new.is_background_working();
        let held = self.held_opened.get(&card).cloned().unwrap_or_default();
        if !is_holding {
            self.held_opened.remove(&card);
        }
        let mut out = Vec::new();
        for pr in &new.pull_requests {
            let before = old.pull_requests.iter().find(|p| p.number == pr.number);
            match pr.state {
                Some(PrState::Merged)
                    if before.is_none_or(|b| b.state != Some(PrState::Merged)) =>
                {
                    out.push((CardEvent::PrMerged(pr.clone()), Told::Merged(pr.number)));
                }
                Some(PrState::Open) if before.is_none() || held.contains(&pr.number) => {
                    if is_holding {
                        self.held_opened.entry(card).or_default().insert(pr.number);
                    } else {
                        out.push((CardEvent::PrOpened(pr.clone()), Told::Opened(pr.number)));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// A question asked or answered. Only a request to the user counts: a run "waiting" on CI is a status.
fn request_change(old: &CardAgent, new: &CardAgent) -> Option<(CardEvent, Told)> {
    match (old.awaits_user(), new.awaits_user()) {
        (false, true) => {
            let message = new.last_message.clone().unwrap_or_default();
            // Rex repeats its message between requests, so the request and its time tell them apart.
            let key = match new.effective_runtime() {
                RuntimeKind::Rex => Told::Input {
                    message,
                    request: new.waiting_request.clone(),
                    at: new.updated_at,
                },
                RuntimeKind::T3 => Told::Input {
                    message,
                    request: None,
                    at: None,
                },
            };
            Some((
                CardEvent::NeedsInput {
                    last_message: new.last_message.clone(),
                },
                key,
            ))
        }
        (true, false) if !matches!(new.status, AgentStatus::Failed | AgentStatus::Missing) => {
            Some((
                CardEvent::Answered(None),
                Told::Answered {
                    question: old.last_message.clone(),
                },
            ))
        }
        _ => None,
    }
}

/// The run stopped or finished. Failures are reported by the store, with their reason.
fn run_end(old: &CardAgent, new: &CardAgent) -> Option<(CardEvent, Told)> {
    let message = new.last_message.clone().unwrap_or_default();
    if new.status.is_finished_badly()
        && !old.status.is_finished_badly()
        && new.status != AgentStatus::Failed
    {
        return Some((
            CardEvent::Stopped(new.status),
            Told::Stopped(new.status, message),
        ));
    }
    // A run paused on CI or subagents was still live, so its ending is told too.
    let was_live = old.status.is_active() || old.is_waiting_on_work();
    let is_done =
        matches!(new.status, AgentStatus::Completed | AgentStatus::Idle) && !new.awaits_user();
    (was_live && is_done).then(|| {
        (
            CardEvent::Completed {
                last_message: new.last_message.clone(),
            },
            Told::Completed(message),
        )
    })
}

fn quoted(text: &str, limit: usize, fence: Option<&Fence>) -> String {
    let text = one_line(text, limit);
    fence.map_or_else(
        || format!(" — \"{text}\""),
        |f| format!(" — {}", f.inline(&text)),
    )
}

fn quoted_reply(text: Option<&String>, limit: usize, fence: Option<&Fence>) -> String {
    text.map_or_else(String::new, |t| quoted(t, limit, fence))
}

fn pr_name(pr: &PullRequestRef, title: Option<&String>) -> String {
    let title = title
        .filter(|t| !t.is_empty())
        .map_or_else(String::new, |t| format!(" \"{}\"", one_line(t, 100)));
    format!("PR #{}{title}", pr.number)
}

/// The event in words. With a `fence`, what the agent wrote is marked as data.
pub fn describe(event: &CardEvent, runtime: RuntimeKind, fence: Option<&Fence>) -> String {
    match event {
        CardEvent::NeedsInput { last_message } => {
            let said = quoted_reply(last_message.as_ref(), 300, fence);
            match runtime {
                RuntimeKind::Rex => format!(
                    "agent needs your input{said}. This is the user's to answer in Rex: do not answer it or message the \
                     agent; tell the user it is waiting"
                ),
                RuntimeKind::T3 => format!(
                    "agent needs your input{said}. If it asked the user a question, ask them it here with your question \
                     tool (`clawban_read_agent` shows the exact questions and options), then pass on exactly what they \
                     answer with `clawban_answer_agent`; never answer it yourself, and don't send them to T3. An approval \
                     or a secret is theirs alone: tell them to use the card's Answer button in Clawban"
                ),
            }
        }
        CardEvent::Answered(reply) => format!(
            "the user answered the agent's question{}. The agent has it; just note it, don't repeat it to the agent",
            quoted_reply(reply.as_ref(), 600, None)
        ),
        CardEvent::PrOpened(pr) => format!("agent opened PR #{} {}", pr.number, pr.url),
        CardEvent::PrMerged(pr) => format!("PR #{} was merged", pr.number),
        CardEvent::Completed { last_message } => format!(
            "agent finished{}. Its run has ended, so it is doing nothing until someone messages it. Read it \
             (`clawban_read_agent`) before deciding: the quote may be cut. If it ends with a plan, a proposal or questions \
             for the user, it is waiting on them: bring it to them as an Inbox item whose summary is the one concrete thing \
             they do next (\"Run terraform apply in monitoring/\"), since that line is what their \"Your Turn\" list shows. \
             If it stopped partway, saying what it would do next, send it on with `clawban_send_to_agent`. Otherwise move \
             the plan on",
            quoted_reply(last_message.as_ref(), 1500, fence)
        ),
        CardEvent::Stopped(AgentStatus::Missing) => "agent's thread is missing".to_owned(),
        CardEvent::Stopped(status) => format!("agent stopped ({})", status.as_str()),
        CardEvent::Failed { message, fix } => {
            let fix = fix.strip_suffix('.').unwrap_or(fix);
            format!(
                "agent failed{}. Suggested fix: {fix}",
                quoted(message, 600, fence)
            )
        }
        CardEvent::PrReady { pr, title } => format!(
            "{} is green and ready for review: {}. Clawban has already told the user, so don't notify them about it again. \
             Look it over (`clawban_read_agent`), make sure the board and canvas show it, and carry on with the next ready \
             card",
            pr_name(pr, title.as_ref()),
            pr.url
        ),
        CardEvent::PrChecksFailing { pr, title } => format!(
            "{} has failing checks: {}. If its agent is still working it may already be on it (`clawban_read_agent`); if it \
             has finished or stalled, send it feedback to fix the checks. Ask the user only if the failure is theirs to \
             decide",
            pr_name(pr, title.as_ref()),
            pr.url
        ),
        CardEvent::PrChanged { pr, title, change } => describe_change(pr, title.as_ref(), *change),
        CardEvent::UserMessaged { text, via } => format!(
            "the user messaged the agent directly (in {via}, not through you) — \"{}\". Take it as their direction for this \
             card: update the card, plan and canvas so you aren't working against it, and don't repeat it to the agent",
            one_line(text, 600)
        ),
    }
}

fn describe_change(pr: &PullRequestRef, title: Option<&String>, change: PrChange) -> String {
    let (name, url) = (pr_name(pr, title), &pr.url);
    match change {
        PrChange::Approved => format!(
            "{name} was approved: {url}. Its agent isn't watching the PR, so nothing will act on this unless you do: work \
             out the next step (merge if the plan says so and it's not the user's call, or bring it to the user when merging \
             is theirs) and update the board and canvas"
        ),
        PrChange::ChangesRequested => format!(
            "a reviewer requested changes on {name}: {url}. Its agent isn't watching the PR: read the review (`gh pr view {} \
             --comments`), then send the agent the feedback to address (`clawban_send_to_agent`); bring it to the user only \
             if the review needs their judgment",
            pr.number
        ),
        PrChange::Queued => {
            format!("{name} entered the merge queue: {url}. Just note it on the board and canvas")
        }
        PrChange::ReadyToMerge => format!(
            "{name} is approved with checks passing and no conflicts: ready to merge: {url}. Its agent isn't watching the \
             PR, so nothing will act on this unless you do: merge it if the plan says so and it's not the user's call, \
             otherwise bring it to the user, and update the board and canvas"
        ),
        PrChange::Closed => format!(
            "{name} was closed without merging: {url}. Its agent isn't watching it. Find out whether that was intended (the \
             PR's comments, the agent); if it's unclear, bring it to the user, and update the card"
        ),
    }
}

impl CardEvent {
    /// It ends a run that someone who messaged the agent waits on.
    pub const fn ends_wait_for_reply(&self) -> bool {
        matches!(
            self,
            Self::Completed { .. }
                | Self::NeedsInput { .. }
                | Self::Stopped(_)
                | Self::Failed { .. }
        )
    }
}

/// For the thread that messaged the agent while its events go elsewhere: the run that followed has ended. `None` for
/// events that don't end it, and for a question, which already goes to the thread that talks with the user.
pub fn reply_for_asker(event: &CardEvent, fence: Option<&Fence>) -> Option<String> {
    match event {
        CardEvent::Completed { last_message } => Some(format!(
            "agent answered the message you sent it{}. You asked it, so bring the answer to the user: read it in full first \
             (`clawban_read_agent`; the quote may be cut). If it's still on an earlier task and hasn't got to your message, \
             say so and wait for the next one. The board's events still go to the minion, which handles the board side",
            quoted_reply(last_message.as_ref(), 1500, fence)
        )),
        CardEvent::Stopped(_) | CardEvent::Failed { .. } => Some(format!(
            "{}. You were waiting on its answer to the message you sent it: tell the user it didn't answer, and send it on \
             again if it should retry",
            describe(event, RuntimeKind::T3, fence)
        )),
        _ => None,
    }
}

/// Added to the events thread's line when the asker has been given the agent's answer.
pub const ASKER_HAS_THE_REPLY: &str = " The captain sent this agent that message and has been given its answer to pass to \
     the user: don't put it in the Inbox; update the board and canvas if it changes anything";

/// One line about a card: `[Clawban] PLA-1 "Title": <text>. Card: clawban://card/<id>.`
pub fn line(card: &Card, text: &str) -> String {
    let id = card
        .linear_issue()
        .map_or_else(String::new, |l| format!("{} ", l.identifier));
    format!(
        "[Clawban] {id}\"{}\": {text}. Card: {}.",
        one_line(&card.title, 60),
        DeepLink::Card(card.id)
    )
}

/// [`line`] for an event on the card's agent.
pub fn event_line(card: &Card, event: &CardEvent, fence: Option<&Fence>) -> String {
    let runtime = card
        .agent
        .as_ref()
        .map_or(RuntimeKind::T3, CardAgent::effective_runtime);
    line(card, &describe(event, runtime, fence))
}

/// The thread that hears about the card's agent: the mate of the open mission it's a stage of, else the board's minion,
/// else its captain. `None` when there is none, coordinators aren't told on this board, it is completed, the agent is
/// a coordinator itself, or the card is hands-off.
pub fn events_thread<'a>(card: &Card, on: BoardContext<'a>) -> Option<&'a ThreadId> {
    let board = on.board;
    let agent = card.agent.as_ref()?;
    if card.hands_off
        || !board.notify_captain
        || board.is_completed()
        || on.is_coordinator(&agent.thread_id)
    {
        return None;
    }
    let own = on.mission_mate_for(card).map(|m| &m.thread);
    let minion = board.minion.as_ref().map(|m| &m.thread);
    let captain = board.captain.as_ref().map(|c| &c.thread);
    own.or(minion).or(captain).map(|t| &t.thread_id)
}

/// The thread that talks with the user about the card: its mission's mate, else the captain.
pub fn talker_thread<'a>(card: &Card, on: BoardContext<'a>) -> Option<&'a ThreadId> {
    let own = on.mission_mate_for(card).map(|m| &m.thread);
    own.or(on.board.captain.as_ref().map(|c| &c.thread))
        .map(|t| &t.thread_id)
}

/// A macOS notification about a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserNotice {
    pub title: String,
    pub body: Option<String>,
}

/// A pull request turned green and ready for review: told for every card, hands-off included.
pub fn ready_notice(card: &Card, pr: &PullRequestRef, title: Option<&str>) -> UserNotice {
    let title = title
        .filter(|t| !t.is_empty())
        .map_or_else(String::new, |t| format!(" {}", one_line(t, 80)));
    UserNotice {
        title: "PR ready for review".to_owned(),
        body: Some(format!("{} — #{}{title}", card.label(), pr.number)),
    }
}

/// What the user is notified about after one look at an agent, on every card. Only an open request interrupts them:
/// finished runs, pull requests and failures stay on the board.
pub fn user_notices(events: &[CardEvent], agent: &CardAgent) -> Vec<UserNotice> {
    let is_asking = match agent.effective_runtime() {
        RuntimeKind::Rex => agent.status == AgentStatus::Waiting,
        RuntimeKind::T3 => agent.awaits_user(),
    };
    let asks = events
        .iter()
        .filter(|e| is_asking && matches!(e, CardEvent::NeedsInput { .. }));
    asks.map(|_| UserNotice {
        title: input_title(agent.waiting_kind).to_owned(),
        body: agent.waiting_request.as_ref().map(|r| one_line(r, 120)),
    })
    .collect()
}

/// The notification's title for what the agent waits on.
pub const fn input_title(kind: Option<RequestKind>) -> &'static str {
    match kind {
        Some(RequestKind::Approval) => "Agent needs your approval",
        Some(RequestKind::Question) => "Agent has a question",
        Some(RequestKind::Secret) => "Agent needs a secret",
        Some(RequestKind::Link) | None => "Agent needs your input",
    }
}

const REPLY_HINT: &str = "Read more with clawban_read_agent; use clawban_send_to_agent only for feedback. An agent's question \
     to the user goes to the user (your question tool), and their answer back with clawban_answer_agent: never answer it \
     yourself. Move the plan forward yourself; ask the user (clawban_notify_user) only when you're unsure.";

/// How the coordinator that asks should work, repeated in every board status so older threads follow it too.
pub fn reminder(board: &Board, caller: Option<&ThreadId>) -> &'static str {
    match &board.minion {
        None => include_str!("report/captain_reminder.md"),
        Some(minion) if caller == Some(&minion.thread.thread_id) => {
            include_str!("report/minion_reminder.md")
        }
        Some(_) => include_str!("report/captain_with_minion_reminder.md"),
    }
}

/// One message from the lines that built up, with a notice for each fence used in them.
pub fn message(lines: &[String]) -> String {
    let notices: Vec<_> = Fence::found_in(lines)
        .iter()
        .map(Fence::instruction)
        .collect();
    match lines {
        [one] => [format!("{one} {REPLY_HINT}")]
            .into_iter()
            .chain(notices)
            .collect::<Vec<_>>()
            .join("\n"),
        many => many
            .iter()
            .cloned()
            .chain(notices)
            .chain([REPLY_HINT.to_owned()])
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// The pull requests already announced as ready for review. A fix that turns the checks green again is the same news;
/// a reviewer requesting changes, or the pull request closing, makes the next time news again.
#[derive(Clone, Debug, Default)]
pub struct ReadyAnnouncements {
    told: HashSet<String>,
}

impl ReadyAnnouncements {
    /// True the first time `url` is announced.
    pub fn claim(&mut self, url: &str) -> bool {
        self.told.insert(url.to_owned())
    }

    /// The pull requests that were announced.
    pub fn told(&self) -> impl Iterator<Item = &str> {
        self.told.iter().map(String::as_str)
    }

    /// Forgets the pull request.
    pub fn forget(&mut self, url: &str) {
        self.told.remove(url);
    }

    /// Takes every look at a pull request.
    pub fn saw(&mut self, details: &PrDetails) {
        if details.review == PrReview::ChangesRequested || details.state != PrState::Open {
            self.told.remove(&details.url);
        }
    }
}
