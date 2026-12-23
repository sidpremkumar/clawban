//! One look at an agent at a time.
//!
//! A look takes a while, and the answer can be out of date by the time it's here. So each look gets a [`Ticket`], and
//! whatever changes the agent meanwhile calls [`Flights::interrupt`], which makes the ticket worthless.

use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use clawban_domain::ids::CardId;
use clawban_domain::time::Timestamp;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Flight {
    #[default]
    Landed,
    InAir,
}

#[derive(Debug, Default)]
struct Log {
    flight: Flight,
    /// Goes up with every look and every interruption.
    generation: u64,
    last_look: Option<Timestamp>,
}

#[derive(Default)]
struct State {
    logs: HashMap<CardId, Log>,
    unsettling: HashSet<CardId>,
}

/// The looks under way, by card.
#[derive(Default)]
pub struct Flights {
    state: Mutex<State>,
    landed: Condvar,
}

/// The right to look at one agent. Dropping it lets the next one go.
#[must_use = "dropping it lets the next look go"]
pub struct Ticket<'a> {
    flights: &'a Flights,
    pub card: CardId,
    generation: u64,
}

impl Ticket<'_> {
    /// Nothing happened to the agent since the look began.
    pub fn is_good(&self) -> bool {
        self.flights.generation(self.card) == self.generation
    }
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        let mut state = self.flights.state();
        state.logs.entry(self.card).or_default().flight = Flight::Landed;
        drop(state);
        self.flights.landed.notify_all();
    }
}

/// While it lives, Clawban itself is taking a card's thread out of settled.
#[must_use = "dropping it says the unsettling is over"]
pub struct Unsettling<'a> {
    flights: &'a Flights,
    card: CardId,
}

impl Drop for Unsettling<'_> {
    fn drop(&mut self) {
        self.flights.state().unsettling.remove(&self.card);
    }
}

impl Flights {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take_off(&self, state: &mut State, card: CardId, now: Timestamp) -> Ticket<'_> {
        let log = state.logs.entry(card).or_default();
        log.flight = Flight::InAir;
        log.generation += 1;
        log.last_look = Some(now);
        Ticket {
            flights: self,
            card,
            generation: log.generation,
        }
    }

    /// Waits until nobody looks at the agent, then lets the caller.
    pub fn wait_for(&self, card: CardId, now: Timestamp) -> Ticket<'_> {
        let is_in_air = |state: &mut State| {
            let log = state.logs.get(&card);
            log.is_some_and(|log| log.flight == Flight::InAir)
        };
        let state = self.landed.wait_while(self.state(), is_in_air);
        let mut state = state.unwrap_or_else(PoisonError::into_inner);
        self.take_off(&mut state, card, now)
    }

    /// `None` while somebody looks at the agent already.
    pub fn try_for(&self, card: CardId, now: Timestamp) -> Option<Ticket<'_>> {
        let mut state = self.state();
        let flight = state.logs.get(&card).map(|log| log.flight);
        if flight == Some(Flight::InAir) {
            return None;
        }
        Some(self.take_off(&mut state, card, now))
    }

    /// Something happened to the agent: what a look under way brings home no longer counts.
    pub fn interrupt(&self, card: CardId) {
        self.state().logs.entry(card).or_default().generation += 1;
    }

    fn generation(&self, card: CardId) -> u64 {
        self.state().logs.get(&card).map_or(0, |log| log.generation)
    }

    pub fn last_look(&self, card: CardId) -> Option<Timestamp> {
        self.state().logs.get(&card)?.last_look
    }

    /// The card's agent is another one now: it is looked at as if for the first time.
    pub fn forget(&self, card: CardId) {
        let mut state = self.state();
        let log = state.logs.entry(card).or_default();
        log.generation += 1;
        log.last_look = None;
    }

    /// The cards that were looked at.
    pub fn cards(&self) -> Vec<CardId> {
        self.state().logs.keys().copied().collect()
    }

    /// These cards are gone. One that is being looked at stays until that is over.
    pub fn drop_landed(&self, cards: &HashSet<CardId>) {
        let is_over = |log: &Log| log.flight == Flight::Landed;
        let mut state = self.state();
        state
            .logs
            .retain(|card, log| !(cards.contains(card) && is_over(log)));
    }

    pub fn unsettle(&self, card: CardId) -> Unsettling<'_> {
        self.state().unsettling.insert(card);
        Unsettling {
            flights: self,
            card,
        }
    }

    /// Clawban is unsettling the card's thread, so seeing it unsettled is no news.
    pub fn is_unsettling(&self, card: CardId) -> bool {
        self.state().unsettling.contains(&card)
    }
}
