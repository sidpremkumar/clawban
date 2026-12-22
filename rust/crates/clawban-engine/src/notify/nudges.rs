//! Reminders of what has waited too long: to the minion or captain of a card nobody brought to the user, and to the user
//! of a card that is theirs.

use std::sync::{Mutex, PoisonError};

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::bridge::focus::{reminder_due, reminder_text};
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::nudge::{CHECK_INTERVAL, due, line};
use clawban_domain::coordinator::report::events_thread;
use clawban_domain::time::{Span, Timestamp};
use clawban_store::workspace::Workspace;

use super::{Tools, coordinators_on};
use crate::command::{CardCommand, Command};
use crate::outbox::Line;
use crate::ports::Target;
use crate::query::{Seen, facts};

pub struct Nudges {
    tools: Tools,
    checked_at: Mutex<Option<Timestamp>>,
}

/// Stores something about a card's agent.
fn with_agent(card: &Card, change: impl FnOnce(&mut CardAgent)) -> Option<Command> {
    let mut agent = card.agent.clone()?;
    change(&mut agent);
    Some(CardCommand::SetAgent(card.id, Some(Box::new(agent))).into())
}

fn open_boards(work: &Workspace) -> impl Iterator<Item = &Board> {
    work.boards.iter().filter(|board| !board.is_completed())
}

impl Nudges {
    pub fn new(tools: Tools) -> Self {
        Self {
            tools,
            checked_at: Mutex::default(),
        }
    }

    /// Reminds whoever is due, once a minute at most. Each reminder is counted on the card's agent, so a launch
    /// doesn't start over.
    pub fn check(&self) {
        let now = self.tools.engine.now();
        {
            let checked = self.checked_at.lock();
            let mut checked = checked.unwrap_or_else(PoisonError::into_inner);
            if checked.is_some_and(|last| now.since(last) < CHECK_INTERVAL) {
                return;
            }
            *checked = Some(now);
        }
        self.nudge(now);
        self.remind(now);
    }

    fn nudge(&self, now: Timestamp) {
        let can_reach_t3 = self.tools.can_reach_t3();
        // Whoever is nudged can't be replaced as long as the mail is held.
        let mut mail = self.tools.mail.lock();
        let lines = self.tools.engine.decide(|work, _| {
            let (mut commands, mut lines) = (Vec::new(), Vec::new());
            for board in open_boards(work) {
                let facts = facts(work, board, Seen::at(now));
                let on = board.with(&facts);
                for card in work.cards.on(board.id) {
                    let is_paused = card.agent.as_ref().is_none_or(CardAgent::is_loop_paused);
                    let Some((why, state)) = due(card, board, now).filter(|_| !is_paused) else {
                        continue;
                    };
                    let Some(hears) = events_thread(card, on) else {
                        continue;
                    };
                    let mut everybody = coordinators_on(board, work.missions_on(board.id));
                    let is_in_t3 = everybody.any(|coordinator| {
                        coordinator.thread_id == *hears
                            && coordinator.effective_runtime() == RuntimeKind::T3
                    });
                    if is_in_t3 && !can_reach_t3 {
                        continue;
                    }
                    let text = line(card, why, state, board.minion.is_some(), now);
                    lines.push((hears.clone(), Line::about(card.id, text)));
                    commands.extend(with_agent(card, |agent| agent.nudge = Some(state)));
                }
            }
            (commands, lines)
        });
        // The changes were made from the very workspace they change.
        for (to, line) in lines.unwrap_or_default() {
            mail.outbox.queue(&to, line);
        }
    }

    fn remind(&self, now: Timestamp) {
        let settings = self.tools.engine.settings();
        let reminders = settings.reminders;
        if !reminders.waiting_threads {
            return;
        }
        let after = Span::hours(reminders.after_hours.max(1).into());
        let notices = self.tools.engine.decide(|work, _| {
            let (mut commands, mut notices) = (Vec::new(), Vec::new());
            for board in open_boards(work) {
                let facts = facts(work, board, Seen::at(now));
                let on = board.with(&facts);
                for card in work.cards.on(board.id) {
                    let Some(state) = reminder_due(card, on, now, after) else {
                        continue;
                    };
                    notices.push((card.id, reminder_text(card, board, state, now)));
                    commands.extend(with_agent(card, |agent| agent.reminder = Some(state)));
                }
            }
            (commands, notices)
        });
        for (card, notice) in notices.unwrap_or_default() {
            let id = format!("your-turn-reminder-{card}");
            let body = notice.body.unwrap_or_default();
            let target = Target::Card(card);
            self.tools.notify(id, &notice.title, &body, target);
        }
    }
}
