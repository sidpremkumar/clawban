//! Keeps the boards current: looks at agents and pull requests, stores how they are doing, and moves cards, settles
//! threads and labels pull requests as the rules in [`crate::automation`] say.
//!
//! A [`Monitor`] sees with [`Eyes`](eyes::Eyes) and acts through the [`Outbound`] gate. What it finds goes through the
//! machine in [`agent`], and the result into the workspace in one step. Its calls block, so they are made from
//! background threads; any number of them at once is fine.

pub mod acts;
pub mod agent;
pub mod eyes;
#[cfg(test)]
pub(crate) mod fakes;
pub mod flights;
mod pulls;
pub mod real_eyes;
pub mod schedule;
pub mod start;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind};
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::refresh;
use clawban_domain::card::title::followed_title;
use clawban_domain::coordinator::report::CardEvent;
use clawban_domain::ids::{BoardId, CardId, InboxItemId, RexBlockId, ThreadId};
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::github::GhError;
use clawban_integrations::rex::telemetry::RexEvent;
use clawban_integrations::t3::db::runs::{RunSignature, needs_refresh};
use clawban_store::seed::Seed;
use clawban_store::workspace::Workspace;

use crate::automation::labels::Labelling;
use crate::automation::settle::Attempts;
use crate::automation::{guard, moves};
use crate::command::{CardCommand, CardField, Command};
use crate::engine::Engine;
use crate::events::{Change, Errand};
use crate::notify::{Herald, Tools};
use crate::outbound::{Attempt, Outbound};
use crate::outbox::Mail;
use agent::{Event, Sighting, Step};
use eyes::Eyes;
use flights::{Flights, Ticket};
use start::Starts;

/// How many agents are looked at together.
const CHUNK: usize = 8;
/// How often what is known of things that are gone is let go of.
const TIDY_EVERY: Span = Span::minutes(10);

/// Whether something outside answered the last time, and `E`, why not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reach<E = String> {
    #[default]
    NotAsked,
    Answers,
    /// For a runtime, in its own words.
    Silent(E),
}

/// How it goes with the runtimes and GitHub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub t3: Reach,
    pub rex: Reach,
    /// Silent while nothing can be read at all: `gh` is missing or signed out, or the rate limit is used up. One read
    /// that failed is tried again and not told here.
    pub github: Reach<GhError>,
}

/// Whether the board that came to the front is being refreshed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Activation {
    Idle { last: Option<Timestamp> },
    Refreshing,
}

/// What the monitor remembers between two rounds. None of it is saved: after a launch it starts over.
struct Desk {
    runs: HashMap<ThreadId, RunSignature>,
    /// T3 has written nothing since then, and a look that began later knows everything. `None` when that isn't known, or
    /// a look failed.
    t3_quiet_since: Option<Timestamp>,
    activation: Activation,
    settling: HashMap<CardId, Attempts>,
    /// Hands-off cards in Done that `moves.log` has a line about.
    left_alone: HashSet<CardId>,
    labelling: Labelling,
    /// When each folder's branches were last looked up on GitHub.
    searched: HashMap<String, Timestamp>,
    /// When threads that wait for their title were last given it.
    renamed: HashMap<CardId, Attempt>,
    tidied_at: Option<Timestamp>,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            runs: HashMap::new(),
            t3_quiet_since: None,
            activation: Activation::Idle { last: None },
            settling: HashMap::new(),
            left_alone: HashSet::new(),
            labelling: Labelling::default(),
            searched: HashMap::new(),
            renamed: HashMap::new(),
            tidied_at: None,
        }
    }
}

/// An agent that isn't what it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub card: CardId,
    pub old: CardAgent,
    /// `None` when its thread was deleted.
    pub new: Option<CardAgent>,
    /// What of it is news.
    pub events: Vec<CardEvent>,
}

/// What an event does to one card.
struct Plan {
    commands: Vec<Command>,
    progress: Option<Progress>,
    log: Vec<String>,
}

pub struct Monitor {
    engine: Engine,
    out: Outbound,
    mail: Arc<Mail>,
    eyes: Arc<dyn Eyes>,
    health: Arc<Mutex<Health>>,
    herald: Herald,
    flights: Flights,
    starts: Starts,
    desk: Mutex<Desk>,
}

