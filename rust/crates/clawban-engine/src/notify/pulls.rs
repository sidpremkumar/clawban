//! What GitHub says about the pull requests of cards.

use clawban_domain::card::Card;
use clawban_domain::coordinator::report::{
    self, CardEvent, PrChange, PrTransition, is_watched, ready_notice,
};
use clawban_domain::ids::ThreadId;
use clawban_domain::pr::{PrDetails, PullRequestRef};
use clawban_domain::time::Span;
use clawban_integrations::github::cache::Changed;

use super::cards::{Herald, queue};
use super::{on_board, watches};
use crate::ports::Target;
use crate::query::View;

/// How long a pull request has to stay ready before that is told: right after a push, GitHub shows only the first
/// checks.
pub(super) const READY_SETTLES: Span = Span::minutes(2);

/// A card with the pull request in question, and who hears of it.
struct Found {
    card: Card,
    pull: PullRequestRef,
    hears: Option<ThreadId>,
}

impl Herald {
    fn find(&self, view: &View, details: &PrDetails) -> Option<Found> {
        let card = view.cards_with_pr(&details.url).next()?.id;
        on_board(view, card, self.tools.engine.now(), |card, on| {
            let mut pulls = card.agent.as_ref()?.pull_requests.iter();
            let pull = pulls.find(|pull| pull.url == details.url)?.clone();
            let hears = report::events_thread(card, on);
            let hears = hears.filter(|thread| !watches(view, thread, &details.url));
            Some(Found {
                pull,
                hears: hears.cloned(),
                card: card.clone(),
            })
        })?
    }

    /// GitHub said something new about a pull request.
    pub(crate) fn pull_changed(&self, change: &Changed) {
        let Changed { old, new } = change;
        let now = self.tools.engine.now();
        let is_old_news = {
            let mut desk = self.desk();
            desk.changed_at.insert(new.url.clone(), now);
            if !PrTransition::is_ready(new) {
                desk.ready_since.remove(&new.url);
            }
            desk.ready.saw(new);
            desk.at_launch.contains(&new.url)
        };

        let mut mail = self.tools.mail.lock();
        let view = self.tools.engine.view();
        let Some(found) = self.find(&view, new) else {
            return;
        };
        let mut events = self.news(old.as_ref(), new, &found);
        match PrTransition::between(old.as_ref(), new, is_old_news) {
            Some(PrTransition::Ready) => {
                let since = &mut self.desk().ready_since;
                since.entry(new.url.clone()).or_insert(now);
            }
            Some(PrTransition::ChecksFailing) => events.push(CardEvent::PrChecksFailing {
                pr: found.pull.clone(),
                title: Some(new.title.clone()),
            }),
            None => {}
        }
        let Some(hears) = found.hears.filter(|_| !events.is_empty()) else {
            return;
        };
        let (runtime, fence) = (runtime_of(&found.card), self.tools.fence());
        for event in events {
            let words = report::describe(&event, runtime, Some(&fence));
            queue(&mut mail, &hears, &found.card, &event, &words, now);
        }
    }

    /// A merge is told whether or not the agent watches the pull request, once, whichever of GitHub and the runtime says
    /// it first. An agent that watches sees everything else itself.
    fn news(&self, old: Option<&PrDetails>, new: &PrDetails, found: &Found) -> Vec<CardEvent> {
        let Some(agent) = found.card.agent.as_ref().filter(|_| found.hears.is_some()) else {
            return vec![];
        };
        let (set, pull) = (PrChange::between(old, new), &found.pull);
        if set.merged {
            let mut desk = self.desk();
            let is_news = desk
                .agents
                .claim_merged(found.card.id, &agent.thread_id, pull.number);
            let merged = is_news.then(|| CardEvent::PrMerged(pull.clone()));
            return merged.into_iter().collect();
        }
        if is_watched(pull.number, agent) {
            return vec![];
        }
        let event = |change| CardEvent::PrChanged {
            pr: pull.clone(),
            title: Some(new.title.clone()),
            change,
        };
        set.changes.into_iter().map(event).collect()
    }

    /// Announces the pull requests that stayed ready for a while and whose agent has stopped working.
    pub(crate) fn announce_ready(&self) {
        let now = self.tools.engine.now();
        let due: Vec<_> = {
            let desk = self.desk();
            let is_due = |since| now.since(since) >= READY_SETTLES;
            let since = desk.ready_since.iter();
            let due = since.filter(|(_, since)| is_due(**since));
            due.map(|(url, _)| url.clone()).collect()
        };
        for url in due {
            let mut mail = self.tools.mail.lock();
            let view = self.tools.engine.view();
            let details = self.tools.eyes.pull(&url);
            let found = details.and_then(|pull| Some((self.find(&view, &pull)?, pull)));
            let agent = found
                .as_ref()
                .and_then(|(found, _)| found.card.agent.as_ref());
            if agent.is_some_and(|agent| agent.is_working()) {
                continue;
            }
            let is_news = {
                let mut desk = self.desk();
                desk.ready_since.remove(&url);
                let ready = found.as_ref().map(|(_, pull)| PrTransition::is_ready(pull));
                ready == Some(true) && desk.ready.claim(&url)
            };
            let Some((found, pull)) = found.filter(|_| is_news) else {
                continue;
            };
            let card = &found.card;
            let title = Some(pull.title.clone());
            if let Some(hears) = &found.hears {
                let event = CardEvent::PrReady {
                    pr: found.pull.clone(),
                    title,
                };
                let fence = self.tools.fence();
                let words = report::describe(&event, runtime_of(card), Some(&fence));
                queue(&mut mail, hears, card, &event, &words, now);
            }
            drop(mail);
            let notice = ready_notice(card, &found.pull, Some(&pull.title));
            let id = format!("ready-{}", card.id);
            let body = notice.body.unwrap_or_default();
            let target = Target::Card(card.id);
            self.tools.notify(id, &notice.title, &body, target);
        }
    }
}

fn runtime_of(card: &Card) -> clawban_domain::agent_runtime::RuntimeKind {
    let agent = card.agent.as_ref();
    agent.map_or(clawban_domain::agent_runtime::RuntimeKind::T3, |agent| {
        agent.effective_runtime()
    })
}
