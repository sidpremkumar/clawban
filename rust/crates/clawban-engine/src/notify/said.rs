//! What the user says to agents themselves, which their coordinators have to know of.

use std::collections::HashMap;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::chat::text::one_line;
use clawban_domain::coordinator::report::{self, CardEvent};
use clawban_domain::ids::{CardId, ThreadId};
use clawban_domain::time::Span;
use clawban_integrations::t3::db::messages::new_messages;

use super::cards::Herald;
use super::on_board;
use crate::automation::guard;
use crate::outbox::Line;
use crate::query::Seen;

/// This long after an answer to an agent's question, a message is taken to be that answer.
const ANSWER: Span = Span::minutes(2);

impl Herald {
    /// The user wrote to a card's agent. Its coordinator hears what, with what the Inbox still asks about the card. The
    /// minion hears it about a card it has no part in too, but only when the Inbox asks something.
    pub fn user_wrote(&self, card: CardId, text: &str, via: &str) {
        let mut mail = self.tools.mail.lock();
        let (view, now) = (self.tools.engine.view(), self.tools.engine.now());
        on_board(&view, card, now, |card, on| {
            let Some(agent) = &card.agent else { return };
            if let Some(hears) = report::events_thread(card, on) {
                let event = CardEvent::UserMessaged {
                    text: text.to_owned(),
                    via: via.to_owned(),
                };
                let words = report::describe(&event, agent.effective_runtime(), None);
                let words = words + &self.open_asks(&view, card);
                let line = Line::about(card.id, report::line(card, &words));
                mail.outbox.queue(hears, line);
                return;
            }
            let has_asks = on.board.open_asks_about(card.id).next().is_some();
            let is_coordinator = on.is_coordinator(&agent.thread_id);
            let owner = on.board.events_thread();
            let owner = owner.filter(|_| has_asks && !is_coordinator && !on.board.is_completed());
            if let Some(owner) = owner {
                let words = format!(
                    "the user wrote to the agent directly (in {via}) — \"{}\". This card isn't yours to steer; this is only \
                     about your Inbox items{}",
                    one_line(text, 600),
                    self.open_asks(&view, card)
                );
                // Not about the card: making it hands-off doesn't take this back.
                let line = Line::new(report::line(card, &words));
                mail.outbox.queue(owner, line);
            }
        });
    }

    /// Tells what the user wrote to agents in T3 since the last look.
    pub(crate) fn report_user_messages(&self) {
        let targets = self.threads_to_read();
        if targets.is_empty() {
            return;
        }
        let threads: Vec<_> = targets.keys().cloned().collect();
        let latest = self.tools.eyes.user_messages(&threads);
        let now = self.tools.engine.now();
        let mut news: Vec<_> = {
            let mut desk = self.desk();
            let news = new_messages(latest, &mut desk.said);
            let is_answer = |thread: &ThreadId| {
                let answered = desk.answered_at.get(thread);
                answered.is_some_and(|at| now.since(*at) < ANSWER)
            };
            let news = news.into_iter();
            news.filter(|(thread, _)| !is_answer(thread)).collect()
        };
        news.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (thread, message) in news {
            let Some(card) = targets.get(&thread) else {
                continue;
            };
            guard::reset_card(&self.tools.engine, *card, "Human replied in T3");
            self.user_wrote(*card, &message.text, "T3");
        }
    }

    /// The T3 threads of agents somebody hears about, the Inbox asks something about, or that go round in circles.
    fn threads_to_read(&self) -> HashMap<ThreadId, CardId> {
        let (view, now) = (self.tools.engine.view(), self.tools.engine.now());
        let mut threads = HashMap::new();
        for board in &view.workspace().boards {
            let facts = view.facts(board, Seen::at(now));
            let on = board.with(&facts);
            for card in view.all_cards().on(board.id) {
                let Some(agent) = &card.agent else { continue };
                let is_t3 = agent.effective_runtime() == RuntimeKind::T3;
                let has_asks = || board.open_asks_about(card.id).next().is_some();
                let is_read = agent.loop_state.is_some()
                    || report::events_thread(card, on).is_some()
                    || has_asks();
                if is_t3 && is_read {
                    threads.insert(agent.thread_id.clone(), card.id);
                }
            }
        }
        threads
    }
}