impl Monitor {
    pub fn new(tools: Tools) -> Self {
        Self {
            engine: tools.engine.clone(),
            out: tools.out.clone(),
            mail: tools.mail.clone(),
            eyes: tools.eyes.clone(),
            health: tools.health.clone(),
            herald: Herald::new(tools),
            flights: Flights::default(),
            starts: Starts::default(),
            desk: Mutex::default(),
        }
    }

    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn health(&self) -> Health {
        let health = self.health.lock();
        health.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Who tells what the monitor finds.
    pub const fn herald(&self) -> &Herald {
        &self.herald
    }

    /// One round: looks at every agent whose time has come and does what follows. `is_in_front`: the user is looking at
    /// the app, so things have to be quick.
    pub fn poll(&self, is_in_front: bool) -> Vec<Progress> {
        let every = if is_in_front {
            schedule::LIVE
        } else {
            schedule::IN_BACKGROUND
        };
        let (rex, t3): (Vec<_>, Vec<_>) = {
            let view = self.engine.view();
            let agents = view.cards_with_agents();
            let agents = agents.filter_map(|card| Some((card.id, card.agent.clone()?)));
            agents.partition(|(_, agent)| agent.effective_runtime() == RuntimeKind::Rex)
        };
        let quiet_since = self.t3_quiet_since();
        let is_t3_quiet = quiet_since.is_some();
        let mut progress = self.look_at(&self.due_in_t3(&t3, every, quiet_since));
        if !t3.is_empty() && !is_t3_quiet {
            let visits = CardCommand::RecordVisits(self.eyes.visits());
            // It can't be refused.
            let _ = self.engine.apply(visits);
        }
        let due = self.due_in_rex(&rex, every);
        if !due.is_empty() {
            progress.extend(self.look_at(&due));
            progress.extend(self.search_branches(&rex));
        }
        let retries = self.desk().labelling.due(self.engine.now());
        self.label(retries);
        self.herald.announce_ready();
        self.herald.deliver_watched();
        if !is_t3_quiet {
            self.herald.report_user_messages();
        }
        self.settle_done();
        self.tidy();
        progress
    }

    /// Lets go of what is known of cards and threads that are gone, and of folders nobody looked in lately.
    fn tidy(&self) {
        let now = self.engine.now();
        // What is known now, and only then the boards: what is learned meanwhile may be of something newer than they are.
        let (mut cards, threads) = {
            let mut desk = self.desk();
            let last = desk.tidied_at;
            if last.is_some_and(|last| now.since(last) < TIDY_EVERY) {
                return;
            }
            desk.tidied_at = Some(now);
            desk.searched
                .retain(|_, last| now.since(*last) < pulls::SEARCH);
            let cards = desk.settling.keys().chain(&desk.left_alone);
            let cards = cards.chain(desk.renamed.keys()).copied();
            let cards: HashSet<_> = cards.chain(desk.labelling.cards()).collect();
            (cards, desk.runs.keys().cloned().collect::<Vec<_>>())
        };
        cards.extend(self.flights.cards());
        let view = self.engine.view();
        cards.retain(|card| view.card(*card).is_none());
        self.flights.drop_landed(&cards);
        {
            let mut desk = self.desk();
            for thread in threads {
                if view.card_with_thread(&thread).is_none() {
                    desk.runs.remove(&thread);
                }
            }
            desk.settling.retain(|card, _| !cards.contains(card));
            desk.left_alone.retain(|card| !cards.contains(card));
            desk.renamed.retain(|card, _| !cards.contains(card));
            desk.labelling.forget(&cards);
        }
        self.herald.tidy();
    }

    /// Since when T3 has written nothing, or `None` when there may be news.
    fn t3_quiet_since(&self) -> Option<Timestamp> {
        let has_news = self.eyes.has_t3_news();
        // After the question: a look that begins now sees all that was written before it.
        let now = self.engine.now();
        let mut desk = self.desk();
        let quiet = desk.t3_quiet_since.filter(|_| !has_news);
        let quiet = quiet.filter(|since| now.since(*since) < schedule::RECHECK_ALL);
        if quiet.is_none() {
            desk.t3_quiet_since = Some(now);
        }
        quiet
    }

    /// `quiet_since`: T3 has written nothing since then, so only agents nobody looked at after that are worth a look.
    fn due_in_t3(
        &self,
        agents: &[(CardId, CardAgent)],
        every: Span,
        quiet_since: Option<Timestamp>,
    ) -> Vec<CardId> {
        let now = self.engine.now();
        let can_differ = |(card, agent): &&(CardId, CardAgent)| {
            let last = self.flights.last_look(*card);
            quiet_since.is_none_or(|since| schedule::can_differ(agent, last, since, now))
        };
        let agents: Vec<_> = agents.iter().filter(can_differ).collect();
        let asks_t3 = |agent: &&(CardId, CardAgent)| agent.1.settled && agent.1.all_prs_done();
        let merged = agents.iter().copied().filter(asks_t3);
        let merged: Vec<_> = merged.map(|(_, agent)| agent.thread_id.clone()).collect();
        let unsettled = if merged.is_empty() || quiet_since.is_some() {
            HashSet::new()
        } else {
            self.eyes.unsettled(&merged)
        };
        let wants_look = |(card, agent): &&(CardId, CardAgent)| {
            let is_unsettled = unsettled.contains(&agent.thread_id);
            schedule::wants_look(agent, self.flights.last_look(*card), is_unsettled, now)
        };
        let wanted: Vec<_> = agents.into_iter().filter(wants_look).collect();
        if wanted.is_empty() {
            return Vec::new();
        }
        let threads: Vec<_> = wanted.iter().map(|(_, a)| a.thread_id.clone()).collect();
        let runs = self.eyes.latest_runs(&threads);
        let mut desk = self.desk();
        let mut is_due = |(card, agent): &&(CardId, CardAgent)| {
            let thread = &agent.thread_id;
            let (run, before) = (runs.get(thread), desk.runs.get(thread));
            let last = self.flights.last_look(*card);
            let is_due = needs_refresh(last, now, run, before, every);
            if let Some(run) = run.filter(|_| is_due) {
                desk.runs.insert(thread.clone(), run.clone());
            }
            is_due
        };
        let due = wanted.into_iter().filter(|a| is_due(a));
        due.map(|(card, _)| *card).collect()
    }

    fn due_in_rex(&self, agents: &[(CardId, CardAgent)], every: Span) -> Vec<CardId> {
        let now = self.engine.now();
        let is_due = |(card, agent): &&(CardId, CardAgent)| {
            let last = self.flights.last_look(*card);
            schedule::wants_look(agent, last, false, now)
                && last.is_none_or(|last| now.since(last) >= every)
        };
        let due = agents.iter().filter(is_due);
        due.map(|(card, _)| *card).collect()
    }

    /// Looks at some agents, except those somebody is looking at already.
    fn look_at(&self, cards: &[CardId]) -> Vec<Progress> {
        let mut progress = Vec::new();
        for chunk in cards.chunks(CHUNK) {
            let now = self.engine.now();
            let tickets = chunk.iter().filter_map(|c| self.flights.try_for(*c, now));
            progress.extend(self.look(tickets.collect()));
        }
        progress
    }

    /// Looks at one agent now, once nobody else does.
    pub fn refresh(&self, card: CardId) -> Vec<Progress> {
        let ticket = self.flights.wait_for(card, self.engine.now());
        self.look(vec![ticket])
    }

    /// The board came to the front: its agents and pull requests are read again, unless they just were.
    pub fn refresh_board(&self, board: BoardId) -> Vec<Progress> {
        let now = self.engine.now();
        {
            let mut desk = self.desk();
            let (last, is_refreshing) = match desk.activation {
                Activation::Idle { last } => (last, false),
                Activation::Refreshing => (None, true),
            };
            if !refresh::should_run(now, last, is_refreshing) {
                return Vec::new();
            }
            desk.activation = Activation::Refreshing;
        }
        let care = self.engine.care();
        let progress = care.once("a board's refresh", || self.read_board(board, now));
        self.desk().activation = Activation::Idle { last: Some(now) };
        progress.unwrap_or_default()
    }

    fn read_board(&self, board: BoardId, now: Timestamp) -> Vec<Progress> {
        let view = self.engine.view();
        let targets = refresh::agent_targets(view.all_cards().on(board));
        let mut progress = Vec::new();
        for chunk in targets.chunks(CHUNK) {
            let tickets = chunk.iter().map(|card| self.flights.wait_for(*card, now));
            progress.extend(self.look(tickets.collect()));
        }
        // The look may have found new ones.
        let view = self.engine.view();
        let cards = view.all_cards().on(board);
        let known: HashMap<_, _> = pull_urls(cards)
            .filter_map(|url| Some((url, self.eyes.pull(url)?)))
            .collect();
        let pulls = refresh::pr_targets(cards, |url| known.get(url));
        let pulls: Vec<_> = pulls.into_iter().map(str::to_owned).collect();
        progress.extend(self.read_pulls(&pulls, true));
        progress
    }

    /// Looks at the agents of some cards and stores what it sees, if nothing happened to them meanwhile.
    fn look(&self, tickets: Vec<Ticket<'_>>) -> Vec<Progress> {
        let view = self.engine.view();
        let agent = |ticket: &Ticket<'_>| {
            let agent = view.card(ticket.card)?.agent.clone()?;
            let is_over = agent.settled && agent.effective_runtime() == RuntimeKind::Rex;
            (!is_over).then_some(agent)
        };
        let looks = tickets.into_iter().filter_map(|t| Some((agent(&t)?, t)));
        let (agents, tickets): (Vec<_>, Vec<_>) = looks.unzip();
        if agents.is_empty() {
            return Vec::new();
        }
        drop(view);
        let seen = self.eyes.look_at(&agents);
        self.note_reach(&agents, &seen);
        let is_lost =
            |(ticket, seen): (&Ticket<'_>, &Result<_, _>)| seen.is_err() || !ticket.is_good();
        if tickets.iter().zip(&seen).any(is_lost) {
            // Its card doesn't have what this look found, so "nothing new" isn't enough for the next round.
            self.desk().t3_quiet_since = None;
        }
        let seen = agents.iter().zip(&tickets).zip(seen);
        let seen = seen.filter_map(|((agent, ticket), seen)| {
            let event = Event::Seen(Box::new(seen.ok()?));
            Some((agent.thread_id.clone(), ticket, event))
        });
        let seen: Vec<_> = seen.collect();
        let progress = self.carry_out(|work, seed, now| {
            let plan = |(thread, ticket, event): &(ThreadId, &Ticket<'_>, Event)| {
                let card = work.cards.get(ticket.card)?;
                let is_same = card.agent.as_ref()?.thread_id == *thread;
                (ticket.is_good() && is_same).then(|| self.plan(work, seed, card, event, now))?
            };
            seen.iter().filter_map(plan).collect()
        });
        let looked_at: Vec<_> = tickets.iter().map(|ticket| ticket.card).collect();
        drop(tickets);
        for card in looked_at {
            self.retitle_if_due(card);
        }
        self.follow_up(progress)
    }

    fn note_reach(&self, agents: &[CardAgent], seen: &[Result<Sighting, RuntimeError>]) {
        self.note_health(|health| {
            for (agent, seen) in agents.iter().zip(seen) {
                let reach = match agent.effective_runtime() {
                    RuntimeKind::T3 => &mut health.t3,
                    RuntimeKind::Rex => &mut health.rex,
                };
                *reach = match seen {
                    Ok(_) => Reach::Answers,
                    Err(why) => Reach::Silent(why.to_string()),
                };
            }
        });
    }

    /// Changes the health, and says so if it is another one now.
    fn note_health(&self, change: impl FnOnce(&mut Health)) {
        let is_news = {
            let health = self.health.lock();
            let mut health = health.unwrap_or_else(PoisonError::into_inner);
            let before = health.clone();
            change(&mut health);
            *health != before
        };
        if is_news {
            self.engine.announce(Change::HealthChanged);
        }
    }

    /// Something happened to a card's agent: stores it, and does what follows.
    fn happened(&self, card: CardId, event: &Event) -> Vec<Progress> {
        self.happened_quietly(card, event, false)
    }

    /// `interrupts`: a look under way is out of date from now on.
    fn happened_quietly(&self, card: CardId, event: &Event, interrupts: bool) -> Vec<Progress> {
        self.carry_out(|work, seed, now| {
            let card = work.cards.get(card);
            let plan = card.and_then(|card| {
                if !agent::is_about(card.agent.as_ref()?, event) {
                    return None;
                }
                if interrupts {
                    self.flights.interrupt(card.id);
                }
                self.plan(work, seed, card, event, now)
            });
            plan.into_iter().collect()
        })
    }

    /// What `event` does to `card`, all in one: its agent, its column, its title and its loop guard.
    fn plan(
        &self,
        work: &Workspace,
        seed: &mut Seed,
        card: &Card,
        event: &Event,
        now: Timestamp,
    ) -> Option<Plan> {
        let old = card.agent.as_ref()?;
        let board = work.boards.get(card.board_id)?;
        let mut new = match agent::step(old, event, now) {
            Step::Same => old.clone(),
            Step::Changed(new) => *new,
            Step::Gone => {
                self.herald.forget(card.id);
                return Some(Plan {
                    commands: vec![CardCommand::SetAgent(card.id, None).into()],
                    progress: Some(Progress {
                        card: card.id,
                        old: old.clone(),
                        new: None,
                        events: vec![],
                    }),
                    log: vec![],
                });
            }
        };
        let [a, b, c, ..] = seed.bytes();
        let id = InboxItemId::random_from([a, b, c]);
        let about_failures = match event {
            Event::Seen(_) | Event::Exited { .. } => {
                guard::count_failed_run(&mut new, card, board, id, now)
            }
            Event::PullSays(pull) => {
                let known = |url: &str| self.eyes.pull(url);
                guard::after_checks(&mut new, card, board, pull, known, id, now)
            }
            Event::UserWrote => guard::reset(&mut new, board, "Human replied in Clawban"),
            _ => None,
        };
        let mut commands = Vec::new();
        if new != *old {
            let agent = Some(Box::new(new.clone()));
            commands.push(CardCommand::SetAgent(card.id, agent).into());
        }
        commands.extend(about_failures);
        if let Event::Seen(seen) = event
            && card.title_follows_thread
        {
            let before = old.thread_title.as_deref();
            let title = followed_title(&card.title, before, seen.snapshot.title.as_deref());
            let title = title.map(|title| vec![CardField::Title(title)]);
            commands.extend(title.map(|title| CardCommand::Edit(card.id, title).into()));
        }
        // An unsettling of Clawban's own moves the card once it worked.
        let is_ours = self.flights.is_unsettling(card.id);
        let moves = moves::after(card, board, old, &new, is_ours);
        let log = moves.suppressed.clone();
        commands.extend(moves.commands(card.id));
        let mut events = if event.is_a_look() {
            self.herald.observe(card.id, &new)
        } else {
            vec![]
        };
        if agent::is_new_failure(old, &new) {
            events.push(Herald::failure(&new));
        }
        let is_news = new != *old || !events.is_empty();
        let progress = is_news.then(|| Progress {
            card: card.id,
            old: old.clone(),
            new: Some(new),
            events,
        });
        Some(Plan {
            commands,
            progress,
            log,
        })
    }

    /// Makes what `plan` decides on happen as one change.
    fn carry_out(
        &self,
        plan: impl FnOnce(&Workspace, &mut Seed, Timestamp) -> Vec<Plan>,
    ) -> Vec<Progress> {
        let now = self.engine.now();
        let done = self.engine.decide(|work, seed| {
            let (mut commands, mut progress, mut log) = (Vec::new(), Vec::new(), Vec::new());
            for plan in plan(work, seed, now) {
                commands.extend(plan.commands);
                progress.extend(plan.progress);
                log.extend(plan.log);
            }
            (commands, (progress, log))
        });
        // The plan was made from the very workspace it changes, so nothing it needs can be gone.
        let (progress, log) = done.unwrap_or_default();
        for line in log {
            self.engine.tell(Errand::LogMove(line));
        }
        for step in &progress {
            self.herald.agent_changed(step);
        }
        progress
    }

    /// Reads and labels the pull requests that just appeared.
    fn follow_up(&self, mut progress: Vec<Progress>) -> Vec<Progress> {
        let mut found = Vec::new();
        for step in &progress {
            let Some(new) = &step.new else { continue };
            let pulls = agent::new_pulls(&step.old, new);
            if !pulls.is_empty() {
                self.label_new(step.card, &pulls);
                found.extend(pulls);
            }
        }
        if !found.is_empty() {
            progress.extend(self.read_pulls(&found, true));
        }
        progress
    }

    /// Rex said something about a pane.
    pub fn rex_event(&self, event: &RexEvent) -> Vec<Progress> {
        let (block, event) = match event {
            RexEvent::ChildExited { block, code, .. } => {
                let block = RexBlockId::from(block.as_str());
                let code = *code;
                (block.clone(), Event::Exited { block, code })
            }
            RexEvent::BlockClosed { block, .. } => {
                let block = RexBlockId::from(block.as_str());
                (block.clone(), Event::PaneClosed(block))
            }
        };
        let view = self.engine.view();
        let Some(card) = view.card_with_rex_block(&block).map(|card| card.id) else {
            return Vec::new();
        };
        let progress = self.happened_quietly(card, &event, true);
        self.follow_up(progress)
    }

    /// The user cleared the card's loop guard.
    pub fn reset_loop(&self, card: CardId, why: &str) {
        guard::reset_card(&self.engine, card, why);
    }
}

fn pull_urls(cards: &[Card]) -> impl Iterator<Item = &str> {
    let agents = cards.iter().filter_map(|card| card.agent.as_ref());
    let pulls = agents.flat_map(|agent| &agent.pull_requests);
    pulls.map(|pull| pull.url.as_str())
}
